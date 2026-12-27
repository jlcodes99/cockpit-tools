import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('Tab cycles over reachable controls, skipping hidden files, disabled fields, inert and arrow-only options', () => {
  class Element extends EventTarget {
    isConnected = true;
    parentElement = null;
    children: Element[] = [];
    tabIndex = 0;
    visible = true;
    disabled = false;
    inert = false;
    focus() { doc.activeElement = this; }
    querySelectorAll() { return this.children; }
    contains(element: Element) { return this === element || this.children.includes(element); }
    getClientRects() { return this.visible ? [{}] : []; }
    matches() { return this.disabled; }
    closest() { return this.inert ? this : null; }
  }
  const trigger = new Element(), root = new Element(), first = new Element(), last = new Element();
  const doc = Object.assign(new EventTarget(), { activeElement: trigger, body: new Element() });
  const getComputedStyle = () => ({ visibility: 'visible', zIndex: '100' });
  root.children = [
    Object.assign(new Element(), { visible: false }), first, last,
    Object.assign(new Element(), { tabIndex: -1 }), Object.assign(new Element(), { inert: true }),
    Object.assign(new Element(), { disabled: true }),
  ];
  const h = loadHookModule(new URL('./useModalFocusTrap.ts', import.meta.url), {}, {
    window: { getComputedStyle }, document: doc, HTMLElement: Element, getComputedStyle,
  });
  const ref = { current: root };
  h.render(() => h.exports.useModalFocusTrap(ref, true));
  const tab = (shiftKey = false, target: EventTarget = root) => {
    const event = Object.assign(new Event('keydown', { cancelable: true }), { key: 'Tab', shiftKey });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  assert.equal(doc.activeElement, root);
  assert.equal(tab(true), true);
  assert.equal(doc.activeElement, last);
  assert.equal(tab(), true);
  assert.equal(doc.activeElement, first);
  assert.equal(tab(), false);
  doc.body.focus();
  assert.equal(tab(true, doc), true);
  assert.equal(doc.activeElement, last);
  root.children = [];
  assert.equal(tab(), true);
  assert.equal(doc.activeElement, root);
  h.unmount();
  assert.equal(doc.activeElement, trigger);
  assert.equal(tab(), false);
});
