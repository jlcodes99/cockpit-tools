import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('Escape leaves IME composition to the input in both dialog modes', () => {
  for (const hook of ['useEscClose', 'useEscCloseTopmost']) {
    const window = new EventTarget();
    const h = loadHookModule(new URL('./useEscClose.ts', import.meta.url), {}, { window });
    let closed = 0;
    h.render(() => h.exports[hook](true, () => { closed += 1; }));

    const sendEscape = (isComposing: boolean, keyCode: number) => {
      const event = Object.assign(new Event('keydown', { cancelable: true }), {
        key: 'Escape', isComposing, keyCode,
      });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    };
    assert.equal(sendEscape(true, 27), false, hook);
    assert.equal(sendEscape(false, 229), false, hook);
    assert.equal(closed, 0, hook);
    assert.equal(sendEscape(false, 27), true, hook);
    assert.equal(closed, 1, hook);
    h.unmount();
  }
});
