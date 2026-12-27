#!/usr/bin/env node

const fs = require("node:fs");
const path = require("node:path");
const { spawnSync } = require("node:child_process");
const { setTimeout: sleep } = require("node:timers/promises");

const staged = require('./staged_release.cjs');

const MAX_ATTEMPTS = 5;
const RETRY_DELAY_MS = 2000;

function commandFailure(result) {
  const err = result?.error ?? result;
  return [result?.stderr, result?.stdout, err?.message]
    .filter(Boolean)
    .join("\n")
    .trim() || `gh exited with status ${result?.status} (${result?.signal || "no signal"})`;
}

function isRetryableFailure(result) {
  const err = result?.error ?? result;
  const message = commandFailure(result);
  // Explicit HTTP errors take precedence over incidental words in a response.
  const httpStatus = /\bHTTP\s+(\d{3})\b/i.exec(message);
  if (httpStatus) {
    const status = Number(httpStatus[1]);
    return status === 429 || (status >= 500 && status <= 599);
  }
  return ["ETIMEDOUT", "ECONNRESET", "ECONNREFUSED", "EAI_AGAIN"].includes(err?.code)
    || /\b(?:unexpected EOF|EOF|i\/o timeout|TLS handshake timeout|connection reset by peer|socket hang up|context deadline exceeded|temporary failure in name resolution)\b/i.test(message);
}

function runGh(args) {
  return spawnSync("gh", args, {
    encoding: "utf8",
    shell: false,
    timeout: ["upload", "download"].includes(args[1]) ? 10 * 60 * 1000 : 60 * 1000,
    maxBuffer: 1024 * 1024,
    windowsHide: true,
  });
}

// Only the tagged release workflow passes the numeric ID from prepare-release.
// Preserve uploaded binaries across retries, including non-reproducible signed
// bundles. A signature is uploaded first so an interrupted attempt can repair
// an orphan .sig without ever replacing an already distributed package.
function stagedPlan(release, tag, id, asset, localHash, repo, readRemote = staged.readRemote) {
  staged.assertRelease(release, tag, id);
  const name = path.basename(asset);
  const existing = staged.remoteAsset(release, name);
  const same = existing?.digest === localHash;
  // GitHub can leave an empty starter asset after a failed upload.
  const upload = release.assets.some(a => a.name === name && a.state === 'starter') ? 'replace' : 'create';
  if (staged.manifests.includes(name)) {
    const data = JSON.parse(fs.readFileSync(asset, 'utf8'));
    const version = tag.slice(1);
    if (name === 'latest.json') staged.validateLegacy(data, version, repo, release);
    else staged.validateManifest(data, name.slice(7, -5), version, repo, release);
    if (same) return 'skip';
    if (!existing) return upload;
    const prior = readRemote(tag, name);
    if (prior.version === version) {
      if (name !== 'latest.json' && prior.url === data.url && prior.signature === data.signature) return 'skip';
      throw Error('Refusing to replace an active updater manifest: ' + name);
    }
    if (!staged.older(prior.version, version)) throw Error('Refusing to downgrade ' + name);
    return 'replace';
  }
  if (name === 'SHA256SUMS.txt') {
    if (!same && existing) throw Error('Already finalized ' + tag);
    return same ? 'skip' : upload;
  }
  if (same) return 'skip';
  if (!existing) {
    if (name.endsWith('.sig') && staged.remoteAsset(release, name.slice(0, -4))) {
      throw Error('Cannot attach a new signature to an existing binary: ' + name);
    }
    return upload;
  }
  if (name.endsWith('.sig') && !staged.remoteAsset(release, name.slice(0, -4))) return 'replace';
  return 'reuse';
}

async function uploadReleaseAssets(tag, files, options = {}) {
  try {
    await uploadFiles(tag, files, options);
  } catch (error) {
    // gh --clobber deletes the old JSON before uploading its replacement.
    // If only the delete succeeded, restore only the missing fallback files.
    if (options.releaseId) {
      const run = options.run || runGh;
      const previous = options.previousDir || path.join('release-metadata', 'previous-updaters');
      for (const file of files) {
        const name = path.basename(file);
        const backup = path.join(previous, name);
        if (!staged.manifests.includes(name) || !fs.existsSync(backup)) continue;
        const result = run(['release', 'view', tag, '--json', staged.releaseFields]);
        if (result.status !== 0) throw Error(error.message + '; recovery lookup failed: ' + commandFailure(result));
        const release = JSON.parse(result.stdout);
        staged.assertRelease(release, tag, options.releaseId);
        if (staged.remoteAsset(release, name)) continue;
        const restored = run(['release', 'upload', tag, '--clobber', '--', backup]);
        if (restored.status !== 0) throw Error(error.message + '; recovery failed: ' + commandFailure(restored));
      }
    }
    throw error;
  }
}

async function uploadFiles(tag, files, options) {
  const run = options.run || runGh;
  const wait = options.wait || sleep;
  const log = options.log || console.log;
  const maxAttempts = options.maxAttempts ?? MAX_ATTEMPTS;
  const delayMs = options.delayMs ?? RETRY_DELAY_MS;
  if (!/^v\d+\.\d+\.\d+$/.test(tag) || !files.length) {
    throw new Error("Usage: upload_release_assets.cjs v<major>.<minor>.<patch> <asset> [...assets]");
  }
  if (!Number.isInteger(maxAttempts) || maxAttempts < 1 || maxAttempts > MAX_ATTEMPTS || !Number.isFinite(delayMs) || delayMs < 0) {
    throw new Error("Invalid upload retry limits");
  }
  const id = options.releaseId;
  const assets = files.map((file) => path.resolve(file));
  const names = new Set();
  for (const asset of assets) {
    if (!fs.statSync(asset).isFile()) throw new Error(`Release asset is not a file: ${asset}`);
    const name = path.basename(asset);
    if (names.has(name)) throw new Error(`Duplicate release asset name: ${name}`);
    names.add(name);
  }

  if (id) assets.sort((a, b) => Number(b.endsWith('.sig')) - Number(a.endsWith('.sig')));
  for (const asset of assets) {
    const name = path.basename(asset);
    const localHash = id && staged.fileDigest(asset);
    for (let attempt = 1; attempt <= maxAttempts; attempt += 1) {
      let result = run(["release", "view", tag, "--json", ...(id ? [staged.releaseFields] : ["isDraft", "--jq", ".isDraft"])]);
      let phase = "release lookup";
      if (result.status === 0 && !result.error) {
        let action = "replace";
        let release;
        if (id) {
          release = JSON.parse(result.stdout);
          action = stagedPlan(release, tag, id, asset, localHash, options.repo, options.readRemote);
          if (action === 'skip') break;
        } else if (result.stdout.trim() !== "true") {
          throw new Error(`Release ${tag} is not a draft; refusing to mutate a published release.`);
        }
        if (action === 'reuse') {
          phase = 'asset recovery';
          result = run(['release', 'download', tag, '--pattern', name, '--dir', path.dirname(asset), '--clobber']);
          if (result.status === 0 && staged.fileDigest(asset) !== staged.remoteAsset(release, name).digest) {
            throw Error('Downloaded asset changed: ' + name);
          }
        } else {
          phase = "asset upload";
          result = run(["release", "upload", tag, ...(action === "replace" ? ["--clobber"] : []), "--", asset]);
        }
        if (result.status === 0 && !result.error) {
          log(action === 'reuse' ? 'Reused ' + name : 'Uploaded ' + name);
          break;
        }
      }

      const detail = commandFailure(result);
      if (!isRetryableFailure(result) || attempt === maxAttempts) {
        throw new Error(`${phase} failed for ${path.basename(asset)} (${attempt}/${maxAttempts}): ${detail}`);
      }
      const backoff = delayMs * (2 ** (attempt - 1));
      log(`${phase} failed for ${path.basename(asset)} (${attempt}/${maxAttempts}): ${detail}. Retrying in ${backoff}ms.`);
      await wait(backoff);
      // Re-read release and asset state before every retry.
    }
  }
}

if (require.main === module) {
  const tag = process.argv[2] || "";
  const files = process.argv.slice(3);
  const releaseId = process.env.STAGED_RELEASE_ID;
  const repo = process.env.GITHUB_REPOSITORY;
  if (releaseId && (process.env.GITHUB_REF_NAME !== tag || tag !== "v" + require("../../package.json").version || !repo)) {
    throw Error("Staged upload must match the workflow tag");
  }
  uploadReleaseAssets(tag, files, { releaseId, repo }).then(async () => {
    if (!releaseId) return;
    const release = staged.view(tag);
    staged.assertRelease(release, tag, releaseId);
    const subset = [];
    for (const file of files) {
      const name = path.basename(file);
      const stored = staged.remoteAsset(release, name);
      if (name.startsWith('latest-') && name.endsWith('.json')) {
        const target = name.slice(7, -5);
        const manifest = staged.readRemote(tag, name);
        staged.validateManifest(manifest, target, tag.slice(1), repo, release);
        subset.push(target);
      } else if (stored?.digest !== staged.fileDigest(file)) {
        throw Error('Release upload checksum mismatch: ' + name);
      }
    }
    if (subset.length && !release.isDraft) await staged.verifyPublic(tag.slice(1), repo, subset);
  }).catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}

module.exports = { uploadReleaseAssets, isRetryableFailure, stagedPlan };
