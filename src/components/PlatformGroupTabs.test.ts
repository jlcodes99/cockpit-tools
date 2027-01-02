import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { AccountGroup } from '../services/platformGroupService';

type ElementProps = Record<string, any>;

function findTabs(
  element: ReactNode,
  out: ElementProps[] = [],
): ElementProps[] {
  if (!isValidElement<ElementProps>(element)) return out;
  if (element.type === 'button' && element.props.role === 'tab') {
    out.push(element.props);
  }
  for (const child of Children.toArray(element.props.children)) {
    findTabs(child, out);
  }
  return out;
}

function findTablist(element: ReactNode): ElementProps | undefined {
  if (!isValidElement<ElementProps>(element)) return undefined;
  if (element.props.role === 'tablist') return element.props;
  for (const child of Children.toArray(element.props.children)) {
    const found = findTablist(child);
    if (found) return found;
  }
}

function makeHarness(extra: Record<string, unknown> = {}) {
  const listeners = new Map<string, Set<(event: any) => void>>();
  let rafQueue: Array<() => void> = [];
  let timerCallbacks: Array<() => void> = [];

  const windowMock = {
    addEventListener(type: string, fn: (event: any) => void) {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type)!.add(fn);
    },
    removeEventListener(type: string, fn: (event: any) => void) {
      listeners.get(type)?.delete(fn);
    },
    requestAnimationFrame(cb: () => void) {
      rafQueue.push(cb);
      return rafQueue.length;
    },
    cancelAnimationFrame() {
      rafQueue = [];
    },
    setTimeout(cb: () => void) {
      timerCallbacks.push(cb);
      return timerCallbacks.length;
    },
    clearTimeout() {},
  };

  const makeSlotEl = (id: string, left: number, width: number) => ({
    dataset: { groupTabId: id },
    style: {
      props: new Map<string, string>(),
      setProperty(name: string, val: string) {
        this.props.set(name, val);
      },
      removeProperty(name: string) {
        this.props.delete(name);
      },
      set transform(v: string) {
        this.props.set('transform', v);
      },
      get transform() {
        return this.props.get('transform') ?? '';
      },
    },
    hasPointerCapture: () => false,
    setPointerCapture() {},
    releasePointerCapture() {},
    getBoundingClientRect: () => ({ left, top: 0, width, height: 28 }),
  });

  const elA = makeSlotEl('g1', 60, 100);
  const elB = makeSlotEl('g2', 164, 80);
  const slotElements = [elA, elB];

  const classes = new Set<string>();
  const tablistNode = {
    classList: {
      add: (c: string) => classes.add(c),
      remove: (c: string) => classes.delete(c),
      has: (c: string) => classes.has(c),
    },
    querySelectorAll: () => slotElements,
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 320, height: 36 }),
  };

  const { exports: groupService } = loadHookModule(
    new URL('../services/platformGroupService.ts', import.meta.url),
    {
      '@tauri-apps/api/core': {},
      './accountGroupService': {},
      './codexAccountGroupService': {},
      '../utils/durableUiSettings': {},
    },
  );

  const h = loadHookModule(
    new URL('./PlatformGroupTabs.tsx', import.meta.url),
    {
      'react-i18next': { useTranslation: () => ({ t: (_k: string, d?: string) => d ?? _k }) },
      'lucide-react': { Plus: () => null },
      '../services/platformGroupService': { orderGroupsByIds: groupService.orderGroupsByIds },
    },
    { window: windowMock },
  );

  const emit = (type: string, event: any) => {
    for (const fn of Array.from(listeners.get(type) ?? [])) {
      fn(event);
    }
  };
  const flushRaf = () => {
    const q = rafQueue;
    rafQueue = [];
    for (const cb of q) cb();
  };
  const flushTimers = () => {
    const q = timerCallbacks;
    timerCallbacks = [];
    for (const cb of q) cb();
  };

  const groups: AccountGroup[] = [
    { id: 'g1', name: 'Unverified', accountIds: ['a1', 'a2', 'a3'], createdAt: 1 },
    { id: 'g2', name: 'Active', accountIds: ['a4', 'a5'], createdAt: 2 },
  ];

  const selected: Array<string | null> = [];
  const reorders: string[][] = [];

  const renderTree = () =>
    h.exports.PlatformGroupTabs({
      groups,
      activeGroupId: null,
      onSelectGroup: (id: string | null) => selected.push(id),
      onOpenManage() {},
      onReorderGroups: async (ids: string[]) => {
        reorders.push([...ids]);
      },
      totalCount: 5,
      ...extra,
    });

  const tree = h.render(renderTree);
  const tablist = findTablist(tree);
  if (tablist?.ref) tablist.ref.current = tablistNode;
  h.flush();

  return {
    h,
    renderTree,
    emit,
    flushRaf,
    flushTimers,
    selected,
    reorders,
    elA,
    elB,
    classes,
    getTabs: () => findTabs(h.render(renderTree)),
  };
}

test('ungrouped counts only live accounts and never enters drag order', () => {
  const props = {
    groups: [
      { id: 'g1', name: 'One', accountIds: ['a', 'b', 'gone'] },
      { id: 'g2', name: 'Two', accountIds: ['a'] },
    ],
    totalCount: 3, accounts: [{ id: 'a' }, { id: 'b' }, { id: 'c' }], showUngrouped: true,
  };
  const ctx = makeHarness(props);
  const tabs = ctx.getTabs();
  assert.equal(tabs.length, 4);
  assert.equal(tabs[1]['data-group-tab-id'], undefined);
  assert.equal(tabs[1].onPointerDown, undefined);
  assert.equal(tabs[1].children[1].props.children, 1);
  assert.equal(tabs[2].children[1].props.children, 2);
  tabs[1].onClick();
  assert.deepEqual(ctx.selected, ['__ungrouped__']);
  const empty = { ...props, accounts: props.accounts.slice(0, 2), totalCount: 2 };
  assert.equal(makeHarness(empty).getTabs().length, 3);
  const selected = makeHarness({ ...empty, activeGroupId: '__ungrouped__' }).getTabs();
  assert.equal(selected[1]['aria-selected'], true);
  assert.equal(selected[1].children[1].props.children, 0);
  assert.equal(makeHarness({ ...props, groups: [] }).getTabs().length, 1);
});

test('clicking a group tab without dragging selects it without triggering reorder', async () => {
  const ctx = makeHarness();
  const [, tab1] = ctx.getTabs();
  assert.ok(tab1);

  tab1.onPointerDown({
    button: 0,
    isPrimary: true,
    pointerType: 'mouse',
    pointerId: 1,
    clientX: 100,
    clientY: 14,
    currentTarget: ctx.elA,
  });
  ctx.emit('pointermove', {
    pointerId: 1,
    buttons: 1,
    clientX: 102,
    clientY: 14,
    preventDefault() {},
  });
  ctx.emit('pointerup', { pointerId: 1, clientX: 102, clientY: 14 });
  tab1.onClick();

  await settlePromises();
  assert.deepEqual(ctx.reorders, []);
  assert.deepEqual(ctx.selected, ['g1']);
});

test('pressing and dragging a group tab reorders tabs, suppresses trailing click, and updates optimistic order', async () => {
  const ctx = makeHarness();
  const [, , tab2] = ctx.getTabs();
  assert.ok(tab2);
  assert.equal(tab2['data-group-tab-id'], 'g2');

  // Press 'Active' (elB: left 164, width 80, center 204) and drag left past 'Unverified' center (110)
  tab2.onPointerDown({
    button: 0,
    isPrimary: true,
    pointerType: 'mouse',
    pointerId: 7,
    clientX: 204,
    clientY: 14,
    currentTarget: ctx.elB,
  });

  ctx.emit('pointermove', {
    pointerId: 7,
    buttons: 1,
    clientX: 90,
    clientY: 14,
    preventDefault() {},
  });
  assert.equal(ctx.classes.has('is-sorting'), true);
  ctx.flushRaf();
  assert.equal(ctx.elA.style.props.get('transform'), 'translate3d(84px, 0, 0)');

  ctx.emit('pointerup', { pointerId: 7, clientX: 90, clientY: 14 });
  // Trailing browser click right after pointerup must NOT switch active tab
  tab2.onClick();
  await settlePromises();

  assert.deepEqual(ctx.reorders, [['g2', 'g1']]);
  assert.deepEqual(ctx.selected, []);
  assert.equal(ctx.classes.has('is-sorting'), false);

  // Optimistic rendered order puts g2 first, and subsequent clicks select normally
  ctx.flushTimers();
  const updatedTabs = ctx.getTabs();
  assert.deepEqual(
    updatedTabs.slice(1).map((tab) => tab['data-group-tab-id']),
    ['g2', 'g1'],
  );
  updatedTabs[1].onClick();
  assert.deepEqual(ctx.selected, ['g2']);
});

test('Escape during drag cancels reordering cleanly', async () => {
  const ctx = makeHarness();
  const [allTab, , tab2] = ctx.getTabs();
  assert.equal(allTab['data-group-tab-id'], undefined);

  tab2.onPointerDown({
    button: 0,
    isPrimary: true,
    pointerType: 'mouse',
    pointerId: 9,
    clientX: 204,
    clientY: 14,
    currentTarget: ctx.elB,
  });
  ctx.emit('pointermove', {
    pointerId: 9,
    buttons: 1,
    clientX: 90,
    clientY: 14,
    preventDefault() {},
  });
  ctx.flushRaf();

  ctx.emit('keydown', { key: 'Escape', preventDefault() {} });
  ctx.emit('pointerup', { pointerId: 9, clientX: 90, clientY: 14 });
  await settlePromises();

  assert.deepEqual(ctx.reorders, []);
  assert.equal(ctx.classes.has('is-sorting'), false);
  assert.equal(ctx.elA.style.props.has('transform'), false);
});

test('group tab slot math resolves uneven-width swaps and neighbor shifts cleanly', () => {
  const ctx = makeHarness();
  const { computeGroupTabTargetIndex, computeGroupTabShiftPx, reorderGroupTabIds } = ctx.h.exports;
  const unevenSlots = [
    { id: 'unverified', left: 50, width: 120, centerX: 110 },
    { id: 'active', left: 174, width: 80, centerX: 214 },
    { id: 'vip', left: 258, width: 60, centerX: 288 },
  ];

  assert.equal(computeGroupTabTargetIndex(unevenSlots, 2, 240), 2);
  assert.equal(computeGroupTabTargetIndex(unevenSlots, 2, 210), 1);
  assert.equal(computeGroupTabTargetIndex(unevenSlots, 2, 100), 0);
  assert.equal(computeGroupTabTargetIndex(unevenSlots, 0, 220), 1);
  assert.equal(computeGroupTabTargetIndex(unevenSlots, 0, 300), 2);
  assert.equal(computeGroupTabTargetIndex([unevenSlots[0]], 0, 999), 0);

  assert.equal(computeGroupTabShiftPx(0, 2, 0, 64), 64);
  assert.equal(computeGroupTabShiftPx(1, 2, 0, 64), 64);
  assert.equal(computeGroupTabShiftPx(2, 2, 0, 64), 0);
  assert.equal(computeGroupTabShiftPx(1, 0, 1, 124), -124);
  assert.equal(computeGroupTabShiftPx(2, 0, 1, 124), 0);

  assert.deepEqual(Array.from(reorderGroupTabIds(['a', 'b', 'c'], 'c', 0)), ['c', 'a', 'b']);
  assert.deepEqual(Array.from(reorderGroupTabIds(['a', 'b', 'c'], 'a', 2)), ['b', 'c', 'a']);
  assert.deepEqual(Array.from(reorderGroupTabIds(['a', 'b'], 'missing', 0)), ['a', 'b']);
});
