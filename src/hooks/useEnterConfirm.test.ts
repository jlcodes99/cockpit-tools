import assert from 'node:assert/strict';
import test from 'node:test';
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
