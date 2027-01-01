import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const source = readFileSync(new URL('../src-tauri/src/frontend_smoke.rs', import.meta.url), 'utf8');
const script = source.split('const SCRIPT: &str = r#"')[1].split('"#;')[0];

function webview(entry: string) {
  class Script { constructor(public src: string) {} }
  const documentEvents = new Map<string, (evt: object) => void>();
  const resources: {name: string; responseEnd: number}[] = [];
  const root = { childElementCount: 1, innerText: 'private-test-content', getBoundingClientRect: () => ({ width: 640, height: 480 }) };
  let snapshot: Record<string, unknown> = {};
  let tick: () => void;
  runInNewContext(script, {
    window: {
      addEventListener: () => {},
      fetch: async () => {},
      __TAURI_INTERNALS__: { invoke: async (_name: string, body: {snapshot: Record<string, unknown>}) => { snapshot = body.snapshot; } },
    },
    HTMLScriptElement: Script,
    localStorage: { length: 0 },
    document: {
      addEventListener: (key: string, handler: (evt: object) => void, capture: boolean) => {
        if (capture) documentEvents.set(key, handler);
      },
      getElementById: () => root, querySelector: () => root, readyState: 'complete',
      scripts: [new Script(entry)], styleSheets: [{}],
    },
    getComputedStyle: () => ({ display: 'block', visibility: 'visible' }),
    performance: { getEntriesByType: () => resources },
    location: {href: new URL(entry).origin}, innerHeight: 480, innerWidth: 640,
    setInterval: (handler: () => void) => { tick = handler; },
  });
  return {
    load: (src: string, isTrusted: boolean) => documentEvents.get('load')!({ target: new Script(src), isTrusted }),
    timing: (name: string, responseEnd: number) => resources.push({ name, responseEnd }),
    snapshot: () => { tick(); return snapshot; },
  };
}

test('WebKit needs the actual entry script load event when custom schemes have no resource timing', () => {
  const entry = 'tauri://localhost/assets/index-test.js';
  const page = webview(entry);
  assert.equal(page.snapshot().indexScriptLoaded, false);
  page.load(entry, false);
  page.load(entry + '-other', true);
  assert.equal(page.snapshot().indexScriptLoaded, false);
  page.load(entry, true);
  const snapshot = page.snapshot();
  assert.equal(snapshot.indexScriptLoaded, true);
  assert.equal(snapshot.indexResourceTiming, false);
  assert.equal(snapshot.initialStorageEntries, 0);
  assert.doesNotMatch(JSON.stringify(snapshot), /private-test-content/);
});

test('resource timing must match the document entry and have a completed response', () => {
  const entry = 'http://tauri.localhost/assets/index-test.js';
  const page = webview(entry);
  page.timing('http://tauri.localhost/assets/index-other.js', 42);
  page.timing(entry, 0);
  assert.equal(page.snapshot().indexScriptLoaded, false);
  page.timing(entry, 2);
  assert.equal(page.snapshot().indexScriptLoaded, true);
});
