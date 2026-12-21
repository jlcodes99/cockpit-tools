const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');

const repoRoot = path.resolve(__dirname, '../..');
const tauriConfigPath = path.join(repoRoot, 'src-tauri', 'tauri.conf.json');
const hooksPath = path.join(repoRoot, 'src-tauri', 'windows', 'nsis', 'installer-hooks.nsh');

function readMacroBody(source, name) {
  const startMarker = `!macro ${name}`;
  const start = source.indexOf(startMarker);
  assert.notEqual(start, -1, `missing ${name} macro`);
  const end = source.indexOf('!macroend', start + startMarker.length);
  assert.notEqual(end, -1, `unterminated ${name} macro`);
  return source.slice(start, end);
}

test('tauri.conf.json wires the Windows NSIS installer hooks file', () => {
  const config = JSON.parse(fs.readFileSync(tauriConfigPath, 'utf8'));
  const configuredHooks = config.bundle?.windows?.nsis?.installerHooks;
  assert.equal(configuredHooks, './windows/nsis/installer-hooks.nsh');
  const resolved = path.resolve(path.dirname(tauriConfigPath), configuredHooks);
  assert.equal(resolved, hooksPath);
  assert.equal(fs.existsSync(hooksPath), true);
});

test('NSIS_HOOK_PREINSTALL preserves shortcut repair and cleanup logic', () => {
  const hooks = fs.readFileSync(hooksPath, 'utf8');
  const preinstall = readMacroBody(hooks, 'NSIS_HOOK_PREINSTALL');
  const postinstall = readMacroBody(hooks, 'NSIS_HOOK_POSTINSTALL');

  assert.match(preinstall, /ReadRegStr \$R9 SHCTX "\$\{UNINSTKEY\}" "DisplayVersion"/);
  assert.match(preinstall, /\$\{If\} \$R9 == "1\.3\.15"/);
  assert.match(preinstall, /StrCpy \$ShortcutRepairRequired 1/);
  assert.match(preinstall, /\$\{If\} \$UpdateMode != 1[\s\S]*Antigravity Cockpit Tools\.lnk/);

  assert.match(postinstall, /\$\{If\} \$ShortcutRepairRequired = 1/);
  assert.match(postinstall, /Call CreateOrUpdateStartMenuShortcut/);
  assert.match(postinstall, /Call CreateOrUpdateDesktopShortcut/);
});

test('NSIS_HOOK_PREINSTALL polls fresh Restart Manager sessions in /UPDATE mode with balanced registers', () => {
  const hooks = fs.readFileSync(hooksPath, 'utf8');
  assert.match(hooks, /^!define \/ifndef ERROR_MORE_DATA 234$/m);

  const preinstall = readMacroBody(hooks, 'NSIS_HOOK_PREINSTALL');
  assert.match(
    preinstall,
    /\$\{If\} \$UpdateMode = 1\s*\r?\n\s*\$\{AndIf\} \$\{FileExists\} "\$INSTDIR\\\$\{MAINBINARYNAME\}\.exe"/,
  );

  const waitBlockMatch = preinstall.match(
    /\$\{If\} \$UpdateMode = 1\s*\r?\n\s*\$\{AndIf\} \$\{FileExists\} "\$INSTDIR\\\$\{MAINBINARYNAME\}\.exe"([\s\S]*?)\r?\n  \$\{EndIf\}/,
  );
  assert.ok(waitBlockMatch, 'missing /UPDATE binary wait block');
  const waitBlock = waitBlockMatch[1];

  const pushes = [...waitBlock.matchAll(/^\s*Push (\$\w+)/gm)].map((m) => m[1]);
  const pops = [...waitBlock.matchAll(/^\s*Pop (\$\w+)/gm)].map((m) => m[1]);
  assert.ok(pushes.length >= 6, 'expected all scratch registers to be saved');
  assert.deepEqual(pops, [...pushes].reverse(), 'Push/Pop register saves must be LIFO balanced');

  const labelIdx = waitBlock.indexOf('cockpit_wait_for_exit_${UniqueID}:');
  const startIdx = waitBlock.indexOf('!insertmacro RestartManager_StartSession $R8');
  const registerIdx = waitBlock.indexOf('!insertmacro RestartManager_RegisterFile $R8 "$INSTDIR\\${MAINBINARYNAME}.exe"');
  const getListIdx = waitBlock.indexOf(
    "System::Call 'RSTRTMGR::RmGetList(i R8, *i .r2, *i .r3, p 0, *i .r0) i .r1'",
  );
  const endIdx = waitBlock.indexOf('!insertmacro RestartManager_EndSession $R8');
  const retryIfIdx = waitBlock.indexOf('${If} $1 = ${ERROR_MORE_DATA}');
  const retryCapIdx = waitBlock.indexOf('${AndIf} $R9 < 80');
  const sleepIdx = waitBlock.indexOf('Sleep 250');
  const gotoIdx = waitBlock.indexOf('Goto cockpit_wait_for_exit_${UniqueID}');

  assert.ok(labelIdx !== -1 && labelIdx < startIdx, 'StartSession must run inside the retry loop');
  assert.ok(startIdx < registerIdx, 'RegisterFile must follow StartSession');
  assert.ok(registerIdx < getListIdx, 'RmGetList must follow RegisterFile');
  assert.ok(getListIdx < endIdx, 'EndSession must follow RmGetList');
  assert.ok(endIdx < retryIfIdx, 'EndSession must run before retrying so every poll uses a fresh session');
  assert.ok(retryIfIdx < retryCapIdx && retryCapIdx < sleepIdx && sleepIdx < gotoIdx, 'retry must be bounded with Sleep');
  assert.doesNotMatch(waitBlock, /RmRebootReasonPermissionDenied/, 'must not bail out early on teardown permission flags');
});
