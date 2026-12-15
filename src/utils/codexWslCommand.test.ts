import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { codexWslCommand } from './codexWslCommand';

test('never put imported paths, shell syntax or the default profile in a WSL command', () => {
  for (const value of ['default', '../.codex', '$(id)', 'a";exit', '']) {
    assert.equal(codexWslCommand(value), null);
  }
});

test('WSL shell scopes two profiles independently and preserves the parent', {skip:process.platform === 'win32'}, () => {
  const root = mkdtempSync(join(tmpdir(), 'wsl home '));
  try {
    writeFileSync(join(root, 'codex'), [
      '#!/bin/sh', 'set -eu', 'test "$CODEX_HOME" = "$CODEX_SQLITE_HOME"',
      'test -z "${OPENAI_API_KEY-}${CODEX_API_KEY-}"', 'test "$2" = \'cli_auth_credentials_store="file"\'',
      'echo "$CODEX_HOME" > "$CODEX_HOME/check"',
    ].join('\n'), {mode:0o700});
    for (const id of ['a', 'b', 'a']) {
      const uuid = id.repeat(8) + '-1111-2222-3333-444444444444';
      const cmd = codexWslCommand(uuid);
      assert.ok(cmd);
      execFileSync('/bin/sh', ['-ec', cmd + ' && test "$CODEX_HOME" = original'], {
        env: {HOME:root, PATH:root + ':/usr/bin:/bin', CODEX_HOME:'original', OPENAI_API_KEY:'dummy', CODEX_API_KEY:'dummy'},
      });
      const path = join(root, '.codex-cockpit', uuid);
      assert.equal(readFileSync(join(path, 'check'), 'utf8').trim(), path);
    }
  } finally { rmSync(root, {recursive:true, force:true}); }
});
