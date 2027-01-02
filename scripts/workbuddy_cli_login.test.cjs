const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { prepare } = require('./workbuddy_cli_login.cjs');

test('standalone CLI login gives each member a private environment and does not launch anything', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wb-login-test-'));
  try {
    fs.mkdirSync(path.join(tmp, 'bin'));
    fs.writeFileSync(path.join(tmp, 'bin', 'codebuddy'), 'fixture');
    fs.writeFileSync(path.join(tmp, 'package.json'),
      JSON.stringify({ name: '@tencent-ai/codebuddy-code', version: '2.192.0' }));
    const profiles = ['first', 'second', 'third'].map(name => {
      const profileHome = path.join(tmp, 'private ' + name);
      fs.mkdirSync(profileHome);
      return { memberId: 'workbuddy-oauth:' + name, profileHome };
    });
    const config = { nodePath: process.execPath, packageDir: tmp, profiles };
    const second = prepare(config, 2);
    assert.equal(second.env.HOME, profiles[1].profileHome);
    assert.equal(second.env.CODEBUDDY_CONFIG_DIR, path.join(profiles[1].profileHome, '.codebuddy'));
    assert.equal(second.env.CODEBUDDY_AUTH_TOKEN, undefined);
    assert.equal(second.env.NODE_OPTIONS, undefined);
    assert.equal(second.env.CODEBUDDY_DISABLE_COMPILE_CACHE, '1');
    if (process.platform === 'darwin') {
      assert.ok(second.env.PATH.split(path.delimiter).includes('/usr/bin'));
    }
    assert.ok(!second.args.includes('--acp'));
    assert.deepEqual(fs.readdirSync(profiles[0].profileHome), []);
    assert.deepEqual(fs.readdirSync(profiles[2].profileHome), []);
    assert.notEqual(second.cwd, prepare(config, 3).cwd);
    assert.throws(() => prepare(config, 0));
    assert.throws(() => prepare(config, 4));
    assert.throws(() => prepare({ ...config, ...profiles[0] }, 1));
    const firstStore = path.join(profiles[0].profileHome, '.codebuddy');
    fs.mkdirSync(firstStore);
    const changed = row => ({ ...config, profiles: [profiles[0], { ...profiles[1], ...row }] });
    // The host uses one namespace for homes and login stores, including aliases.
    assert.throws(() => prepare(changed({ profileHome: firstStore }), 2), /Overlapping/);
    assert.throws(() => prepare(changed({ memberId: 'workbuddy-oauth:FIRST' }), 2), /Overlapping/);
    assert.throws(() => prepare(changed({ memberId: 'workbuddy-oauth:' + 'x'.repeat(181) }), 2));
    assert.throws(() => prepare(changed({ profileHome: profiles[1].profileHome + path.sep + '..' + path.sep + 'private second' }), 2));
    profiles[2].profileHome = path.join(profiles[1].profileHome, '.');
    assert.throws(() => prepare(config, 1), /Overlapping/);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
