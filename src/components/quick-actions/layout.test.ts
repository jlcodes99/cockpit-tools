import test from 'node:test';
import assert from 'node:assert/strict';
import {
  defaultLayout, fitActions, orderedActions, placementOf, placeAction, readLayout, reorderPins,
  type ActionLayout, type ActionSpec,
} from './layout';

const commands: ActionSpec[] = [
  { id: 'tags' }, { id: 'provider' }, { id: 'refresh' }, { id: 'delete', manual: true }, { id: 'cli' },
];
const priority = ['provider', 'cli', 'refresh'];
const widths = new Map([['provider', 108], ['cli', 90], ['refresh', 92], ['tags', 65], ['delete', 52]]);
const visible = (space: number, layout = defaultLayout, actions = commands) =>
  fitActions(orderedActions(actions, layout, priority), layout, widths, space, 36, 8);

test('a provider is immediately available on a normal launch preview, overflow always retains the trigger', () => {
  assert.deepEqual(visible(600), ['provider', 'cli', 'refresh', 'tags']);
  assert.deepEqual(visible(152), ['provider']);
  assert.deepEqual(visible(0), []);
  assert.deepEqual(visible(36), []);
  // A smaller command can fill the last slot even when a long translation cannot fit.
  assert.deepEqual(visible(228), ['provider', 'tags']);
  assert.deepEqual(visible(250), ['provider', 'cli']);
  assert.deepEqual(visible(249.5), ['provider', 'tags']);
});

test('manual-only, forced into More, auto-fill off and restoring defaults remain distinct', () => {
  let layout = placeAction(defaultLayout, 'tags', 'pin');
  layout = placeAction(layout, 'refresh', 'more');
  assert.deepEqual(visible(600, layout), ['tags', 'provider', 'cli']);
  assert.deepEqual(visible(600, { ...layout, autoFill: false }), ['tags']);
  layout = placeAction(layout, 'delete', 'pin');
  assert.deepEqual(visible(600, layout), ['tags', 'delete', 'provider', 'cli']);
  layout = placeAction(layout, 'delete', 'auto');
  assert.equal(placementOf(layout, commands[3]), 'more');
  layout = placeAction(layout, 'refresh', 'auto');
  assert.deepEqual(visible(600, layout), ['tags', 'provider', 'cli', 'refresh']);
  assert.deepEqual(visible(600, defaultLayout), ['provider', 'cli', 'refresh', 'tags']);
  assert.deepEqual(visible(600, { ...defaultLayout, autoFill: false }), []);
});

test('reordering visible pins preserves unavailable features and only affects this layout', () => {
  const layout: ActionLayout = { pinned: ['cli', 'auth', 'provider', 'tags'], hidden: ['refresh'], autoFill: true };
  const pins = ['cli', 'provider', 'tags'];
  const next = reorderPins(layout, pins, 'tags', 'cli');
  assert.deepEqual(next.pinned, ['tags', 'auth', 'cli', 'provider']);
  assert.deepEqual(next.hidden, ['refresh']);
  assert.deepEqual(visible(116, next), ['tags']);
  assert.deepEqual(visible(600, next), ['tags', 'cli', 'provider']);
  assert.deepEqual(visible(600, layout), ['cli', 'provider', 'tags']);
  assert.equal(reorderPins(next, pins, 'auth', 'cli'), next);
  assert.equal(reorderPins(next, pins, 'cli', 'cli'), next);
  assert.deepEqual(visible(600, next, commands.filter(item => item.id !== 'provider')), ['tags', 'cli']);
});

test('a short-lived action can disappear and return without changing saved pins or creating duplicate buttons', () => {
  const saved = readLayout('{"pinned":["provider","tags","tags"],"hidden":["cli"],"autoFill":true}');
  assert.deepEqual(saved.pinned, ['provider', 'tags']);
  const localized = commands.map(item => ({ ...item, label: item.id === 'provider' ? 'Anbieter wechseln' : 'Other' }));
  assert.deepEqual(visible(600, saved, localized), ['provider', 'tags', 'refresh']);
  assert.deepEqual(visible(600, saved, []), []);
  assert.deepEqual(visible(600, readLayout(JSON.stringify(saved))), ['provider', 'tags', 'refresh']);
  for (const invalid of [null, '{', 'null', '{}', '{"pinned":[3],"hidden":[],"autoFill":false}']) {
    assert.deepEqual(readLayout(invalid), defaultLayout);
  }
});

test('resizing, fractional widths and a disappearing action never overbook the strip or change preferences', () => {
  const layout = placeAction(defaultLayout, 'provider', 'pin');
  const before = JSON.stringify(layout);
  for (const width of [0, 28, 32, 36, 80.75, 152, 320.5, 512, 1500, 41, 710]) {
    const result = visible(width, layout);
    assert.equal(new Set(result).size, result.length);
    const total = result.reduce((sum, id) => sum + widths.get(id)! + 8, 36);
    assert.ok(total <= width || result.length === 0);
    if (width >= 152) assert.equal(result[0], 'provider');
    assert.ok(!result.includes('delete'));
  }
  assert.equal(JSON.stringify(layout), before);
});
