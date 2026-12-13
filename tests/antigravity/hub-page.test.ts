import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const modules = new URL('../../src-tauri/src/modules/', import.meta.url);
const read = (name: string) => readFileSync(new URL(`antigravity_${name}.js`, modules), 'utf8');
const isHub = read('hub_page');
const bridges = { electronNative: {}, nativeStorage: {} };

function page(url: string, preload: object = {}, frame = false) {
  const window = {
    ...preload,
    __APP_CONFIG__: {},
    __cockpitAntigravityComposer: { refresh: () => true },
    __cockpitAntigravityLocalization: { setEnabled: () => true },
    __cockpitAntigravityLaunchPreferences: 'applied',
  };
  return {
    window: Object.assign(window, { top: frame ? {} : window }),
    document: { body: {} },
    location: new URL(url),
  };
}

test('both desktop Hub generations reach all three UI scripts', () => {
  for (const context of [
    page('https://127.0.0.1:43210/'),
    page('http://127.0.0.1:54321/c/example?tab=chat', bridges),
  ]) {
    for (const [name, expected] of [
      ['composer_status', true],
      ['desktop_localization', true],
      ['launch_preferences', 'applied'],
    ] as const) {
      const script = `if ((${isHub})()) { (${read(name)})() }`;
      assert.equal(runInNewContext(script, context), expected, name);
    }
  }
});

test('skip HTTP previews, subframes and non-Hub origins', () => {
  const local = 'http://127.0.0.1:54321/';
  for (const context of [
    page(local),
    page(local, { electronNative: {} }),
    page(local, { nativeStorage: {} }),
    page(local, bridges, true),
    page('https://127.0.0.1:43210/', {}, true),
    page('http://127.0.0.1/', bridges),
    page('http://127.0.0.1:0/', bridges),
    page('http://127.0.0.1.example.org:54321/', bridges),
    page('ws://127.0.0.1:54321/', bridges),
  ]) {
    assert.equal(runInNewContext(`(${isHub})()`, context), false, context.location.href);
  }
});
