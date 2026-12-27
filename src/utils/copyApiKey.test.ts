import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

function clipboard(outcome: 'copy' | 'deny' | 'throw', native = false) {
  const field = { readOnly: false, value: '', className: '', select() {}, remove() { attached = false; } };
  let attached = false;
  let restored = false;
  let copies = 0;
  class HTMLElement {
    isConnected = true;
    focus() { restored = true; }
  }
  const { exports } = loadHookModule(new URL('./copyApiKey.ts', import.meta.url), {}, {
    HTMLElement,
    navigator: { clipboard: { writeText: async () => { if (!native) throw Error('denied'); } } },
    document: {
      activeElement: new HTMLElement(),
      createElement: () => field,
      body: { appendChild: () => { attached = true; } },
      execCommand: () => {
        copies++;
        assert.ok(attached && field.readOnly);
        if (outcome === 'throw') throw Error('copy unavailable');
        return outcome === 'copy';
      },
    },
  });
  return {
    copy: () => exports.copyApiKey('clipboard-test-value'),
    result: () => ({ copies, attached, restored, text: field.value }),
  };
}

test('native clipboard success needs no compatibility input or focus change', async () => {
  const c = clipboard('deny', true);
  assert.ok(await c.copy());
  assert.deepEqual(c.result(), { copies: 0, attached: false, restored: false, text: '' });
});

test('copying a key checks the legacy result and erases temporary text on all exit paths', async () => {
  for (const outcome of ['copy', 'deny', 'throw'] as const) {
    const c = clipboard(outcome);
    assert.equal(await c.copy(), outcome === 'copy');
    assert.deepEqual(c.result(), { copies: 1, attached: false, restored: true, text: '' });
  }
});
