import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { shouldIgnoreEnterTarget } from './useEnterConfirm';

// The test runner has no DOM. Model the relationships used by the keyboard hook.
class TestElement extends EventTarget {
  constructor(
    readonly tagName: string,
    readonly parent?: TestElement,
  ) {
    super();
  }

  getAttribute() {
    return null;
  }

  closest(selector: string): TestElement | null {
    return selector.split(', ').includes(this.tagName.toLowerCase())
      ? this
      : this.parent?.closest(selector) ?? null;
  }

  contains(element: TestElement): boolean {
    return element === this || (element.parent ? this.contains(element.parent) : false);
  }

  get dom(): HTMLElement {
    return this as unknown as HTMLElement;
  }
}

test('only controls in the active confirmation take precedence over the Enter shortcut', (t) => {
  const domGlobals = ['Element', 'HTMLElement'] as const;
  for (const name of domGlobals) {
    const previous = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { configurable: true, value: TestElement });
    t.after(() => {
      if (previous) Object.defineProperty(globalThis, name, previous);
      else Reflect.deleteProperty(globalThis, name);
    });
  }

  const outerDialog = new TestElement('DIV');
  const innerDialog = new TestElement('DIV', outerDialog);
  const outerCancel = new TestElement('BUTTON', outerDialog);
  const innerCancel = new TestElement('BUTTON', innerDialog);
  const innerCancelLabel = new TestElement('SPAN', innerCancel);
  const launcher = new TestElement('BUTTON');
  const textInput = new TestElement('INPUT', innerDialog);
  const textArea = new TestElement('TEXTAREA', innerDialog);

  assert.equal(shouldIgnoreEnterTarget(innerCancelLabel, innerDialog.dom), true);
  assert.equal(shouldIgnoreEnterTarget(outerCancel, innerDialog.dom), false);
  assert.equal(shouldIgnoreEnterTarget(launcher, innerDialog.dom), false);
  assert.equal(shouldIgnoreEnterTarget(innerDialog, innerDialog.dom), false);
  assert.equal(shouldIgnoreEnterTarget(textInput, innerDialog.dom), false);
  assert.equal(shouldIgnoreEnterTarget(textArea, innerDialog.dom), true);
  assert.equal(shouldIgnoreEnterTarget(outerCancel, outerDialog.dom), true);
  assert.equal(shouldIgnoreEnterTarget(outerCancel), false);
});

test('account confirmations without a ref cannot turn Enter on Cancel or Close into a deletion', t => {
  const window = new EventTarget();
  const h = loadHookModule(new URL('./useEnterConfirm.ts', import.meta.url), {}, {
    window, Element: TestElement, HTMLElement: TestElement,
  });
  t.after(h.unmount);
  let deletions = 0;
  h.render(() => h.exports.useEnterConfirm(true, () => { deletions++; }));
  const dialog = new class extends TestElement {
    override closest(selector: string): TestElement | null {
      return selector.includes('.modal-content') ? this : super.closest(selector);
    }
  }('DIV');
  const press = (target: TestElement) => {
    const event = new Event('keydown', { cancelable: true });
    Object.defineProperties(event, { key: { value: 'Enter' }, target: { value: target } });
    window.dispatchEvent(event);
    return event.defaultPrevented;
  };
  assert.equal(press(new TestElement('BUTTON', dialog)), false);
  assert.equal(press(new TestElement('SVG', new TestElement('BUTTON', dialog))), false);
  assert.equal(deletions, 0);
  assert.equal(press(dialog), true);
  assert.equal(deletions, 1);
});

test('a focus-scoped confirmation leaves Enter to controls in another dialog', (t) => {
  const window = new EventTarget();
  const h = loadHookModule(new URL('./useEnterConfirm.ts', import.meta.url), {}, {
    window,
    Element: TestElement,
    HTMLElement: TestElement,
  });
  t.after(() => h.unmount());

  const dialog = new TestElement('DIV');
  const cancelButton = new TestElement('BUTTON', dialog);
  const upperDialog = new TestElement('DIV');
  const upperButton = new TestElement('BUTTON', upperDialog);
  let confirmed = 0;
  h.render(() => h.exports.useEnterConfirm(true, () => { confirmed += 1; }, {
    dialog: { current: dialog.dom },
    requireFocusWithinDialog: true,
  }));

  function pressEnter(target: TestElement): boolean {
    const event = new Event('keydown', { cancelable: true });
    Object.defineProperties(event, { key: { value: 'Enter' }, target: { value: target } });
    window.dispatchEvent(event);
    return event.defaultPrevented;
  }

  assert.equal(pressEnter(upperDialog), false);
  assert.equal(pressEnter(upperButton), false);
  assert.equal(pressEnter(cancelButton), false);
  assert.equal(confirmed, 0);
  assert.equal(pressEnter(dialog), true);
  assert.equal(confirmed, 1);
});
