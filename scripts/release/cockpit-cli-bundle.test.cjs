const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { prepareCockpitCliBundle } = require('../cockpit-cli-bundle.cjs');

function fixture(t) {
  const repoRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'cockpit-cli-bundle-'));
  // These tests write their own CLI under the fixture root. A developer's
  // shared Cargo cache may contain real binaries, including an intentionally
  // missing input in the prebuilt-bundle test.
  const previousTarget = process.env.CARGO_TARGET_DIR;
  delete process.env.CARGO_TARGET_DIR;
  t.after(() => {
    if (previousTarget === undefined) delete process.env.CARGO_TARGET_DIR;
    else process.env.CARGO_TARGET_DIR = previousTarget;
    fs.rmSync(repoRoot, { recursive: true, force: true });
  });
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

test('bundles the existing Universal CLI from a custom Cargo target without rebuilding', (t) => {
  const repoRoot = fixture(t);
  const target = 'universal-apple-darwin';
  process.env.CARGO_TARGET_DIR = path.join(repoRoot, 'custom cache');
  const release = path.join(process.env.CARGO_TARGET_DIR, target, 'release');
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

test('verified macOS bundle uses the supplied CLI and never silently rebuilds a missing one', t => {
  const repoRoot = fixture(t);
  for (const target of ['aarch64-apple-darwin', 'x86_64-apple-darwin']) {
    const input = { args: ['bundle', '--target', target], repoRoot, platform: 'darwin',
      toolchainOptions: { env: { COCKPIT_PREBUILT_MAC_CLI: '1' } },
      run: () => assert.fail('unexpected Cargo invocation') };
    assert.throws(() => prepareCockpitCliBundle(input), /ENOENT/);
    const dir = path.join(repoRoot, 'target', target, 'release');
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'cockpit-cli'), target);
    prepareCockpitCliBundle(input);
    const staged = path.join(repoRoot, '.tmp/cockpit-cli/release', 'cockpit-cli-bundled-' + target);
    assert.equal(fs.readFileSync(staged, 'utf8'), target);
    let builds = 0;
    const run = () => { builds++; };
    prepareCockpitCliBundle({ ...input, run, toolchainOptions: {} });
    prepareCockpitCliBundle({ ...input, run, args: ['build', '--target', target] });
    assert.equal(builds, 2);
  }
});
