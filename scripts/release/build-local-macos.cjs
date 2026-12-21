#!/usr/bin/env node
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync, spawn } = require('node:child_process');
const { stageInputs, TARGETS, verifyInputs, sha256 } = require('./macos-universal.cjs');

const { setTimeout: sleep } = require('node:timers/promises');
const { gh, api, findDraft, inspect, upload } = require('./macos-transfer.cjs');

const root = path.resolve(__dirname, '../..');
const cache = path.join(os.homedir(), 'Library/Caches/cockpit-release/macos');
const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();

function buildEnvironment(target, env = process.env) {
  return {
    PATH: env.PATH, HOME: env.HOME, TMPDIR: env.TMPDIR, LANG: env.LANG,
    RUSTUP_TOOLCHAIN: '1.100.0', CI: 'true',
    CARGO_BUILD_JOBS: String(Math.max(1, Math.floor(os.availableParallelism() / 2))),
    CARGO_TARGET_DIR: path.join(cache, target),
  };
}

function command(cmd, args, cwd, env) {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd, args, { cwd, env, stdio: 'inherit' });
    child.on('error', reject);
    child.on('close', (code, signal) => {
      if (code === 0) resolve();
      else reject(Error(cmd + ' ' + args.join(' ') + ' failed: ' + (signal || code)));
    });
  });
}

async function buildTarget(source, target, outputDir, identity) {
  const env = buildEnvironment(target);
  const start = Date.now();
  console.log('Building', target, 'with', env.CARGO_BUILD_JOBS, 'jobs in', env.CARGO_TARGET_DIR);
  await command('cargo', ['build', '--locked', '--release', '--target', target, '-p', 'cockpit-cli'], source, env);
  // Let the same Tauri CLI as the hosted build choose the deployment target and production features.
  await command(process.execPath, ['scripts/tauri.cjs', 'build', '--ci', '--target', target, '--no-bundle',
    '--config', 'src-tauri/tauri.prebuilt-frontend.conf.json', '--', '--locked'], source, env);
  stageInputs({ ...identity, target, outputDir, repoRoot: source, targetDir: env.CARGO_TARGET_DIR });
  console.log('Built', target, 'in', Math.round((Date.now() - start) / 1000), 'seconds');
}

function extractFrontend(zip, artifact, commit, destination) {
  if (artifact.workflow_run.head_sha !== commit || artifact.name !== 'build-inputs-release-frontend' ||
      'sha256:' + sha256(zip) !== artifact.digest) throw Error('Invalid production frontend artifact');
  execFileSync('unzip', ['-q', zip, '-d', destination]);
}

async function downloadFrontend(runId, commit, tmp, destination) {
  for (let attempt = 0; attempt < 36; attempt++) {
    const { artifacts } = api('actions/runs/' + runId + '/artifacts?name=build-inputs-release-frontend');
    const artifact = artifacts.find(a => a.name === 'build-inputs-release-frontend' && !a.expired);
    if (artifact) {
      const zip = path.join(tmp, 'frontend.zip');
      const fd = fs.openSync(zip, 'wx');
      try {
        execFileSync('gh', ['api', 'repos/{owner}/{repo}/actions/artifacts/' + artifact.id + '/zip'],
          { timeout: 300000, stdio: ['ignore', fd, 'inherit'] });
      } finally { fs.closeSync(fd); }
      return extractFrontend(zip, artifact, commit, destination);
    }
    await sleep(10000);
  }
  throw Error('Missing production frontend for Actions run ' + runId);
}

async function build({ commit, runId, version }, output, onReady, targets = Object.keys(TARGETS)) {
  if (process.platform !== 'darwin') throw Error('Use a Mac to build both macOS targets');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cockpit-mac-'));
  try {
    const archive = path.join(tmp, 'source.tar');
    const source = path.join(tmp, 'source');
    fs.mkdirSync(source);
    execFileSync('git', ['archive', '--format=tar', '-o', archive, commit], { cwd: root });
    execFileSync('tar', ['-xf', archive, '-C', source]);
    const env = buildEnvironment('frontend');
    await command('npm', ['ci', '--prefer-offline', '--no-audit', '--no-fund'], source, env);
    if (runId === '0') {
      await command('npm', ['exec', '--', 'vite', 'build'], source, env);
    } else {
      await downloadFrontend(runId, commit, tmp, path.join(source, 'dist'));
    }
    // Tauri and SwiftPM write generated files into the source tree. Give each
    // architecture its own snapshot, sharing only the completed frontend.
    const results = await Promise.allSettled(targets.map(async target => {
      const checkout = path.join(tmp, target);
      fs.mkdirSync(checkout);
      execFileSync('tar', ['-xf', archive, '-C', checkout]);
      fs.symlinkSync(path.join(source, 'node_modules'), path.join(checkout, 'node_modules'), 'dir');
      fs.cpSync(path.join(source, 'dist'), path.join(checkout, 'dist'), { recursive: true });
      const dir = path.join(output, target);
      await buildTarget(checkout, target, dir, { commit, runId, version });
      if (onReady) await onReady(target, dir);
    }));
    const errors = results.filter(result => result.status === 'rejected');
    if (errors.length) throw new AggregateError(errors.map(e => e.reason), 'macOS build or transfer failed');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

async function findTransfer(tag, commit) {
  const actor = gh('api', 'user', '--jq', '.id');
  for (let attempt = 0; attempt < 36; attempt++) {
    const runs = JSON.parse(gh('run', 'list', '--workflow', 'release.yml', '--event', 'push',
      '--commit', commit, '--json', 'databaseId,headBranch,status,headSha,conclusion'));
    const run = runs.find(r => r.headBranch === tag && r.headSha === commit);
    if (run) {
      if (run.status === 'completed' && run.conclusion === 'success') throw Error('Release already complete');
      const runId = String(run.databaseId);
      const draft = findDraft(runId);
      if (draft) {
        if (String(api('actions/runs/' + runId).actor.id) !== actor) {
          throw Error('Use the same GitHub account for pushing the tag and uploading unsigned binaries');
        }
        return { id: draft.id, runId, actor, commit, version: tag.slice(1) };
      }
      if (run.status === 'completed') throw Error('No macOS draft. Check the release preparation job.');
    }
    console.log('Waiting for release.yml to prepare the upload for', tag);
    await sleep(10000);
  }
  throw Error('No transfer draft after 6 minutes. Check release.yml, then repeat the upload command.');
}

async function publishInputs(tag) {
  if (!/^v\d+\.\d+\.\d+$/.test(tag)) throw Error('Require a release tag, e.g. v1.2.3');
  const ref = 'refs/tags/' + tag;
  const commit = git('rev-parse', ref + '^{commit}');
  if (!git('cat-file', 'tag', ref).split(/\r?\n/).includes('macOS: local') ||
      'v' + JSON.parse(git('show', commit + ':package.json')).version !== tag) {
    throw Error('Expected a matching annotated tag with macOS: local');
  }
  const info = await findTransfer(tag, commit);
  const pending = path.join(cache, 'pending', info.runId);
  const draft = api('releases/' + info.id);
  const targets = Object.keys(TARGETS).filter(target => !inspect(draft, info, target));
  const missing = [];
  for (const target of targets) {
    const dir = path.join(pending, target);
    if (fs.existsSync(path.join(dir, 'manifest.json'))) {
      verifyInputs(info, dir, target);
      await upload(info, target, dir);
    } else {
      fs.rmSync(dir, { recursive: true, force: true });
      missing.push(target);
    }
  }
  if (missing.length) await build(info, pending, (target, dir) => upload(info, target, dir), missing);
  fs.rmSync(pending, { recursive: true, force: true });
  console.log('Both macOS inputs transferred. Check signing and notarization in Actions run', info.runId);
}

async function main() {
  const [action, tag] = process.argv.slice(2);
  if (action === 'upload' && tag) return publishInputs(tag);
  if (action && action !== 'preview') throw Error('Usage: npm run release:mac -- preview | upload vX.Y.Z');
  const commit = git('rev-parse', 'HEAD');
  const version = JSON.parse(git('show', commit + ':package.json')).version;
  const output = fs.mkdtempSync(path.join(os.tmpdir(), 'cockpit-mac-preview-'));
  console.log('Local preview only', commit, version, output);
  await build({ commit, version, runId: '0' }, output);
}

if (require.main === module) main().catch(error => { console.error(error); process.exitCode = 1; });
module.exports = { build, buildEnvironment, extractFrontend };
