import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';
import ts from 'typescript';

function install() {
  const events = new Map<string, (event: object) => void>();
  const frames: (() => void)[] = [];
  let reads = 0, checks = 0;
  let mutate: (records: object[]) => void;
  class Element {
    isConnected = true;
    tagName = 'DIV';
    children: Element[] = [];
    parentElement: Element | null = null;
    contains(child: Element) {
      checks++;
      for (let el: Element | null = child; el; el = el.parentElement) if (el === this) return true;
      return false;
    }
    append(el: Element) { this.children.push(el); el.parentElement = this; }
    querySelectorAll(): Element[] { return this.children.flatMap(child => [child, ...child.querySelectorAll()]); }
    setAttribute() {}
    remove() {}
  }
  const root = new Element();
  for (let n = 0; n < 1000; n++) root.append(new Element());
  const doc = {
    documentElement: root, scrollingElement: root, body: new Element(), createElement: () => new Element(),
    addEventListener: (name: string, fn: (e: object) => void) => events.set(name, fn),
    removeEventListener: (name: string) => events.delete(name),
    defaultView: {
      HTMLElement: Element, addEventListener() {}, removeEventListener() {}, cancelAnimationFrame() {},
      requestAnimationFrame: (fn: () => void) => frames.push(fn),
      getComputedStyle() { reads++; return { overflowX: 'visible', overflowY: 'visible' }; },
    },
  };
  const source = readFileSync(new URL('../src/utils/appScrollbars.ts', import.meta.url), 'utf8');
  const code = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS },
  }).outputText;
  const api: { installAppScrollbars?: (doc: object) => () => void } = {};
  runInNewContext(code, {
    exports: api, require: () => ({}), HTMLElement: Element,
    ResizeObserver: class { observe() {} disconnect() {} },
    MutationObserver: class {
      constructor(cb: typeof mutate) { mutate = cb; }
      observe() {} disconnect() {}
    },
  });
  const dispose = api.installAppScrollbars!(doc);
  function flush() {
    while (frames.length) frames.shift()!();
    const stats = { reads, checks };
    reads = checks = 0;
    return stats;
  }
  assert.equal(flush().reads, 1001);
  return { root, events, flush, dispose, mutate: mutate!, Element };
}

test('hover, animation and image loads stay local, a new stylesheet refreshes the document', () => {
  const { root, events, flush, dispose } = install();
  const target = root.children[0];
  for (const propertyName of ['opacity', 'border-top-color', 'transform', 'width']) {
    events.get('transitionend')!({ target, propertyName });
    assert.ok(flush().reads <= 1, propertyName);
  }
  for (const name of ['animationend', 'animationcancel', 'load']) {
    events.get(name)!({ target });
    assert.ok(flush().reads <= 1, name);
  }
  events.get('load')!({ target: { tagName: 'LINK', rel: 'stylesheet' } });
  assert.equal(flush().reads, 1001);
  dispose();
  assert.equal(events.size, 0);
});

test('sibling changes scale linearly and overlapping subtrees are enhanced once', () => {
  const { root, mutate, flush, dispose, Element } = install();
  root.children[0].append(new Element());
  const changed = (target: object) => ({ type: 'attributes', attributeName: 'class', target });
  mutate([...root.children.map(changed), changed(root.children[0].children[0])]);
  const stats = flush();
  assert.equal(stats.reads, 1001);
  assert.ok(stats.checks < 5000);
  const added = new Element();
  root.append(added);
  mutate([{ type: 'childList', target: root, addedNodes: [added] }]);
  assert.ok(flush().reads <= 2);
  dispose();
});
