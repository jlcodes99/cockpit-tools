import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

function createSidebar() {
  const options = {
    isClassicLayout: true,
    classicCollapsed: false,
    classicScaleContentKey: 'platforms',
    isRemoteEnvironment: false,
    shouldShowUpdateActionEntry: false,
  };
  let scale = 1;
  let measurements = 0;
  let onResize = () => {};
  let onObservedChange = () => {};
  let measureHeight: ((scale: number) => number) | undefined;
  const warnings: unknown[][] = [];
  let nextFrame = 0;
  const frames = new Map<number, () => void>();
  const window = {
    innerWidth: 1280,
    innerHeight: 800,
    getComputedStyle: () => {
      measurements++;
      return { paddingTop: 4 * scale + 'px', paddingBottom: '0px' };
    },
    addEventListener: (_event: string, handler: () => void) => { onResize = handler; },
    removeEventListener: () => { onResize = () => {}; },
    requestAnimationFrame: (callback: () => void) => {
      frames.set(++nextFrame, callback);
      return nextFrame;
    },
    cancelAnimationFrame: (id: number) => frames.delete(id),
  };
  const nav = {
    get clientHeight() { return window.innerHeight; },
  };
  // The switcher uses a fixed 48px. The remaining sections scale with the sidebar.
  const contentHeight = () => (options.isRemoteEnvironment ? 504 : 588) * scale;
  const items = {
    firstElementChild: { getBoundingClientRect: () => ({ top: 0 }) },
    lastElementChild: {
      getBoundingClientRect: () => ({ bottom: (measureHeight?.(scale) ?? contentHeight()) - 4 * scale }),
    },
    get clientHeight() {
      const other = 190 + (options.classicCollapsed ? 80 : 0)
        + (options.shouldShowUpdateActionEntry ? 46 : 0);
      return Math.round(nav.clientHeight - other * scale - 48);
    },
    get scrollHeight() { return Math.max(this.clientHeight, Math.round(contentHeight())); },
  };
  class ResizeObserver {
    constructor(callback: () => void) { onObservedChange = callback; }
    observe() {}
    disconnect() { onObservedChange = () => {}; }
  }
  const hook = loadHookModule(new URL('./useClassicNavScale.ts', import.meta.url), {}, {
    window, ResizeObserver, console: { warn: (...args: unknown[]) => warnings.push(args) },
  });
  const render = () => hook.render(() => {
    const result = hook.exports.useClassicNavScale(options);
    result.sideNavRef.current = nav;
    result.navItemsRef.current = items;
    scale = result.classicAdaptiveScale;
    return result;
  });
  function settle() {
    let result = render();
    let count = 0;
    while (frames.size) {
      assert.ok(++count <= 6, 'sidebar continued resizing after the layout settled');
      const callbacks = [...frames.values()];
      frames.clear();
      callbacks.forEach((callback) => callback());
      result = hook.flush();
    }
    return result;
  }
  return {
    options, render, settle, frames, warnings, unmount: hook.unmount,
    overrideHeight(read?: (scale: number) => number) { measureHeight = read; },
    notifyObserver() { onObservedChange(); },
    measurements: () => measurements,
    resize(height: number) { window.innerHeight = height; onResize(); },
  };
}

test('classic sidebar settles instead of alternating between 100% and 95.578% at 800px', () => {
  const sidebar = createSidebar();
  sidebar.render();
  assert.equal(sidebar.measurements(), 1, 'a scale change must not immediately remeasure layout');
  const result = sidebar.settle();
  assert.ok(Math.abs(result.classicAdaptiveScale - (800 - 48) / (190 + 588)) < 0.004);
  assert.equal(result.classicNavNeedsScroll, false);
  for (let i = 0; i < 60; i++) {
    sidebar.resize(800);
    assert.equal(sidebar.settle().classicAdaptiveScale, result.classicAdaptiveScale);
  }
});

test('a faulty measurement cannot keep rescaling via animation frames or observer notifications', () => {
  const sidebar = createSidebar();
  sidebar.overrideHeight((scale) => scale === 1 ? 1000 : 300);
  const stopped = sidebar.settle();
  assert.equal(stopped.classicAdaptiveScale, 0.85);
  assert.equal(stopped.classicNavNeedsScroll, true);
  const count = sidebar.measurements();
  for (let i = 0; i < 60; i++) {
    sidebar.notifyObserver();
    sidebar.resize(800);
    sidebar.settle();
  }
  assert.equal(sidebar.measurements(), count);
  assert.equal(sidebar.warnings.length, 1);

  sidebar.overrideHeight();
  sidebar.resize(960);
  const recovered = sidebar.settle();
  assert.equal(recovered.classicAdaptiveScale, 1);
  assert.equal(recovered.classicNavNeedsScroll, false);
});

test('invalid or throwing layout measurements leave the menu scrollable until the content changes', () => {
  for (const fail of [() => NaN, () => Infinity, () => { throw new Error('measurement failed'); }]) {
    const sidebar = createSidebar();
    sidebar.overrideHeight(fail);
    const stopped = sidebar.settle();
    assert.equal(stopped.classicNavNeedsScroll, true);
    assert.equal(sidebar.warnings.length, 1);
    sidebar.overrideHeight();
    sidebar.options.classicScaleContentKey = 'changed';
    const recovered = sidebar.settle();
    assert.ok(recovered.classicAdaptiveScale > 0.95);
    assert.equal(recovered.classicNavNeedsScroll, false);
  }
});

test('observer-driven changes share the limit even with stable frames between them', () => {
  const sidebar = createSidebar();
  sidebar.settle();
  for (let i = 0; i < 20; i++) {
    sidebar.overrideHeight(() => i % 2 === 0 ? 1000 : 300);
    sidebar.notifyObserver();
    sidebar.settle();
  }
  assert.equal(sidebar.warnings.length, 1);
  assert.equal(sidebar.settle().classicNavNeedsScroll, true);
  assert.equal(sidebar.frames.size, 0);
});

test('classic sidebar adapts to SSH navigation, the update entry and a collapsed footer', () => {
  const sidebar = createSidebar();
  sidebar.settle();
  sidebar.options.isRemoteEnvironment = true;
  assert.equal(sidebar.settle().classicAdaptiveScale, 1);
  sidebar.options.isRemoteEnvironment = false;
  sidebar.options.shouldShowUpdateActionEntry = true;
  const expanded = sidebar.settle();
  assert.ok(expanded.classicAdaptiveScale < 0.93);
  assert.equal(expanded.classicNavNeedsScroll, false);
  sidebar.options.classicCollapsed = true;
  const collapsed = sidebar.settle();
  assert.equal(collapsed.classicAdaptiveScale, 0.85);
  assert.equal(collapsed.classicNavNeedsScroll, true);
});

test('small windows can scroll, minimization preserves scale and a larger window restores it', () => {
  const sidebar = createSidebar();
  sidebar.settle();
  sidebar.resize(600);
  const small = sidebar.settle();
  assert.equal(small.classicAdaptiveScale, 0.85);
  assert.equal(small.classicNavNeedsScroll, true);
  sidebar.resize(960);
  const large = sidebar.settle();
  assert.equal(large.classicAdaptiveScale, 1);
  assert.equal(large.classicNavNeedsScroll, false);
  sidebar.resize(1);
  assert.equal(sidebar.settle().classicAdaptiveScale, 1);
  sidebar.resize(780);
  sidebar.resize(790);
  assert.equal(sidebar.frames.size, 1);
  sidebar.unmount();
  assert.equal(sidebar.frames.size, 0);
});
