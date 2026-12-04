import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import path from 'node:path';
import { formatInjectNotice } from './codebuddyInjectNotice';

const LOCALES_DIR = path.join(process.cwd(), 'src', 'locales');

function loadLocale(name: string): any {
  return JSON.parse(fs.readFileSync(path.join(LOCALES_DIR, name + '.json'), 'utf8'));
}

function lookup(dict: any, key: string): unknown {
  return key.split('.').reduce((node: any, part: string) => (node == null ? undefined : node[part]), dict);
}

/** 用真实语言包做 t：既验证文案取值，也能抓到 key 缺失。 */
function makeT(dict: any, missing: string[] = []): any {
  return (key: string, options?: Record<string, unknown>) => {
    const raw = lookup(dict, key);
    if (typeof raw !== 'string') {
      missing.push(key);
      return key;
    }
    return raw.replace(/\{\{\s*(\w+)\s*\}\}/g, (_all: string, name: string) =>
      String(options && name in options ? options[name] : ''),
    );
  };
}

test('formats the injected account and the 24h restart hint', () => {
  const missing: string[] = [];
  const t = makeT(loadLocale('en'), missing);
  const notice = formatInjectNotice(
    { accountLabel: 'test-account', target: 'vscode_ext', reloadHintCode: 'restart_vscode_24h' },
    t,
  );

  assert.deepEqual(missing, [], '用到的 key 必须都在 en.json 里');
  assert.ok(notice.includes('test-account'), '提示必须说明是哪个账号: ' + notice);
  assert.ok(notice.includes('VS Code'), '提示必须说明目标编辑器: ' + notice);
  assert.ok(notice.includes('24 hours'), '24 小时时间窗必须被表达: ' + notice);
  assert.ok(!notice.includes('{{'), '不能残留未替换的占位符: ' + notice);
});

test('jetbrains restart hint has no 24h window', () => {
  const t = makeT(loadLocale('en'));
  const notice = formatInjectNotice(
    { accountLabel: 'test-account', target: 'jetbrains', reloadHintCode: 'restart_ide' },
    t,
  );
  assert.ok(notice.includes('test-account'));
  assert.ok(notice.includes('JetBrains'), '提示必须说明目标编辑器: ' + notice);
  assert.ok(notice.includes('Restart the IDE'), 'JetBrains 只需普通重启: ' + notice);
  assert.ok(!notice.includes('24 hours'), 'JetBrains 没有 24 小时刷新节律，不该出现时间窗: ' + notice);
});

test('cli hint tells the user a running cbc must be restarted', () => {
  const missing: string[] = [];
  const t = makeT(loadLocale('en'), missing);
  const notice = formatInjectNotice(
    { accountLabel: 'test-account', target: 'cli', reloadHintCode: 'restart_cli' },
    t,
  );

  assert.deepEqual(missing, [], '用到的 key 必须都在 en.json 里');
  assert.ok(notice.includes('test-account'));
  assert.ok(notice.includes('CodeBuddy CLI'), '提示必须说明目标是 CLI: ' + notice);
  assert.ok(notice.includes('restarted'), '正在运行的 cbc 必须重启: ' + notice);
  assert.ok(!notice.includes('{{'), '不能残留未替换的占位符: ' + notice);
});

test('unknown target and code fall back instead of leaking raw codes', () => {
  const missing: string[] = [];
  const t = makeT(loadLocale('en'), missing);
  const notice = formatInjectNotice(
    { accountLabel: 'test-account', target: 'cursor_ext', reloadHintCode: 'restart_something' },
    t,
  );

  assert.deepEqual(missing, [], '兜底 key 也必须存在');
  assert.ok(!notice.includes('cursor_ext'), '原始 target 代码不该出现在用户面前: ' + notice);
  assert.ok(!notice.includes('restart_something'), '原始 hint 代码不该出现在用户面前: ' + notice);
  assert.ok(notice.includes('test-account'));
});

test('every locale defines the inject keys used by the formatter', () => {
  const files = fs.readdirSync(LOCALES_DIR).filter((name: string) => name.endsWith('.json'));
  assert.ok(files.length >= 18, '语言包数量异常: ' + files.length);
  const required = [
    'codebuddyCn.injectToEditors',
    'codebuddyCn.injectToVSCodeExt',
    'codebuddyCn.injectToJetBrains',
    'codebuddyCn.injectToCli',
    'codebuddyCn.injectConfirm',
    'codebuddyCn.injectConfirmCli',
    'codebuddyCn.injectHint',
    'codebuddyCn.injectResult.vscodeExt',
    'codebuddyCn.injectResult.jetbrains',
    'codebuddyCn.injectResult.cli',
    'codebuddyCn.injectResult.unknown',
    'codebuddyCn.injectReloadHint.restartVscode24h',
    'codebuddyCn.injectReloadHint.restartIde',
    'codebuddyCn.injectReloadHint.restartCli',
    'codebuddyCn.injectReloadHint.unknown',
  ];
  const gaps: string[] = [];
  for (const file of files) {
    const dict = loadLocale(file.slice(0, -5));
    for (const key of required) {
      if (typeof lookup(dict, key) !== 'string') gaps.push(file + ':' + key);
    }
  }
  assert.deepEqual(gaps, [], '这些语言包缺 key: ' + gaps.join(', '));
});
