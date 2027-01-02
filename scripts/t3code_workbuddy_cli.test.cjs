const test = require('node:test');
const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const readline = require('node:readline');

const launcher = path.join(__dirname, '../src-tauri/src/modules/t3code_workbuddy_cli.cjs');

function setup(t) {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'wb-t3-')));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const home = path.join(root, 'isolated');
  const store = path.join(home, '.codebuddy');
  const entry = path.join(root, 'bin/codebuddy');
  fs.mkdirSync(store, { recursive: true });
  fs.mkdirSync(path.dirname(entry));
  const write = (name, data) => fs.writeFileSync(path.join(root, name), JSON.stringify(data));
  write('package.json', { name: '@tencent-ai/codebuddy-code', version: '2.192.0' });
  write('binding-meta.json', { platform: 'workbuddy', accountId: 'member' });
  write('auth-secret.json', {
    source: 'official-cli', domestic: true, accountId: 'member', node: process.execPath, entry, home,
    version: '2.192.0', subjectHash: createHash('sha256').update('alice').digest('hex'),
  });
  fs.copyFileSync(launcher, path.join(root, 'launch.cjs'));
  fs.writeFileSync(entry, [
    "const fs = require('node:fs'),path = require('node:path'),assert = require('node:assert/strict');",
    "assert.equal(process.env.CODEBUDDY_CONFIG_DIR, path.join(process.env.HOME,'.codebuddy'));",
    "assert.equal(process.env.HOME, path.join(process.cwd(),'isolated'));",
    "assert(process.argv.includes('--acp'));",
    "for (const key of ['CODEBUDDY_AUTH_TOKEN','CODEBUDDY_API_KEY','OPENAI_API_KEY','ELECTRON_RUN_AS_NODE','WORKBUDDY_CONFIG_DIR']) assert.equal(process.env[key],undefined);",
    "const send = f => console.log(JSON.stringify({jsonrpc:'2.0',...f}));",
    "require('node:readline').createInterface({input:process.stdin}).on('line', l => {",
    " const {method,id} = JSON.parse(l);",
    " if (method === '_codebuddy.ai/getUserInfo') return send({id,result:{userInfo:JSON.parse(fs.readFileSync('user','utf8')),accessToken:'must-not-leak'}});",
    " if (method === 'session/prompt') { fs.appendFileSync('prompts','1'); send({method:'session/update',params:{text:'42'}}); }",
    " send({id,result:{ok:true}});",
    "});",
  ].join('\n'));
  const run = () => {
    const child = spawn(process.execPath, [path.join(root, 'launch.cjs')], {
      cwd: root, windowsHide: true, env: { ...process.env, CODEBUDDY_AUTH_TOKEN: 'old',
        CODEBUDDY_API_KEY: 'api', OPENAI_API_KEY: 'api', WORKBUDDY_CONFIG_DIR: 'other' },
    });
    t.after(() => { if (child.exitCode === null) child.kill(); });
    const lines = readline.createInterface({ input: child.stdout })[Symbol.asyncIterator]();
    const read = async () => {
      const line = await lines.next();
      assert(!line.done);
      assert(!line.value.includes('must-not-leak'));
      return JSON.parse(line.value);
    };
    const request = async (id, method) => {
      child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params: {} }) + '\n');
      return read();
    };
    const finish = async () => {
      const done = once(child, 'exit');
      child.stdin.end();
      await done;
    };
    return { child, request, read, finish };
  };
  return { run, write, home, root };
}

test('T3 checks the selected personal identity before sending and after a login change', { timeout: 10000 }, async t => {
  const { run, write, root } = setup(t);
  write('user', { userId: 'ALICE' });
  const { request, read, finish } = run();
  assert((await request('init', 'initialize')).result.ok);
  assert((await request(2, 'session/new')).result.ok);
  assert.equal((await request(3, 'session/prompt')).method, 'session/update');
  assert.equal((await read()).id, 3);
  for (const user of [{ userId: 'bob' }, { userId: 'alice', enterpriseId: 'org' }, null]) {
    write('user', user);
    const rejected = await request(4, 'session/prompt');
    assert.equal(rejected.id, 4);
    assert.equal(rejected.error.code, -32000);
  }
  assert.equal(fs.readFileSync(path.join(root, 'prompts'), 'utf8'), '1');
  await finish();
});

test('T3 never starts the CLI for another binding, missing profile or wrong CLI build', { timeout: 10000 }, async t => {
  const { run, write, home } = setup(t);
  write('binding-meta.json', { platform: 'workbuddy', accountId: 'other' });
  assert.notEqual((await once(run().child, 'exit'))[0], 0);
  write('binding-meta.json', { platform: 'workbuddy', accountId: 'member' });
  write('package.json', { name: '@tencent-ai/codebuddy-code', version: '0.0.1' });
  assert.notEqual((await once(run().child, 'exit'))[0], 0);
  write('package.json', { name: '@tencent-ai/codebuddy-code', version: '2.192.0' });
  fs.rmSync(path.join(home, '.codebuddy'), { recursive: true });
  assert.notEqual((await once(run().child, 'exit'))[0], 0);
});

test('migrated T3 bindings request sign-in without starting a CLI or using a desktop login', { timeout: 8000 }, async t => {
  const { run, write, root } = setup(t);
  write('auth-secret.json', { source: 'login-required', domestic: true, accountId: 'member' });
  const { request, finish } = run();
  const init = await request(1, 'initialize');
  assert.equal(init.result.protocolVersion, 1);
  for (const method of ['session/new','session/load','session/prompt']) {
    const reply = await request(2, method);
    assert.equal(reply.error.code, -32000);
    assert.match(reply.error.message, /CodeBuddy CLI/);
  }
  assert(!fs.existsSync(path.join(root, 'prompts')));
  await finish();
});

test('the retired desktop secret format cannot launch the managed T3 provider', { timeout: 8000 }, async t => {
  const { run, write } = setup(t);
  write('auth-secret.json', { domestic: true, cliPath: process.execPath, accessToken: 'legacy' });
  assert.notEqual((await once(run().child, 'exit'))[0], 0);
});
