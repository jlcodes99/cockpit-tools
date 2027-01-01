import assert from 'node:assert/strict';
import test from 'node:test';
import { floatingCardResizeHeight, measureFloatingCardContentHeight } from './floatingCardAppearance';

test('the fixed-width floating window requests logical height once, including at non-integer zoom', () => {
  for (const zoom of [0.5, 1, 1.25, 1.5, 2]) {
    const viewport = (height: number) => ({
      innerWidth: Math.round(250 / zoom),
      innerHeight: Math.round(height / zoom),
    });
    assert.equal(floatingCardResizeHeight(false, 290 / zoom, false, viewport(290)), null);
    const height = floatingCardResizeHeight(false, 350 / zoom, false, viewport(290));
    assert.ok(height && Math.abs(height - 350) <= 1);
    assert.equal(floatingCardResizeHeight(false, 350 / zoom, false, viewport(height)), null);
    assert.equal(floatingCardResizeHeight(false, 600 / zoom, false, viewport(290)), 520);
    assert.equal(floatingCardResizeHeight(true, 75 / zoom, true, viewport(110)), 240);
    assert.equal(floatingCardResizeHeight(true, 75 / zoom, false, viewport(240)), 75);
  }
});

test('platform, account, quota updates and mode changes follow the latest content in both directions', () => {
  let innerHeight = 290;
  for (const [description, minimal, measured, expected] of [
    ['Cursor', false, 416, 416],
    ['Codex', false, 242, 242],
    ['another account', false, 338, 338],
    ['collapse', true, 86, 86],
    ['more quotas', true, 154, 154],
    ['fewer quotas', true, 93, 93],
    ['expand', false, 242, 242],
    ['long content', false, 630, 520],
    ['shorter after scrolling', false, 224.5, 225],
  ] as const) {
    // A viewport-sized shell only exposes the shorter content during natural layout.
    let inlineHeight = '';
    const shell = {
      style: {
        getPropertyValue: () => inlineHeight,
        getPropertyPriority: () => '',
        setProperty: (_key: string, value: string) => { inlineHeight = value; },
        removeProperty: () => { inlineHeight = ''; },
      },
      getBoundingClientRect: () => ({ height: inlineHeight === 'auto' ? measured : innerHeight }),
    } as unknown as HTMLElement;
    const content = measureFloatingCardContentHeight(shell);
    assert.equal(inlineHeight, '');
    const height = floatingCardResizeHeight(minimal, content, false, { innerWidth: 250, innerHeight });
    assert.equal(height, expected, description);
    innerHeight = expected;
    assert.equal(floatingCardResizeHeight(minimal, measured, false, { innerWidth: 250, innerHeight }), null);
  }
});
