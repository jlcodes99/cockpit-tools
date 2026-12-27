import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

test('confirming a Chinese candidate or inserting a newline does not send an API test request', t => {
  const h = loadHookModule(new URL('./CodexApiServiceTestDialog.tsx', import.meta.url), {
    '../../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
  });
  t.after(h.unmount);
  let sends = 0;
  const view = h.render(() => h.exports.CodexApiServiceTestDialog({
    open: true, messages: [], chatInput: '测试', testCatalog: { ids: ['test'], modelId: 'test' },
    t: (key: string) => key, onSend: () => sends++,
  }));
  const key = view.props.children.props.children.at(-1).props.children[0].props.onKeyDown;
  const press = (isComposing: boolean, keyCode = 13, shiftKey = false) => {
    let prevented = false;
    key({ nativeEvent: { isComposing }, key: 'Enter', shiftKey, keyCode, preventDefault: () => { prevented = true; } });
    return prevented;
  };
  assert.equal(press(true), false);
  assert.equal(press(false, 229), false);
  assert.equal(press(false, 13, true), false);
  assert.equal(sends, 0);
  assert.equal(press(false), true);
  assert.equal(sends, 1);
});
