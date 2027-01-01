const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');

test('checksum discovery follows the workspace target and includes Linux installers', t => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'cockpit-bundle-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  for (const target of ['', path.join(cwd, 'custom target')]) {
    const bundle = path.join(target || path.join(cwd, 'target'), 'release', 'bundle');
    fs.mkdirSync(bundle, { recursive: true });
    const files = ['client.AppImage', 'client.deb', 'client.rpm', 'client.dmg'];
    for (const name of [...files, 'notes.txt']) fs.writeFileSync(path.join(bundle, name), name);
    const output = path.join(cwd, 'sums.txt');
    execFileSync(process.execPath, [path.join(__dirname, 'gen_checksums.cjs'), '--output', output], {
      cwd, env: { ...process.env, CARGO_TARGET_DIR: target }, windowsHide: true,
    });
    const lines = fs.readFileSync(output, 'utf8').trim().split('\n');
    assert.equal(lines.length, files.length);
    for (const name of files) assert.ok(lines.some(line => line.endsWith(name)));
  }
});
