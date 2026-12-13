import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { appendFileSync, copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

test('WorkBuddy bootstrap keeps the selected proxy and loopback bypass but no unrelated credentials', () => {
  const root = mkdtempSync(join(tmpdir(), 'acp-bootstrap-'));
  try {
    const launcher = join(root, 'launcher.cjs');
    const cliPath = join(root, 'fixture.cjs');
    copyFileSync(new URL('../src-tauri/src/modules/codex_native_api/workbuddy_delegate_launcher.cjs', import.meta.url), launcher);
    writeFileSync(cliPath, [
      'const { HTTPS_PROXY, NO_PROXY, UNRELATED_KEY, CODEBUDDY_AUTH_TOKEN } = process.env;',
      'const result = { proxy: HTTPS_PROXY, bypass: NO_PROXY, foreign: !!UNRELATED_KEY, authorized: CODEBUDDY_AUTH_TOKEN === "mock", tools: process.argv[process.argv.indexOf("--tools")+1] };',
      'console.log(JSON.stringify({ jsonrpc: "2.0", id: 1, result }));',
    ].join('\n'));
    const proxy = 'http://127.0.0.1:34567';
    const bypass = 'localhost,127.0.0.1,::1';
    const child = spawnSync(process.execPath, [launcher], {
      input: JSON.stringify({ accessToken: 'mock', cliPath, model: 'fixture', effort: 'low' }) + '\n',
      env: { SystemRoot: process.env.SystemRoot, HTTPS_PROXY: proxy, NO_PROXY: bypass, UNRELATED_KEY: 'hidden' },
      encoding: 'utf8', timeout: 5000, windowsHide: true, cwd: root,
    });
    assert.equal(child.status, 0, child.stderr);
    assert.deepEqual(JSON.parse(child.stdout).result, { proxy, bypass, foreign: false, authorized: true, tools:'DelegateTool' });
    for (const [readTextFile,writeTextFile,terminal,expected] of [
      [true,true,true,'DelegateTool'],
      [true,false,false,'DelegateTool,Read'],
      [true,true,true,'DelegateTool,Read,Write,Edit,MultiEdit,Bash'],
    ] as const) {
      if (!writeTextFile) appendFileSync(cliPath, '\n// tryAcpIntercept(' +
        ['Read','Write','Edit','MultiEdit','Bash'].map(name => '.isSupport'+name+'() .call'+name+'(').join(' '));
      const clientCapabilities = {fs:{readTextFile,writeTextFile},terminal};
      const probe = spawnSync(process.execPath, [launcher], {
        input: JSON.stringify({accessToken:'mock',cliPath,model:'fixture',effort:'low',clientCapabilities})+'\n',
        encoding:'utf8',timeout:5000,windowsHide:true,cwd:root,
      });
      assert.equal(probe.status,0,probe.stderr);
      assert.equal(JSON.parse(probe.stdout).result.tools,expected);
    }
    assert.doesNotMatch(readFileSync(join(root, 'profile', 'settings.json'), 'utf8'), /34567|mock|hidden/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
