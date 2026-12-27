import test from 'node:test';
import assert from 'node:assert/strict';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('the latest invalid field gets focus and an accessible message, cleared on edit or close', t => {
  const calls: string[] = [];
  const frames = new Map<number, () => void>();
  let serial = 0;
  const view = loadHookModule(new URL('./useDialogFieldValidation.tsx', import.meta.url), {
    '../utils/reducedMotion': { scrollElementIntoView: () => calls.push('scroll') },
  }, {
    window: {
      requestAnimationFrame: (fn: () => void) => { frames.set(++serial, fn); return serial; },
      cancelAnimationFrame: (id: number) => frames.delete(id),
    },
  });
  t.after(view.unmount);
  const render = (draft: string, open = true) => view.render(() => view.exports.useDialogFieldValidation(draft, open));
  const initial = render('draft');
  initial.dialog.current = { querySelector: (selector: string) => ({
    querySelector: () => ({ focus: () => calls.push(selector) }),
  }) };
  initial.report('name', 'Enter a name');
  initial.report('path', 'Choose a path');
  const changed = view.flush();
  assert.equal(frames.size, 1);
  for (const fn of frames.values()) fn();
  assert.deepEqual(calls, ['scroll', '[data-dialog-field="path"]']);
  assert.equal(changed.message('name'), null);
  assert.equal(changed.message('path').props.role, 'alert');
  assert.equal(changed.description('path'), changed.message('path').props.id);
  assert.equal(render('changed').invalid('path'), false);
  changed.report('path', 'Choose a path');
  assert.equal(render('changed', false).invalid('path'), false);
  assert.equal(frames.size, 0);
});
