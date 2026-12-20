const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const test = require('node:test');
const { manifests, readyTargets, validateManifest, validateLegacy, fileDigest } = require('./staged_release.cjs');
const { stagedPlan, uploadReleaseAssets } = require('./upload_release_assets.cjs');

const tag = 'v1.6.4';
const repo = 'example/test';
const target = 'windows-x86_64-msi';
const file = 'Cockpit.Tools_1.6.4_x64_en-US.msi';
const name = 'latest-' + target + '.json';
const data = { version: '1.6.4', signature: 'signature', url: 'https://github.com/' + repo + '/releases/download/' + tag + '/' + file };
const sha = value => 'sha256:' + crypto.createHash('sha256').update(value).digest('hex');
const asset = (name, content) => ({ name, digest: sha(content), state: 'uploaded', size: content.length });
const previous = Object.fromEntries(manifests.map(key => [key, sha('previous')]));

function fixture(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'staged-release-'));
  t.after(() => fs.rmSync(dir, { force: true, recursive: true }));
  const release = {
    tagName: tag, databaseId: 42, isDraft: false,
    assets: [...manifests.map(key => asset(key, 'previous')), asset(file, 'binary'), asset(file + '.sig', data.signature)],
  };
  const manifest = path.join(dir, name);
  fs.writeFileSync(manifest, JSON.stringify(data));
  const plan = (filename, prior = { version: '1.6.3' }) =>
    stagedPlan(release, tag, 42, filename, fileDigest(filename), repo, () => prior);
  return { release, dir, manifest, plan };
}

test('a CLI or a partial upload cannot launch a release, two ready targets are independent', t => {
  const { release } = fixture(t);
  release.assets.push(asset('cockpit-cli_1.6.4_linux_aarch64.tar.gz', 'cli'));
  assert.deepEqual(readyTargets(release, previous), []);
  const first = release.assets.find(a => a.name === name);
  first.digest = sha('new');
  first.state = 'starter';
  assert.deepEqual(readyTargets(release, previous), []);
  first.state = 'uploaded';
  assert.deepEqual(readyTargets(release, previous), [target]);
  release.assets.find(a => a.name === 'latest-linux-aarch64-deb.json').digest = sha('linux');
  assert.deepEqual(readyTargets(release, previous), [target, 'linux-aarch64-deb']);
  assert.ok(release.assets.find(a => a.name === 'latest.json').digest === previous['latest.json']);
});

test('repairing an interrupted upload still checks the package signature', t => {
  const { release, manifest, plan } = fixture(t);
  release.assets.find(a => a.name === name).state = 'starter';
  assert.equal(plan(manifest), 'replace');
  release.assets.find(a => a.name === file + '.sig').state = 'starter';
  assert.throws(() => plan(manifest), /mismatched signature/);
  assert.throws(() => stagedPlan(release, tag, 42, file + '.sig', sha('new'), repo), /existing binary/);
});

test('a staged updater requires the expected package, signature and release', t => {
  const { release, plan, manifest } = fixture(t);
  assert.equal(plan(manifest), 'replace');
  assert.equal(plan(manifest, data), 'skip');
  assert.throws(() => plan(manifest, { version: '1.7.0' }), /downgrade/);
  assert.throws(() => plan(manifest, { ...data, signature: 'changed' }), /active/);
  assert.throws(() => validateManifest(data, target, '1.6.5', repo, release), /version/);
  assert.throws(() => validateManifest(data, target, data.version, 'wrong/repo', release), /outside/);
  assert.throws(() => validateLegacy({ version: data.version, platforms: { [target]: data } }, data.version, repo, release));
  release.assets.find(a => a.name === file + '.sig').digest = sha('stale');
  assert.throws(() => plan(manifest), /mismatched signature/);
  release.assets.find(a => a.name === file + '.sig').digest = sha(data.signature);
  release.assets.find(a => a.name === file).state = 'starter';
  assert.throws(() => plan(manifest), /Missing package/);
});

test('only the exact workflow release can be supplemented, completed binaries cannot be replaced', t => {
  const { release, dir, plan } = fixture(t);
  const binary = path.join(dir, file);
  fs.writeFileSync(binary, 'binary');
  assert.equal(plan(binary), 'skip');
  fs.writeFileSync(binary, 'new');
  assert.equal(plan(binary), 'reuse');
  fs.writeFileSync(binary + '.sig', 'new signature');
  assert.equal(plan(binary + '.sig'), 'reuse');
  release.assets = release.assets.filter(a => a.name !== file);
  assert.equal(plan(binary + '.sig'), 'replace');
  assert.equal(plan(binary), 'create');
  for (const patch of [{ databaseId: 11 }, { isImmutable: true }, { tagName: 'v1.5.2' }]) {
    assert.throws(() => stagedPlan({ ...release, ...patch }, tag, 42, binary, 'hash', repo), /Unexpected/);
  }
});

test('a failed upload can finish after another platform publishes without overwriting any package', async t => {
  const { release, dir } = fixture(t);
  const binary = path.join(dir, 'other.deb');
  fs.writeFileSync(binary, 'deb');
  fs.writeFileSync(binary + '.sig', 'sig');
  let draft = true;
  const uploads = [];
  await uploadReleaseAssets(tag, [binary, binary + '.sig'], {
    releaseId: '42', repo, wait: async () => {}, log() {},
    run(args) {
      if (args[1] === 'view') return { status: 0, stdout: JSON.stringify({ ...release, isDraft: draft }) };
      assert.equal(args[1], 'upload');
      assert.ok(!args.includes('--clobber'));
      const local = args.at(-1);
      uploads.push(local);
      release.assets.push(asset(path.basename(local), fs.readFileSync(local)));
      if (draft) {
        draft = false;
        return { status: 1, stderr: 'HTTP 502' };
      }
      return { status: 0 };
    },
  });
  assert.deepEqual(uploads, [binary + '.sig', binary]);
});

test('a failed manifest replacement restores the previous file without reporting success', async t => {
  const { release, dir, manifest } = fixture(t);
  const previousDir = path.join(dir, 'old');
  fs.mkdirSync(previousDir);
  const backup = path.join(previousDir, name);
  fs.writeFileSync(backup, 'previous');
  const calls = [];
  await assert.rejects(uploadReleaseAssets(tag, [manifest], {
    releaseId: '42', repo, previousDir, readRemote: () => ({ version: '1.6.3' }),
    run(args) {
      if (args[1] === 'view') return { status: 0, stdout: JSON.stringify(release) };
      calls.push(args.at(-1));
      if (args.at(-1) === backup) return { status: 0 };
      release.assets = release.assets.filter(a => a.name !== name);
      return { status: 1, stderr: 'HTTP 422' };
    },
  }), /HTTP 422/);
  assert.deepEqual(calls, [manifest, backup]);
});
