const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { prepareCockpitCliBundle } = require('../cockpit-cli-bundle.cjs');

function fixture(t) {
  const repoRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'cockpit-cli-bundle-'));
  t.after(() => fs.rmSync(repoRoot, { recursive: true, force: true }));
  return repoRoot;
}

test('stages the selected Windows CLI and inserts its Tauri config before Cargo arguments', (t) => {
  const repoRoot = fixture(t);
  const target = 'aarch64-pc-windows-msvc';
  const tauriArgs = ['build', '--target', target, '--config', 'src-tauri/frontend.conf.json'];
  const forwardedArgs = ['--', '--locked'];
  const output = prepareCockpitCliBundle({
    args: [...tauriArgs, ...forwardedArgs], platform: 'win32', repoRoot,
    run(command, cargoArgs) {
      assert.equal(command, 'cargo');
      assert.deepEqual(cargoArgs, ['build', '--locked', '--package', 'cockpit-cli', '--release', '--target', target]);
      const release = path.join(repoRoot, 'target', target, 'release');
      fs.mkdirSync(release, { recursive: true });
      fs.writeFileSync(path.join(release, 'cockpit-cli.exe'), 'arm64 CLI');
    },
  });
  const configPath = path.join('.tmp', 'cockpit-cli', 'release', `tauri.${target}.conf.json`);
  assert.deepEqual(output, [...tauriArgs, '--config', configPath, ...forwardedArgs]);
  const config = JSON.parse(fs.readFileSync(path.resolve(repoRoot, configPath)));
  const [sidecar] = config.bundle.externalBin;
  assert.equal(fs.readFileSync(path.resolve(repoRoot, 'src-tauri', `${sidecar}-${target}.exe`), 'utf8'), 'arm64 CLI');
});

test('bundles the existing Universal CLI without rebuilding', (t) => {
  const repoRoot = fixture(t);
  const target = 'universal-apple-darwin';
  const release = path.join(repoRoot, 'target', target, 'release');
  fs.mkdirSync(release, { recursive: true });
  fs.writeFileSync(path.join(release, 'cockpit-cli'), 'universal CLI');
  const args = prepareCockpitCliBundle({
    args: ['bundle', '--target', target], platform: 'darwin', repoRoot,
    run: () => assert.fail('CLI should already have been merged'),
  });
  const config = JSON.parse(fs.readFileSync(path.resolve(repoRoot, args.at(-1))));
  assert.equal(fs.readFileSync(path.resolve(repoRoot, 'src-tauri', `${config.bundle.externalBin[0]}-${target}`), 'utf8'), 'universal CLI');
});

test('keeps Linux, developer startup and unbundled builds on their existing paths', () => {
  for (const [platform, args] of [
    ['linux', ['build']], ['darwin', ['dev']], ['darwin', ['build', '--no-bundle']],
  ]) {
    assert.equal(prepareCockpitCliBundle({ args, platform }), args);
  }
});
