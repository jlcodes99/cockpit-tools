#!/usr/bin/env node
'use strict';

/**
 * 同名双份模块一致性护栏
 *
 * 背景（已发生两次事故）：仓库里同一模块存在两份文件——`crates/cockpit-core/src/modules/` 一份、
 * `src-tauri/src/modules/` 一份，app 侧两份**都**参与编译。历史上安全修复只改到 core 那份，
 * 用户机器上跑的 app 侧副本没生效，结果「已合入但仍然不安全」。
 *
 * 已裁决：这些双份模块本次不合并（合并会回退数据安全行为，见仓库记录）。因此本脚本不要求
 * 消除历史双份，只保证「新出现的漂移立刻被发现」：
 *
 *   1. 盘点 core / app 两侧同名模块文件；
 *   2. 判定 app 侧是 `#[path]` 桥接（只有一份参与编译，安全）还是裸声明（两份各自编译，隐患）；
 *      只有「确认是桥接」的才豁免，声明解析没能证明只有一份参与编译的一律按隐患比对内容；
 *   3. 对「裸声明同名对」比较内容（归一化空白后判等），并给两侧各留一个内容指纹；
 *   4. 当前已存在的差异登记在基线清单里，视作历史欠债（不阻断）；
 *
 * 阻断条件（任一命中即退出码 1）：
 *   a. 出现基线之外的新漂移对；
 *   b. 基线条目里某一对的内容偏离了记录（典型形态：安全修复只改 core 副本、app 副本没跟上）；
 *   c. 基线条目已过时：两侧内容变成一致，或该对已改成 `#[path]` 桥接、只剩一份参与编译；
 *   d. 基线条目指向的文件已不存在。
 *
 * 故意不给 b 留「静默通过」的口子：已登记的 53 对里就包含事故机型 codebuddy_cn_account.rs，
 * 若基线对再漂移不阻断，事故能原样复发。
 *
 * 归一化规则：去掉 BOM、CRLF 折成 LF、逐行去掉行尾空格与制表符、去掉文件结尾多余空行。
 * 即「只有空白形态不同」不算漂移，避免 Windows / macOS 换行差异造成假红。
 *
 * 用法：
 *   node scripts/check-duplicate-modules.cjs                   # 检查，有阻断项时退出码 1
 *   node scripts/check-duplicate-modules.cjs --verbose         # 额外列出桥接 / 已一致 / 未编译的对
 *   node scripts/check-duplicate-modules.cjs --update-baseline # 人工核定后重写基线清单（CI 不使用）
 */

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');
const coreModulesDir = path.join(repoRoot, 'crates', 'cockpit-core', 'src', 'modules');
const appModulesDir = path.join(repoRoot, 'src-tauri', 'src', 'modules');
const coreSrcDir = path.join(repoRoot, 'crates', 'cockpit-core', 'src');
const appSrcDir = path.join(repoRoot, 'src-tauri', 'src');
const baselinePath = path.join(__dirname, 'duplicate-modules-baseline.json');

// 模块索引文件本身是各树自己的目录清单，结构上必然不同，不是「双份模块」，单独排除。
const moduleIndexFiles = new Set(['mod.rs']);

const args = new Set(process.argv.slice(2));
const isVerbose = args.has('--verbose');
const isUpdateBaseline = args.has('--update-baseline');

// 颜色输出（与 scripts/check_locales.cjs 保持一致的风格）
const colors = {
  reset: '\u001b[0m',
  bright: '\u001b[1m',
  red: '\u001b[31m',
  green: '\u001b[32m',
  yellow: '\u001b[33m',
  blue: '\u001b[34m',
  cyan: '\u001b[36m',
};

function log(message = '', color = 'reset') {
  console.log(`${colors[color]}${message}${colors.reset}`);
}

function section(title) {
  log('========================================', 'cyan');
  log(title, 'bright');
  log('========================================\n', 'cyan');
}

function toPosix(filePath) {
  return filePath.split(path.sep).join('/');
}

function relativeToRepo(filePath) {
  return toPosix(path.relative(repoRoot, filePath));
}

function listRustFiles(dir) {
  return fs.readdirSync(dir).filter((name) => name.endsWith('.rs')).sort();
}

function walkRustFiles(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkRustFiles(full, out);
    else if (entry.name.endsWith('.rs')) out.push(full);
  }
  return out;
}

function readSource(filePath) {
  return fs.readFileSync(filePath, 'utf8');
}

// 归一化：BOM / CRLF / 行尾空白 / 文件结尾空行 都不算内容差异。
function normalizeSource(source) {
  const withoutBom = source.charCodeAt(0) === 0xfeff ? source.slice(1) : source;
  const lines = withoutBom
    .replace(/\r\n/g, '\n')
    .split('\n')
    .map((line) => line.replace(/[\t ]+$/, ''));
  while (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();
  return lines;
}

function countPhysicalLines(source) {
  const normalized = source.replace(/\r\n/g, '\n');
  if (normalized === '') return 0;
  return normalized.split('\n').length - (normalized.endsWith('\n') ? 1 : 0);
}

// 基线指纹：归一化后取 sha256 前 16 位。两侧各自记一份，用来发现「已登记欠债对又被单方面改动」
// ——那正是历史事故的形态（安全修复只改核心副本，app 副本没跟上）。
function fingerprint(normalizedLines) {
  return crypto.createHash('sha256').update(normalizedLines.join('\n')).digest('hex').slice(0, 16);
}

function previewLine(text, limit = 76) {
  const value = text === undefined ? '' : text.trim();
  if (value === '') return '(空行)';
  return value.length > limit ? `${value.slice(0, limit)}…` : value;
}

const modDeclPattern = /^(?:pub(?:\([\w:]+\s*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;$/;
const pathAttrPattern = /^#\[path\s*=\s*"([^"]+)"\]$/;

function collectAttributeBlock(lines, index) {
  const attributes = [];
  for (let cursor = index - 1; cursor >= 0; cursor -= 1) {
    const text = lines[cursor].trim();
    if (text === '') {
      if (attributes.length === 0) continue;
      break;
    }
    if (text.startsWith('//')) continue;
    if (text.startsWith('#[')) {
      attributes.unshift(text);
      continue;
    }
    break;
  }
  return attributes;
}

// 解析一棵 crate 源码树里所有 `mod xxx;` 声明，得出真正会被编译的文件路径：
// - 裸声明 `mod foo;` → 同目录 foo.rs 或 foo/mod.rs；
// - `#[path = "..."] mod foo;` → 相对声明文件目录解析该路径。
function buildCompiledIndex(srcDir) {
  const declaredFiles = new Map();
  for (const file of walkRustFiles(srcDir)) {
    const lines = readSource(file).split(/\r?\n/);
    const baseDir = path.dirname(file);
    for (let index = 0; index < lines.length; index += 1) {
      const match = lines[index].trim().match(modDeclPattern);
      if (!match) continue;
      const attributes = collectAttributeBlock(lines, index);
      const pathMatch = attributes.map((attribute) => attribute.match(pathAttrPattern)).find(Boolean);
      let targetFile = null;
      if (pathMatch) {
        targetFile = path.resolve(baseDir, pathMatch[1]);
      } else {
        const flat = path.join(baseDir, match[1] + '.rs');
        const nested = path.join(baseDir, match[1], 'mod.rs');
        if (fs.existsSync(flat)) targetFile = flat;
        else if (fs.existsSync(nested)) targetFile = nested;
        else continue;
      }
      targetFile = path.resolve(targetFile);
      if (!declaredFiles.has(targetFile)) declaredFiles.set(targetFile, []);
      declaredFiles.get(targetFile).push({ declaredIn: file, line: index + 1, bridged: Boolean(pathMatch) });
    }
  }
  return declaredFiles;
}

function countDivergingLines(appLines, coreLines) {
  const max = Math.max(appLines.length, coreLines.length);
  let diverging = 0;
  for (let index = 0; index < max; index += 1) {
    if (appLines[index] !== coreLines[index]) diverging += 1;
  }
  return diverging;
}

function firstDivergingLine(appLines, coreLines) {
  const max = Math.max(appLines.length, coreLines.length);
  for (let index = 0; index < max; index += 1) {
    if (appLines[index] !== coreLines[index]) return index + 1;
  }
  return -1;
}

function loadBaseline() {
  if (!fs.existsSync(baselinePath)) return null;
  return JSON.parse(readSource(baselinePath));
}

function baselineEntries(baseline) {
  const map = new Map();
  if (!baseline || !Array.isArray(baseline.entries)) return map;
  for (const entry of baseline.entries) {
    if (entry && typeof entry.module === 'string') map.set(entry.module, entry);
  }
  return map;
}

function collectPairs() {
  const coreFiles = listRustFiles(coreModulesDir);
  const appFiles = listRustFiles(appModulesDir);
  const appSet = new Set(appFiles);
  return { coreFiles, appFiles, names: coreFiles.filter((name) => appSet.has(name)) };
}

function comparePair(name, compiled) {
  const appFile = path.join(appModulesDir, name);
  const coreFile = path.join(coreModulesDir, name);
  const appSource = readSource(appFile);
  const coreSource = readSource(coreFile);
  const appLines = normalizeSource(appSource);
  const coreLines = normalizeSource(coreSource);

  const appDeclarations = compiled.app.get(path.resolve(appFile)) || [];
  const coreDeclarations = compiled.core.get(path.resolve(coreFile)) || [];
  // app 侧把 core 副本当成自己的模块编译（`#[path = ".../cockpit-core/src/modules/x.rs"] mod x;`）；
  // 注意：这只是「命中 #[path]」还不够——`#[path]` 指向 app 自己的副本时仍然是两份各自编译。
  const bridgeDeclarations = (compiled.app.get(path.resolve(coreFile)) || []).filter((declaration) => declaration.bridged);

  // bare：app 本地副本参与编译（无论裸声明还是自指 #[path]）；此时 core 副本也参与编译就是双份。
  // bridged：app 本地副本完全不参与编译，app 模块直接复用 core 副本，只有一份。
  let kind = 'uncompiled';
  if (appDeclarations.length > 0 && coreDeclarations.length > 0) kind = 'bare';
  else if (appDeclarations.length === 0 && bridgeDeclarations.length > 0) kind = 'bridged';

  const equal = appLines.join('\n') === coreLines.join('\n');
  const line = equal ? -1 : firstDivergingLine(appLines, coreLines);

  return {
    name,
    kind,
    equal,
    appLines: countPhysicalLines(appSource),
    coreLines: countPhysicalLines(coreSource),
    appHash: fingerprint(appLines),
    coreHash: fingerprint(coreLines),
    firstDivergingLine: line,
    divergingLines: equal ? 0 : countDivergingLines(appLines, coreLines),
    appDeclaration: appDeclarations[0] || null,
    coreDeclaration: coreDeclarations[0] || null,
    bridgeDeclaration: bridgeDeclarations[0] || null,
    sample: equal ? null : { line, app: previewLine(appLines[line - 1]), core: previewLine(coreLines[line - 1]) },
  };
}

function describePair(pair) {
  const head = pair.name + '：app ' + pair.appLines + ' 行 / core ' + pair.coreLines + ' 行';
  const where = pair.firstDivergingLine > 0
    ? '首处差异 L' + pair.firstDivergingLine + '（app «' + pair.sample.app + '» / core «' + pair.sample.core + '»）'
    : '两侧行数不同但没有对齐行';
  return head + '，' + where + '，行级差异 ' + pair.divergingLines + ' 行';
}

const pairs = collectPairs();
const compiled = {
  core: buildCompiledIndex(coreSrcDir),
  app: buildCompiledIndex(appSrcDir),
};
const results = pairs.names.filter((name) => !moduleIndexFiles.has(name)).map((name) => comparePair(name, compiled));

// 只有「确认是 #[path] 桥接」的才算安全；其余（裸声明，或声明解析没能证明只有一份参与编译的）
// 一律按隐患处理——护栏宁可多报一次让人查，也不要漏掉一次真漂移。
const evaluatedPairs = results.filter((pair) => pair.kind !== 'bridged');
const barePairs = results.filter((pair) => pair.kind === 'bare');
const bridgedPairs = results.filter((pair) => pair.kind === 'bridged');
const uncompiledPairs = results.filter((pair) => pair.kind === 'uncompiled');
const identicalPairs = evaluatedPairs.filter((pair) => pair.equal);
const driftPairs = evaluatedPairs.filter((pair) => !pair.equal);

if (isUpdateBaseline) {
  const previous = baselineEntries(loadBaseline());
  const entries = driftPairs.map((pair) => ({
    module: pair.name,
    coreLines: pair.coreLines,
    appLines: pair.appLines,
    coreHash: pair.coreHash,
    appHash: pair.appHash,
    firstDivergingLine: pair.firstDivergingLine,
    compilation: pair.kind,
    summary: pair.sample
      ? 'L' + pair.sample.line + ': app «' + pair.sample.app + '» / core «' + pair.sample.core + '»'
      : '行数不同',
  }));
  const payload = {
    schemaVersion: 2,
    comment: '同名双份模块历史欠债清单（由 scripts/check-duplicate-modules.cjs 读取）。每条 = 当前已存在差异的「裸声明同名对」，含两侧内容指纹（归一化后 sha256 前 16 位）。护栏会拦住任何偏离本记录的改动：新增漂移对、已登记对任一侧内容变化、两侧变一致、被改成 #[path] 桥接、文件消失。更新本清单必须在评审中说明理由，不要把它当成「点一下就好」的自动修复。',
    entries,
  };
  fs.writeFileSync(baselinePath, JSON.stringify(payload, null, 2) + '\n');
  const added = entries.filter((entry) => !previous.has(entry.module)).map((entry) => entry.module);
  const removed = [...previous.keys()].filter((name) => !entries.some((entry) => entry.module === name));
  const changed = entries
    .filter((entry) => {
      const before = previous.get(entry.module);
      return before && (before.coreHash !== entry.coreHash || before.appHash !== entry.appHash);
    })
    .map((entry) => entry.module);
  log('⚠️  已重写基线清单：' + relativeToRepo(baselinePath), 'yellow');
  log('   条目 ' + entries.length + ' 条（新增 ' + added.length + ' / 移除 ' + removed.length + ' / 内容变化 ' + changed.length + '）', 'yellow');
  if (added.length > 0) log('   ➕ 新增：' + added.join(', '), 'yellow');
  if (removed.length > 0) log('   ➖ 移除：' + removed.join(', '), 'yellow');
  if (changed.length > 0) log('   ✎ 内容变化：' + changed.join(', '), 'yellow');
  log('   该参数仅供人工核定后登记历史欠债使用，CI 不使用。', 'blue');
  process.exit(0);
}

const baseline = loadBaseline();
const baselineMap = baselineEntries(baseline);

// 失败条件 1：出现基线之外的新漂移对（清单里没有的同名双份漂移）
const newDrift = driftPairs.filter((pair) => !baselineMap.has(pair.name));

// 失败条件 2：已登记欠债对的内容偏离基线记录（典型形态：安全修复只改核心副本，app 副本没跟上）
// 失败条件 3：基线条目已过时（两侧变一致 / 不再是裸声明）
// 失败条件 4：基线条目文件已不存在
const changedEntries = [];
const staleEntries = [];
const missingEntries = [];
for (const [name, entry] of baselineMap) {
  const result = results.find((pair) => pair.name === name);
  if (!result) {
    missingEntries.push({
      entry,
      appExists: fs.existsSync(path.join(appModulesDir, name)),
      coreExists: fs.existsSync(path.join(coreModulesDir, name)),
    });
    continue;
  }
  if (result.kind !== 'bare') staleEntries.push({ entry, result, reason: 'no-longer-bare' });
  else if (result.equal) staleEntries.push({ entry, result, reason: 'now-identical' });
  else {
    const coreChanged = entry.coreHash !== result.coreHash;
    const appChanged = entry.appHash !== result.appHash;
    if (coreChanged || appChanged) {
      changedEntries.push({
        entry,
        result,
        sides: [coreChanged ? 'core 侧' : null, appChanged ? 'app 侧' : null].filter(Boolean),
      });
    }
  }
}

// 已登记欠债对里两侧都没动的，才算「已知欠债」；动过一侧的要阻断。
const changedModules = new Set(changedEntries.map((item) => item.entry.module));
const knownDebt = driftPairs.filter((pair) => baselineMap.has(pair.name) && !changedModules.has(pair.name));
const failureCount = newDrift.length + changedEntries.length + staleEntries.length + missingEntries.length;

section('🔍 同名双份模块一致性检查');
log('仓库：' + toPosix(repoRoot), 'blue');
log(
  baseline
    ? '基线：' + relativeToRepo(baselinePath) + '（' + baselineMap.size + ' 条历史欠债）'
    : '基线：未找到基线清单（视为空清单，任何已存在差异都会阻断）',
  baseline ? 'blue' : 'yellow'
);
log('');

section('1. 同名模块文件盘点');
log('core 侧模块文件 ' + pairs.coreFiles.length + ' 个 / app 侧模块文件 ' + pairs.appFiles.length + ' 个', 'reset');
log('同名文件对 ' + results.length + ' 对（已排除模块索引文件 ' + [...moduleIndexFiles].join(', ') + '）', 'reset');
log('  · #[path] 桥接（只有一份参与编译，安全）：' + bridgedPairs.length + ' 对', 'reset');
log('  · 裸声明（两份各自编译，隐患面）：' + barePairs.length + ' 对', 'reset');
if (uncompiledPairs.length > 0) {
  log('  · 声明解析未能判定编译归属（按隐患处理）：' + uncompiledPairs.length + ' 对', 'yellow');
}
log('  · 其中两侧内容一致：' + identicalPairs.length + ' 对', 'green');
log('  · 其中存在差异：' + driftPairs.length + ' 对（基线登记 ' + baselineMap.size + ' 对）', 'yellow');
log('');

if (isVerbose && bridgedPairs.length > 0) {
  log('#[path] 桥接清单：', 'blue');
  for (const pair of bridgedPairs) {
    const declaration = pair.bridgeDeclaration;
    const where = declaration ? relativeToRepo(declaration.declaredIn) + ':' + declaration.line : '未知位置';
    log('  - ' + pair.name + '（' + where + ' 以 #[path] 复用 core 副本）', 'blue');
  }
  log('');
}
if (isVerbose && uncompiledPairs.length > 0) {
  log('声明解析未能判定编译归属的清单（仍按隐患比对内容）：', 'blue');
  for (const pair of uncompiledPairs) {
    const appState = pair.appDeclaration ? 'app 侧有声明' : 'app 侧无声明';
    const coreState = pair.coreDeclaration ? 'core 侧有声明' : 'core 侧无声明';
    log('  - ' + pair.name + '（' + appState + ' / ' + coreState + '）', 'blue');
  }
  log('');
}

section('2. 新出现的漂移（阻断项）');
if (newDrift.length === 0 && changedEntries.length === 0) {
  log('✅ 未发现基线之外的新漂移，已登记的历史欠债也没有被改动。', 'green');
} else if (changedEntries.length > 0) {
  log('❌ 命中已知欠债对：' + changedEntries.length + ' 对已登记的同名双份模块又被改动了（这正是历史事故的形态）：', 'red');
  log('', 'reset');
  for (const item of changedEntries) {
    log('   ✗ ' + describePair(item.result), 'red');
    log('     发生变化的一侧：' + item.sides.join('、'), 'red');
    log('     处理（三选一）：', 'yellow');
    log('       1) 两份都改：确认语义同步后更新基线记录并说明理由；', 'yellow');
    log('       2) 让 app 侧改成 #[path] 桥接 core 副本，把这一对从清单里彻底消掉（推荐）；', 'yellow');
    log('       3) 只是改错了方向：回滚该改动。', 'yellow');
    log('', 'reset');
  }
}
if (newDrift.length > 0) {
  log('❌ 发现 ' + newDrift.length + ' 个基线之外的新漂移，同名模块的两份副本已经不一致：', 'red');
  log('', 'reset');
  for (const pair of newDrift) {
    log('   ✗ ' + describePair(pair), 'red');
    log('     app : ' + relativeToRepo(path.join(appModulesDir, pair.name)), 'red');
    log('     core: ' + relativeToRepo(path.join(coreModulesDir, pair.name)), 'red');
    log('     处理（二选一）：', 'yellow');
    log('       1) 让 app 侧用 #[path] 桥接到 core 副本，消除双份（推荐，从根上避免再次漂移）；', 'yellow');
    log('       2) 确认差异是刻意保留的，执行 node scripts/check-duplicate-modules.cjs --update-baseline', 'yellow');
    log('          登记为历史欠债，并在评审中说明理由。', 'yellow');
    log('', 'reset');
  }
}
log('');

section('3. 基线清单腐化（阻断项）');
if (staleEntries.length === 0 && missingEntries.length === 0) {
  log('✅ 基线清单与仓库现状一致，没有过时条目。', 'green');
} else {
  for (const item of staleEntries) {
    if (item.reason === 'now-identical') {
      log('   ✗ ' + item.entry.module + '：两侧内容已一致，该条目已过时', 'red');
      log('     处理：从基线清单删除该条目（历史欠债已还清，留着会让清单腐烂）。', 'yellow');
    } else {
      const declaration = item.result.appDeclaration || item.result.bridgeDeclaration;
      const where = declaration ? relativeToRepo(declaration.declaredIn) + ':' + declaration.line : '未知位置';
      log('   ✗ ' + item.entry.module + '：已不再是「裸声明、两份各自编译」（现判定：' + item.result.kind + '，' + where + '）', 'red');
      log('     处理：从基线清单删除该条目（该对已改成 #[path] 桥接或只剩一份参与编译）。', 'yellow');
    }
  }
  for (const item of missingEntries) {
    const sides = [];
    if (!item.appExists) sides.push('app 侧');
    if (!item.coreExists) sides.push('core 侧');
    log('   ✗ ' + item.entry.module + '：基线条目指向的文件已不存在（缺失：' + (sides.length > 0 ? sides.join(' 与 ') : '同名对已消失') + '）', 'red');
    log('     处理：从基线清单删除该条目，或恢复被删除的文件。', 'yellow');
  }
}
log('');

section('4. 已知历史欠债（不阻断，仅登记）');
if (knownDebt.length === 0) {
  log('ℹ️  基线清单为空。', 'blue');
} else {
  log('⚠️  ' + knownDebt.length + ' 对同名双份模块内容不同，均为护栏建立前的历史欠债：', 'yellow');
  log('    （已裁决不合并；要消除就应让 app 侧改成 #[path] 桥接）', 'blue');
  log('', 'reset');
  for (const pair of knownDebt) {
    const entry = baselineMap.get(pair.name);
    log('   - ' + pair.name + '：app ' + pair.appLines + ' 行 / core ' + pair.coreLines + ' 行', 'yellow');
    if (pair.sample) {
      log('     首处差异 L' + pair.sample.line + '：app «' + pair.sample.app + '» / core «' + pair.sample.core + '»', 'yellow');
      log('     行级差异 ' + pair.divergingLines + ' 行', 'yellow');
    }
    if (entry) {
      log('     与基线记录一致（core ' + entry.coreHash + ' / app ' + entry.appHash + '）', 'blue');
    }
  }
}
log('');

if (identicalPairs.length > 0) {
  log('ℹ️  ' + identicalPairs.length + ' 对裸声明同名模块当前两侧一致（任一侧单独改动会立即被本检查拦截）：', 'blue');
  log('   ' + identicalPairs.map((pair) => pair.name).join(', '), 'blue');
  log('');
}

section('结论');
if (failureCount === 0) {
  log('✅ 通过：' + barePairs.length + ' 对裸声明同名模块中，' + knownDebt.length + ' 对为已登记历史欠债，' + identicalPairs.length + ' 对两侧一致，未出现新的漂移。', 'green');
  log('', 'reset');
  process.exit(0);
} else {
  log('❌ 未通过：' + failureCount + ' 个阻断项（新漂移 ' + newDrift.length + ' 个 / 欠债对再漂移 ' + changedEntries.length + ' 个 / 清单腐化 ' + staleEntries.length + ' 个 / 文件缺失 ' + missingEntries.length + ' 个）。', 'red');
  log('', 'reset');
  process.exit(1);
}
