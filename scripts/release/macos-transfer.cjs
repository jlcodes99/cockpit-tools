#!/usr/bin/env node
// Keep unsigned inputs out of the public release, even after another OS goes live.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { execFileSync, execFile, spawnSync } = require('node:child_process');
const { promisify } = require('node:util');
const { setTimeout: sleep } = require('node:timers/promises');
const { pipeline } = require('node:stream/promises');
const { createGzip, createGunzip } = require('node:zlib');
const { TARGETS, FILES, verifyInputs, sha256 } = require('./macos-universal.cjs');

const gh = (...args) => execFileSync('gh', args, { encoding: 'utf8', timeout: 60000, maxBuffer: 8 * 1024 * 1024 }).trim();
const api = (resource, ...args) => JSON.parse(gh('api', 'repos/{owner}/{repo}/' + resource, ...args));
const draftTag = runId => 'mac-inputs-' + runId;
const label = runId => 'Temporary macOS inputs for Actions run ' + runId;
const names = target => [...FILES.map(file => target + '.' + file + '.gz'), target + '.json'];

function checkDraft(draft, info) {
  if (!draft.draft || draft.tag_name !== draftTag(info.runId) || draft.name !== label(info.runId) ||
      draft.target_commitish !== info.commit || String(draft.id) !== String(info.id)) {
    throw Error('Wrong or public macOS transfer draft');
  }
  return draft;
}

function isLocalTag(tag, commit) {
  if (tag.object?.sha !== commit) throw Error('macOS build tag no longer points to this commit');
  return tag.message.split(/\r?\n/).includes('macOS: local');
}

function findDraft(runId) {
  const result = spawnSync('gh', ['release', 'view', draftTag(runId), '--json', 'databaseId', '--jq', '.databaseId'],
    { encoding: 'utf8', timeout: 60000 });
  if (result.error) throw result.error;
  if (result.status !== 0 && result.stderr.trim() === 'release not found') return null;
  if (result.status !== 0 || !/^\d+$/.test(result.stdout.trim())) throw Error('Draft lookup failed: ' + result.stderr);
  return api('releases/' + result.stdout.trim());
}

function prepare(info) {
  if (process.env.GITHUB_EVENT_NAME !== 'push') return;
  const ref = api('git/ref/tags/v' + info.version);
  if (ref.object.type !== 'tag' || !isLocalTag(api('git/tags/' + ref.object.sha), info.commit)) return;
  const name = draftTag(info.runId);
  const existing = findDraft(info.runId);
  const draft = existing || api('releases', '-f', 'tag_name=' + name, '-f', 'name=' + label(info.runId),
    '-f', 'target_commitish=' + info.commit, '-F', 'draft=true');
  checkDraft(draft, { ...info, id: draft.id });
  fs.appendFileSync(process.env.GITHUB_OUTPUT, 'mac_draft=' + draft.id + '\n');
}

function inspect(draft, info, target) {
  checkDraft(draft, info);
  if (!Object.hasOwn(TARGETS, target)) throw Error('Unexpected macOS target');
  const assets = names(target).map(name => draft.assets.find(a => a.name === name && a.state === 'uploaded'));
  for (const asset of assets.filter(Boolean)) {
    if (!info.actor || String(asset.uploader.id) !== String(info.actor)) {
      throw Error('Unsigned macOS input must come from the account that pushed the tag');
    }
  }
  if (!assets.at(-1)) return null;
  if (assets.some(asset => !asset?.size || !asset.digest)) throw Error('Incomplete macOS transfer');
  return assets;
}

async function compress(dir, target) {
  const files = names(target).map(n => path.join(dir, n));
  for (const [i, name] of FILES.entries()) {
    await pipeline(fs.createReadStream(path.join(dir, name)), createGzip({ level: 3 }), fs.createWriteStream(files[i]));
  }
  fs.copyFileSync(path.join(dir, 'manifest.json'), files.at(-1));
  return files;
}

function checkDigests(assets, dir) {
  for (const asset of assets) {
    if (asset.digest !== 'sha256:' + sha256(path.join(dir, asset.name))) throw Error('Bad upload digest: ' + asset.name);
  }
}

async function unpack(dir, info, target, assets, destination, lipo) {
  checkDigests(assets, dir);
  fs.copyFileSync(path.join(dir, target + '.json'), path.join(dir, 'manifest.json'));
  for (const [i, name] of FILES.entries()) {
    await pipeline(fs.createReadStream(path.join(dir, assets[i].name)), createGunzip(),
      fs.createWriteStream(path.join(dir, name), { mode: 0o755 }));
  }
  verifyInputs(info, dir, target, lipo);
  fs.mkdirSync(destination, { recursive: true });
  for (const name of FILES) {
    fs.copyFileSync(path.join(dir, name), path.join(destination, name));
    fs.chmodSync(path.join(destination, name), 0o755);
  }
}

async function upload(info, target, dir) {
  const read = () => inspect(api('releases/' + info.id), info, target);
  const files = await compress(dir, target);
  const existing = read();
  if (!existing) {
    // The manifest is the completion marker. A retry may only replace a partial transfer.
    const send = (...paths) => promisify(execFile)('gh', ['release', 'upload', draftTag(info.runId),
      '--clobber', '--', ...paths], { timeout: 600000 });
    await send(...files.slice(0, -1));
    await send(files.at(-1));
  }
  const assets = existing || read();
  if (!assets) throw Error('Missing macOS transfer manifest');
  checkDigests(assets, dir);
  console.log('Verified upload for', target);
}

async function receive(info, target) {
  for (let attempt = 0; attempt < 180; attempt++) {
    const assets = inspect(api('releases/' + info.id), info, target);
    if (!assets) {
      if (attempt % 6 === 0) console.log('Waiting for local macOS inputs:', target);
      await sleep(20000);
      continue;
    }
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cockpit-receive-'));
    try {
      execFileSync('gh', ['release', 'download', draftTag(info.runId), '--dir', dir,
        ...assets.flatMap(a => ['--pattern', a.name])], { timeout: 600000 });
      await unpack(dir, info, target, assets, path.resolve('target', target, 'release'));
      console.log('Verified macOS inputs:', target);
      return;
    } finally { fs.rmSync(dir, { recursive: true, force: true }); }
  }
  throw Error('No local macOS input within 60 minutes. Finish upload and re-run the failed jobs.');
}

async function main() {
  const [mode, target] = process.argv.slice(2);
  const info = {
    version: require('../../package.json').version, commit: process.env.GITHUB_SHA,
    runId: process.env.GITHUB_RUN_ID, actor: process.env.GITHUB_ACTOR_ID, id: process.env.MAC_DRAFT,
  };
  if (process.env.GITHUB_REF_NAME !== 'v' + info.version || !/^\d+$/.test(info.runId)) throw Error('Wrong tag or run');
  if (mode === 'prepare') return prepare(info);
  if (!/^\d+$/.test(info.id)) throw Error('Missing macOS transfer draft ID');
  if (mode === 'receive') return receive(info, target);
  if (mode !== 'cleanup') throw Error('Invalid transfer command');
  checkDraft(api('releases/' + info.id), info);
  gh('api', '--method', 'DELETE', 'repos/{owner}/{repo}/releases/' + info.id);
}

if (require.main === module) main().catch(error => { console.error(error.message); process.exitCode = 1; });
module.exports = { api, gh, checkDraft, isLocalTag, inspect, compress, unpack, upload, draftTag, label, findDraft };
