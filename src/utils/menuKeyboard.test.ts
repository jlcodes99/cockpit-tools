import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

function menu() {
  const document = { activeElement: null as unknown };
  const { exports } = loadHookModule(new URL('./menuKeyboard.ts', import.meta.url), {}, { document });
  const buttons = [0, 1, 2].map(index => ({ focus: () => { document.activeElement = buttons[index]; } }));
  const currentTarget = { querySelectorAll: () => buttons };
  return {
    index: () => buttons.indexOf(document.activeElement as typeof buttons[number]),
    key(key: string, axis?: 'vertical' | 'horizontal', extra: object = {}) {
      let prevented = false;
      exports.moveMenuFocus({
        key, currentTarget, nativeEvent: {}, preventDefault: () => { prevented = true; }, ...extra,
      }, 'button', axis);
      return prevented;
    },
  };
}

test('a menu moves focus, wraps at both ends and leaves native activation and shortcuts alone', () => {
  const m = menu();
  assert.ok(m.key('ArrowDown'));
  assert.equal(m.index(), 0);
  m.key('ArrowUp');
  assert.equal(m.index(), 2);
  m.key('ArrowDown');
  assert.equal(m.index(), 0);
  for (const key of ['Enter', ' ', 'Tab', 'ArrowLeft']) assert.equal(m.key(key), false);
  assert.equal(m.key('End', 'vertical', { ctrlKey: true }), false);
  assert.equal(m.key('ArrowDown', 'vertical', { nativeEvent: { isComposing: true } }), false);
  assert.equal(m.index(), 0);
});

test('a horizontal palette supports arrows, Home and End without intercepting vertical keys', () => {
  const m = menu();
  m.key('End', 'horizontal');
  assert.equal(m.index(), 2);
  m.key('ArrowRight', 'horizontal');
  assert.equal(m.index(), 0);
  m.key('ArrowLeft', 'horizontal');
  assert.equal(m.index(), 2);
  assert.equal(m.key('ArrowDown', 'horizontal'), false);
  m.key('Home', 'horizontal');
  assert.equal(m.index(), 0);
});
