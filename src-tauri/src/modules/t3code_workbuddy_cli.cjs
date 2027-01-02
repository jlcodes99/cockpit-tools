'use strict';

// A T3 provider can outlive a sign-in. Verify the actual ACP peer before
// creating or resuming a session and before each prompt. Keep the identity
// reply (which can contain credentials) off the client's protocol stream.
const { createHash, randomUUID } = require('node:crypto');
const { spawn } = require('node:child_process');
const { readFileSync, statSync } = require('node:fs');
const { dirname, isAbsolute, join } = require('node:path');
const { createInterface } = require('node:readline');
const { once } = require('node:events');

const json = file => JSON.parse(readFileSync(file, 'utf8'));
const frame = data => JSON.stringify({ jsonrpc: '2.0', ...data }) + '\n';
const guarded = new Set(['session/new', 'session/load', 'session/resume', 'session/fork', 'session/prompt']);

function start() {
  const binding = json(join(__dirname, 'binding-meta.json'));
  const cfg = json(join(__dirname, 'auth-secret.json'));
  if (cfg.source === 'login-required' && cfg.domestic === true && binding.platform === 'workbuddy'
      && binding.accountId && binding.accountId === cfg.accountId) {
    // An old T3 provider may be probed before its owner signs in again.
    // Answer locally without launching a CLI or contacting a model.
    createInterface({ input: process.stdin }).on('line', line => {
      let request;
      try { request = JSON.parse(line); } catch { return; }
      const { id, method } = request;
      if (id == null) return;
      process.stdout.write(frame(method === 'initialize'
        ? { id, result: { protocolVersion: 1, agentCapabilities: {}, authMethods: [] } }
        : { id, error: { code: -32000, message: 'Authentication required. Sign in to CodeBuddy CLI in Cockpit Tools.' } }));
    });
    return;
  }
  if (cfg.source !== 'official-cli' || cfg.domestic !== true ||
      binding.platform !== 'workbuddy' || !binding.accountId || binding.accountId !== cfg.accountId ||
      ![cfg.node, cfg.entry, cfg.home].every(isAbsolute) || !cfg.subjectHash) throw Error();
  const manifest = json(join(dirname(dirname(cfg.entry)), 'package.json'));
  const store = join(cfg.home, '.codebuddy');
  if (manifest.name !== '@tencent-ai/codebuddy-code' || manifest.version !== cfg.version ||
      !statSync(store).isDirectory()) throw Error();

  const env = {};
  for (const key of ['PATH', 'SystemRoot', 'WINDIR', 'COMSPEC', 'PATHEXT', 'LANG', 'LC_ALL',
    'HTTP_PROXY', 'HTTPS_PROXY', 'ALL_PROXY', 'NO_PROXY', 'http_proxy', 'https_proxy', 'all_proxy', 'no_proxy']) {
    if (process.env[key]) env[key] = process.env[key];
  }
  Object.assign(env, {
    HOME: cfg.home, USERPROFILE: cfg.home, CODEBUDDY_CONFIG_DIR: store,
    APPDATA: join(cfg.home, 'AppData', 'Roaming'), LOCALAPPDATA: join(cfg.home, 'AppData', 'Local'),
    XDG_CONFIG_HOME: join(cfg.home, '.config'), XDG_DATA_HOME: join(cfg.home, '.local', 'share'),
    XDG_CACHE_HOME: join(cfg.home, '.cache'), CODEBUDDY_INTERNET_ENVIRONMENT: 'internal',
    CODEBUDDY_DISABLE_COMPILE_CACHE: '1', DISABLE_AUTOUPDATER: '1',
    CODEBUDDY_MODEL_401_MAX_RETRIES: '0', CODEBUDDY_DISABLE_FILE_LOGS: '1',
  });
  const child = spawn(cfg.node, [cfg.entry, '--acp', '--acp-transport', 'stdio'], {
    env, windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'],
  });

  const prefix = 'cockpit_identity_' + randomUUID() + '_';
  let sequence = 0;
  let pending;
  const fail = () => { child.kill(); process.exit(1); };
  child.on('error', fail);
  child.stdin.on('error', fail);
  process.stdout.on('error', fail);
  process.once('SIGTERM', fail);
  process.once('SIGINT', fail);
  child.on('close', code => process.exit(code ?? 1));

  function verify() {
    return new Promise(resolve => {
      const id = prefix + (++sequence);
      const timer = setTimeout(() => { pending = undefined; resolve(false); }, 10000);
      pending = { id, done: ok => { clearTimeout(timer); pending = undefined; resolve(ok); } };
      child.stdin.write(frame({ id, method: '_codebuddy.ai/getUserInfo', params: {} }));
    });
  }

  async function fromCli() {
    for await (const line of createInterface({ input: child.stdout, crlfDelay: Infinity })) {
      if (!line.trimStart().startsWith('{')) continue;
      const reply = JSON.parse(line);
      if (reply.jsonrpc !== '2.0') continue;
      if (typeof reply.id === 'string' && reply.id.startsWith(prefix)) {
        if (pending?.id === reply.id) {
          const user = reply.result?.userInfo;
          const uid = user?.userId;
          const personal = user && (user.enterpriseId == null ||
            (typeof user.enterpriseId === 'string' && !user.enterpriseId.trim()));
          const valid = typeof uid === 'string' || (Number.isSafeInteger(uid) && uid >= 0);
          const id = valid && String(uid).trim().toLowerCase();
          pending.done(!reply.error && personal && !!id &&
            createHash('sha256').update(id).digest('hex') === cfg.subjectHash);
        }
        continue;
      }
      if (!process.stdout.write(line + '\n')) await once(process.stdout, 'drain');
    }
  }

  async function fromT3() {
    for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
      if (!line.trim()) continue;
      const message = JSON.parse(line);
      if (guarded.has(message.method) && !(await verify())) {
        if (message.id != null) process.stdout.write(frame({ id: message.id,
          error: { code: -32000, message: 'Authentication required' } }));
        continue;
      }
      if (!child.stdin.write(line + '\n')) await once(child.stdin, 'drain');
    }
    child.stdin.end();
  }

  fromCli().catch(fail);
  fromT3().catch(fail);
}
try { start(); } catch { process.exit(1); }
