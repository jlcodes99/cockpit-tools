import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import postcss from 'postcss';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import {
  dragLogWindow, logWindowRect, RESIZE_EDGES, type LogViewerMode, type LogWindowRect,
} from './logViewerGeometry';

test('even extreme resizes leave the title and opposite edges in reach', () => {
  const space = { width: 884, height: 552 };
  const original = { left: 160, top: 90, width: 560, height: 340 };
  for (const mode of ['expanded', 'minimized'] as const) {
    for (const edge of RESIZE_EDGES) {
      for (const delta of [-5000, 5000]) {
        const rect = dragLogWindow(mode, space, original, edge, delta, -delta);
        assert.ok(rect.left >= 0 && rect.top >= 0);
        assert.ok(rect.width >= (mode === 'expanded' ? 360 : 280));
        assert.ok(rect.height >= (mode === 'expanded' ? 248 : 120));
        assert.ok(rect.left + rect.width <= space.width && rect.top + rect.height <= space.height);
        if (!edge.includes('w')) assert.equal(rect.left, original.left);
        if (!edge.includes('n')) assert.equal(rect.top, original.top);
        if (!edge.includes('e')) assert.equal(rect.left + rect.width, original.left + original.width);
        if (!edge.includes('s')) assert.equal(rect.top + rect.height, original.top + original.height);
      }
    }
  }
});

test('the initial window leaves room to work, and the available area wins at high zoom', () => {
  for (const space of [{ width: 1264, height: 754 }, { width: 884, height: 548 }, { width: 584, height: 350 }]) {
    const normal = logWindowRect('expanded', space);
    const compact = logWindowRect('minimized', space);
    assert.ok(normal.left > 0 && normal.top > 0);
    assert.ok(compact.left > normal.left && compact.top > normal.top);
    assert.ok(compact.height >= 150);
    assert.deepEqual(logWindowRect('maximized', space), { left: 0, top: 0, ...space });
  }
  const tiny = { width: 255, height: 115 };
  for (const mode of ['expanded', 'minimized'] as const) {
    const full = { left: 0, top: 0, ...tiny };
    assert.deepEqual(logWindowRect(mode, tiny), full);
    for (const handle of ['move', ...RESIZE_EDGES] as const) {
      assert.deepEqual(dragLogWindow(mode, tiny, full, handle, 300, 200), full);
    }
  }
});

type WindowNode = {
  props: {
    children?: unknown;
    className?: string;
    role?: string;
    style: LogWindowRect;
    'data-edge'?: string;
    'aria-label'?: string;
    'aria-modal'?: boolean;
    onClick(): void;
    onDoubleClick(): void;
    onKeyDown(event: unknown): void;
    onPointerDown(event: unknown): void;
    onPointerMove(event: unknown): void;
    onPointerCancel(event: unknown): void;
    onLostPointerCapture(event: unknown): void;
    onPointerUp(event: unknown): void;
  };
};

function nodes(tree: unknown): WindowNode[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  if (!tree || typeof tree !== 'object') return [];
  const node = tree as WindowNode;
  return [node, ...nodes(node.props.children)];
}

function openWindow() {
  class Element {
    isConnected = true;
    focused = 0;
    focus() { this.focused++; }
    contains(other: Element) { return other === this; }
  }
  const trigger = new Element();
  const panel = new Element();
  const area = { clientWidth: 1264, clientHeight: 754 };
  let resize: (() => void) | undefined;
  let mode: LogViewerMode = 'expanded';
  let searches = 0;
  const harness = loadHookModule(new URL('./LogViewerWindow.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  }, {
    HTMLElement: Element,
    document: { activeElement: trigger },
    ResizeObserver: class {
      constructor(private handler: () => void) {}
      observe() { resize = this.handler; }
      disconnect() { resize = undefined; }
    },
  });
  harness.render(() => {
    const tree = harness.exports.LogViewerWindow({
      mode,
      onModeChange: (next: LogViewerMode) => { mode = next; },
      onFind: () => { searches++; },
    });
    tree.props.ref.current = area;
    tree.props.children.props.ref.current = panel;
    return tree;
  });
  const all = () => nodes(harness.flush()).map(node => node.props);
  return {
    area, trigger, panel, harness,
    get resize() { return resize; },
    get searches() { return searches; },
    get mode() { return mode; },
    controls: () => all().filter(node => node['aria-label'] === 'common.close'),
    click: (name: string) => all().find(node => node['aria-label'] === name)!.onClick(),
    frame: () => all().find(node => node.role === 'dialog')!,
    grip: () => all().find(node => node.className === 'log-viewer-handle')!,
    edge: (edge: string) => all().find(node => node['data-edge'] === edge),
  };
}

test('drag and resize use captured pointers, preserve each view and adapt to host changes', () => {
  const view = openWindow();
  const captured: number[] = [];
  const pointer = {
    button: 0, isPrimary: true, pointerId: 4, clientX: 600, clientY: 380,
    currentTarget: { setPointerCapture: (id: number) => captured.push(id) },
  };
  const initial = view.frame().style;
  view.grip().onPointerDown({ ...pointer, button: 2 });
  view.grip().onPointerDown({ ...pointer, isPrimary: false });
  view.grip().onPointerDown(pointer);
  assert.deepEqual(captured, [4]);
  view.frame().onPointerMove({ ...pointer, pointerId: 5, clientX: 500 });
  assert.deepEqual(view.frame().style, initial);
  view.frame().onPointerMove({ ...pointer, clientX: -50, clientY: -20 });
  view.frame().onPointerUp(pointer);
  view.frame().onPointerMove(pointer);
  assert.equal(view.frame().style.left, 0);
  assert.equal(view.frame().style.top, 0);

  view.edge('se')!.onPointerDown(pointer);
  view.frame().onPointerMove({ ...pointer, clientX: 680, clientY: 420 });
  view.frame().onLostPointerCapture(pointer);
  view.frame().onPointerMove(pointer);
  const custom = view.frame().style;
  assert.equal(custom.width, initial.width + 80);
  assert.equal(custom.height, initial.height + 40);
  view.click('logViewer.compact');
  view.grip().onPointerDown(pointer);
  view.frame().onPointerMove({ ...pointer, clientX: 460, clientY: 350 });
  view.frame().onPointerCancel(pointer);
  const compact = view.frame().style;
  view.click('common.windowRestore');
  assert.deepEqual(view.frame().style, custom);
  view.grip().onDoubleClick();
  assert.equal(view.edge('se'), undefined);
  assert.equal(view.frame().style.width, view.area.clientWidth);
  view.click('common.windowRestore');
  assert.deepEqual(view.frame().style, custom);

  view.area.clientWidth = 440;
  view.area.clientHeight = 245;
  view.resize!();
  assert.deepEqual({ ...view.frame().style }, { left: 0, top: 0, width: 440, height: 245 });
  view.area.clientWidth = 1264;
  view.area.clientHeight = 754;
  view.resize!();
  assert.deepEqual(view.frame().style, custom);
  view.click('logViewer.compact');
  assert.deepEqual(view.frame().style, compact);
  view.harness.unmount();
  assert.equal(view.resize, undefined);
});

test('move, resize, find and Escape are local to the nonmodal window', () => {
  const view = openWindow();
  assert.equal(view.panel.focused, 1);
  assert.equal(view.frame()['aria-modal'], undefined);
  assert.equal(view.controls().length, 1);
  const initial = view.frame().style;
  let prevented = 0;
  const event = {
    preventDefault() { prevented++; },
    stopPropagation() {},
    nativeEvent: { isComposing: false },
  };
  view.grip().onKeyDown({ ...event, key: 'ArrowLeft' });
  assert.equal(view.frame().style.left, initial.left - 16);
  view.grip().onKeyDown({ ...event, key: 'ArrowUp', shiftKey: true });
  assert.equal(view.frame().style.height, initial.height - 16);
  view.frame().onKeyDown({ ...event, key: 'f', ctrlKey: true });
  view.frame().onKeyDown({ ...event, key: 'F', metaKey: true });
  assert.equal(view.searches, 2);
  view.frame().onKeyDown({ ...event, key: 'Escape', nativeEvent: { isComposing: true } });
  view.frame().onKeyDown({ ...event, key: 'Escape', defaultPrevented: true });
  view.frame().onKeyDown({ ...event, key: 'Tab' });
  assert.equal(prevented, 4);
  assert.equal(view.mode, 'expanded');
  view.frame().onKeyDown({ ...event, key: 'Escape' });
  assert.equal(view.mode, 'closed');
  assert.equal(view.trigger.focused, 1);
});

test('workspace clicks pass through outside the log window, and the reader scrolls independently', () => {
  const css = postcss.parse(readFileSync(new URL('./LogViewerModal.css', import.meta.url), 'utf8'));
  const styles = new Map<string, string>();
  css.walkRules(rule => {
    rule.walkDecls(decl => { styles.set(rule.selector + ':' + decl.prop, decl.value); });
  });
  assert.equal(styles.get('.log-viewer-bounds:pointer-events'), 'none');
  assert.match(styles.get('.log-viewer-bounds:inset')!, /--ws-title-height/);
  assert.equal(styles.get('.log-viewer-window:pointer-events'), 'auto');
  assert.equal(styles.get('.log-viewer-content:overflow'), 'auto');
  assert.equal(styles.get('.log-viewer-content:overscroll-behavior'), 'contain');
});
