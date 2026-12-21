#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');
const { setTimeout: sleep } = require('node:timers/promises');
const { TARGET_SPECS } = require('./build_target_latest_json.cjs');
const { validatePlatformEntry, verifyWithRetry } = require('./verify_published_updater_manifests.cjs');

const targets = Object.keys(TARGET_SPECS);
const manifestName = target => 'latest-' + target + '.json';
const manifests = [...targets.map(manifestName), 'latest.json'];
const gh = (...args) => execFileSync('gh', args, {
  encoding: 'utf8', timeout: 120000, windowsHide: true, maxBuffer: 4 * 1024 * 1024,
}).trim();
const releaseFields = 'databaseId,tagName,isDraft,isImmutable,assets';
const view = tag => JSON.parse(gh('release', 'view', tag, '--json', releaseFields));
const currentTag = () => gh('release', 'view', '--json', 'tagName', '--jq', '.tagName');
const remoteAsset = (release, name) => release.assets.find(a => a.name === name && a.state === 'uploaded');
const digest = data => 'sha256:' + crypto.createHash('sha256').update(data).digest('hex');

function fileDigest(file) {
  const hash = crypto.createHash('sha256');
  const buffer = Buffer.alloc(1024 * 1024);
  const fd = fs.openSync(file, 'r');
  try {
    let count;
    while ((count = fs.readSync(fd, buffer, 0, buffer.length, null)) > 0) hash.update(buffer.subarray(0, count));
    return 'sha256:' + hash.digest('hex');
  } finally {
    fs.closeSync(fd);
  }
}

function older(a, b) {
  if (![a, b].every(v => /^\d+\.\d+\.\d+$/.test(v))) throw Error('Invalid version comparison');
  const left = a.split('.').map(Number);
  const right = b.split('.').map(Number);
  const i = left.findIndex((n, index) => n !== right[index]);
  return i >= 0 && left[i] < right[i];
}

function assertRelease(release, tag, id) {
  if (!id || String(release.databaseId) !== String(id) || release.tagName !== tag || release.isImmutable) {
    throw Error('Unexpected or immutable release for ' + tag);
  }
}

function readRemote(tag, name) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'updater-'));
  try {
    gh('release', 'download', tag, '--pattern', name, '--dir', dir);
    return JSON.parse(fs.readFileSync(path.join(dir, name), 'utf8'));
  } finally {
    fs.rmSync(dir, { force: true, recursive: true });
  }
}

function validateManifest(manifest, target, version, repo, release) {
  if (manifest.version !== version) throw Error('Wrong updater version for ' + target);
  const url = validatePlatformEntry(manifest, target,
    'https://github.com/' + repo + '/releases/download/v' + version, target);
  const file = decodeURIComponent(path.posix.basename(new URL(url).pathname));
  const pkg = remoteAsset(release, file);
  const sig = remoteAsset(release, file + '.sig');
  if (!pkg?.size || !pkg.digest || sig?.digest !== digest(manifest.signature)) {
    throw Error('Missing package or mismatched signature for ' + target);
  }
  return file;
}

function validateLegacy(manifest, version, repo, release) {
  for (const target of targets) {
    validateManifest({ ...manifest.platforms?.[target], version: manifest.version }, target, version, repo, release);
  }
}

function verifyPublic(version, repo, subset) {
  return verifyWithRetry({
    version, targets: subset, verifyLegacy: false, attempts: 12, delayMs: 5000, timeoutMs: 30000,
    latestBaseUrl: 'https://github.com/' + repo + '/releases/latest/download',
    releaseBaseUrl: 'https://github.com/' + repo + '/releases/download/v' + version,
  });
}

// Seed the previous versions before any builder can publish. Preserve every
// already completed target when a failed run is restarted.
async function prepare(tag, repo) {
  const release = view(tag);
  const previous = currentTag();
  if (release.isImmutable || (!release.isDraft && previous !== tag) ||
      (release.isDraft && !older(previous.slice(1), tag.slice(1)))) {
    throw Error('Refusing to publish over a different or newer release');
  }
  const directory = 'previous-updaters';
  fs.mkdirSync(directory, { recursive: true });
  if (release.isDraft) {
    gh('release', 'download', previous, '--pattern', 'latest*.json', '--dir', directory);
    const base = view(previous);
    for (const name of manifests) {
      const file = path.join(directory, name);
      if (fileDigest(file) !== remoteAsset(base, name)?.digest) throw Error('Invalid previous ' + name);
      const data = JSON.parse(fs.readFileSync(file, 'utf8'));
      // A previous release can itself still have a mix of versions.
      const source = data.version === previous.slice(1) ? base : view('v' + data.version);
      if (!older(data.version, tag.slice(1))) throw Error('Invalid fallback version');
      if (name === 'latest.json') validateLegacy(data, data.version, repo, source);
      else validateManifest(data, name.slice(7, -5), data.version, repo, source);
    }
    const missing = manifests.filter(name => !remoteAsset(release, name));
    if (missing.length) {
      const { uploadReleaseAssets } = require('./upload_release_assets.cjs');
      await uploadReleaseAssets(tag, missing.map(name => path.join(directory, name)));
    }
  }
  fs.appendFileSync(process.env.GITHUB_OUTPUT, 'id=' + release.databaseId + '\n');
}

function readyTargets(release, previous) {
  if (!manifests.every(name => remoteAsset(release, name)?.digest)) return [];
  return targets.filter(target => {
    const name = manifestName(target);
    return remoteAsset(release, name).digest !== previous[name];
  });
}

// One job owns the draft-to-public transition. Other jobs write disjoint
// target names, never edit the release, and never wait for slower platforms.
async function publishFirst(tag, repo, id) {
  const version = tag.slice(1);
  const previous = {};
  const initial = view(tag);
  assertRelease(initial, tag, id);
  if (!initial.isDraft) {
    if (currentTag() !== tag) throw Error('Release is no longer current');
    const ready = targets.filter(target => remoteAsset(initial, manifestName(target)) &&
      readRemote(tag, manifestName(target)).version === version);
    if (!ready.length) throw Error('No published desktop target to verify');
    return verifyPublic(version, repo, ready);
  }
  for (const name of manifests) previous[name] = fileDigest(path.join('release-metadata/previous-updaters', name));
  for (let attempt = 0; attempt < 360; attempt++) {
    let release;
    try {
      release = view(tag);
    } catch (error) {
      if (!require('./upload_release_assets.cjs').isRetryableFailure(error)) throw error;
      console.warn(error.message);
      await sleep(20000);
      continue;
    }
    assertRelease(release, tag, id);
    const ready = readyTargets(release, previous);
    if (ready.length) {
      for (const target of ready) {
        validateManifest(readRemote(tag, manifestName(target)), target, version, repo, release);
      }
      if (!older(currentTag().slice(1), version)) throw Error('A newer release has already been published');
      gh('release', 'edit', tag, '--draft=false', '--prerelease=false', '--latest');
      console.log('Published ' + tag + ' for ' + ready.join(', '));
      return verifyPublic(version, repo, ready);
    }
    if (attempt % 3 === 0) {
      const jobs = JSON.parse(gh('api', 'repos/' + repo + '/actions/runs/' + process.env.GITHUB_RUN_ID + '/jobs?per_page=100')).jobs;
      const builds = jobs.filter(job => job.name.startsWith('🏗️ Build:') && !/Universal|CLI/.test(job.name));
      if (builds.length >= 6 && builds.every(job => job.status === 'completed')) {
        if (!builds.some(job => job.conclusion === 'success')) throw Error('All desktop builds failed');
      }
    }
    await sleep(20000);
  }
  throw Error('Timed out waiting for a signed desktop update');
}

async function main() {
  const [action, tag] = process.argv.slice(2);
  const repo = process.env.GITHUB_REPOSITORY;
  if (!repo || tag !== process.env.GITHUB_REF_NAME || tag !== 'v' + require('../../package.json').version) {
    throw Error('Release tag, checkout and version must match');
  }
  if (action === 'prepare') return prepare(tag, repo);
  if (action === 'publish') return publishFirst(tag, repo, process.env.STAGED_RELEASE_ID);
  throw Error('Expected prepare or publish');
}

if (require.main === module) main().catch(error => {
  console.error(error.message);
  process.exitCode = 1;
});
module.exports = {
  releaseFields, assertRelease, validateManifest, validateLegacy, readyTargets, fileDigest,
  view, remoteAsset, older, readRemote, verifyPublic, manifests,
};
