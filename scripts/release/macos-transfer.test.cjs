const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { buildEnvironment, extractFrontend } = require('./build-local-macos.cjs');
const { compress, inspect, unpack, isLocalTag, label, draftTag } = require('./macos-transfer.cjs');
const { sha256, stageInputs, FILES, TARGETS } = require('./macos-universal.cjs');

const info = { actor: '123', id: '456', runId: '789', commit: 'b'.repeat(40), version: '1.2.3' };
const target = 'aarch64-apple-darwin';

async function fixture(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mac-transfer-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const dir = path.join(root, 'staged');
  const destination = path.join(root, 'received');
  const lipo = args => fs.readFileSync(args[1], 'utf8').split(':')[0];
  const release = path.join(root, 'cache', target, 'release');
  fs.mkdirSync(release, { recursive: true });
  fs.writeFileSync(path.join(root, 'package.json'), JSON.stringify({ version: info.version }));
  for (const file of FILES) fs.writeFileSync(path.join(release, file), 'arm64:' + file);
  stageInputs({ ...info, target, repoRoot: root, targetDir: path.join(root, 'cache'), outputDir: dir }, lipo);
  const files = await compress(dir, target);
  const draft = {
    draft: true, id: Number(info.id), tag_name: draftTag(info.runId), name: label(info.runId),
    target_commitish: info.commit,
    assets: files.map(file => ({
      name: path.basename(file), digest: 'sha256:' + sha256(file), state: 'uploaded',
      size: fs.statSync(file).size, uploader: { id: Number(info.actor) },
    })),
  };
  const receive = (options = info, run = lipo) =>
    unpack(dir, options, target, inspect(draft, info, target), destination, run);
  return { root, dir, destination, files, draft, receive };
}

test('only opt-in tags on the checked out commit use local macOS compilation', () => {
  const tag = { object: { sha: info.commit }, message: 'release v1.2.3\n' };
  assert.equal(isLocalTag(tag, info.commit), false);
  tag.message += '\nmacOS: local\n';
  assert.equal(isLocalTag(tag, info.commit), true);
  assert.throws(() => isLocalTag(tag, 'f'.repeat(40)), /commit/);
});

test('local compilers have separate persistent caches, no signing secrets or shared Cargo overrides', () => {
  const env = { HOME: '/test', PATH: '/bin', APPLE_PASSWORD: 'test', TAURI_SIGNING_PRIVATE_KEY: 'test',
    GH_TOKEN: 'test', RUSTFLAGS: 'extra', CARGO_TARGET_DIR: 'target' };
  const dirs = Object.keys(TARGETS).map(t => {
    const config = buildEnvironment(t, env);
    for (const key of ['APPLE_PASSWORD', 'TAURI_SIGNING_PRIVATE_KEY', 'GH_TOKEN', 'RUSTFLAGS', 'MACOSX_DEPLOYMENT_TARGET']) {
      assert.ok(!(key in config));
    }
    assert.ok(config.CARGO_TARGET_DIR.endsWith(t));
    assert.equal(config.CARGO_TARGET_DIR, buildEnvironment(t, env).CARGO_TARGET_DIR);
    return config.CARGO_TARGET_DIR;
  });
  assert.notEqual(dirs[0], dirs[1]);
});

test('only the same commit and matching frontend digest reach extraction', async t => {
  const { files, destination } = await fixture(t);
  const artifact = { name: 'build-inputs-release-frontend', workflow_run: { head_sha: info.commit }, digest: 'wrong' };
  assert.throws(() => extractFrontend(files[0], artifact, info.commit, destination), /frontend/);
  artifact.digest = 'sha256:' + sha256(files[0]);
  assert.throws(() => extractFrontend(files[0], artifact, 'wrong', destination), /frontend/);
  assert.equal(fs.existsSync(destination), false);
});

test('one completed architecture can be bundled before the other upload starts', async t => {
  const { draft, receive, destination } = await fixture(t);
  assert.equal(inspect(draft, info, 'x86_64-apple-darwin'), null);
  draft.assets.reverse();
  await receive();
  for (const file of FILES) assert.equal(fs.readFileSync(path.join(destination, file), 'utf8'), 'arm64:' + file);
});

test('partial uploads wait for the manifest and a missing binary after it is an error', async t => {
  const { draft } = await fixture(t);
  const marker = draft.assets.pop();
  assert.equal(inspect(draft, info, target), null);
  draft.assets.push(marker);
  draft.assets[0].state = 'starter';
  assert.throws(() => inspect(draft, info, target), /Incomplete/);
});

test('public releases, other runs, wrong IDs, commits and different uploaders cannot supply signing inputs', async t => {
  const { draft } = await fixture(t);
  for (const patch of [{ draft: false }, { tag_name: 'v1.2.3' }, { name: 'other' }, { id: 12 }, { target_commitish: 'other' }]) {
    assert.throws(() => inspect({ ...draft, ...patch }, info, target), /draft/);
  }
  draft.assets[0].uploader.id++;
  assert.throws(() => inspect(draft, info, target), /account/);
});

test('wrong version, SHA, run, architecture or corrupted archive cannot install either binary', async t => {
  const { receive, files, destination } = await fixture(t);
  for (const patch of [{ version: '1.2.4' }, { commit: 'f'.repeat(40) }, { runId: '1234' }]) {
    await assert.rejects(receive({ ...info, ...patch }), /mismatched/);
  }
  await assert.rejects(receive(info, () => 'x86_64'), /architectures/);
  fs.appendFileSync(files[0], 'corrupt');
  await assert.rejects(receive(), /digest/);
  assert.equal(fs.existsSync(destination), false);
});
