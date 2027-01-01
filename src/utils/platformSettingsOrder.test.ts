import test from 'node:test';
import assert from 'node:assert/strict';
import { ALL_PLATFORM_IDS, type PlatformId } from '../types/platform';
import { platformSettingsOrderForMenu, platformSettingSections, showPlatformSettingsHeading } from './platformSettingsOrder';

const entry = (targetPlatformId: PlatformId, platformIds = [targetPlatformId]) => ({ targetPlatformId, platformIds });

test('settings preserve sidebar order ahead of More, with separate slots for grouped shortcuts', () => {
  const order = platformSettingsOrderForMenu([
    { targetPlatformId: null, platformIds: [] }, entry('t3code'), entry('orca'),
    entry('antigravity', ['antigravity', 'workbuddy', 'codex']), entry('claude_manager'), entry('codex'),
  ], [entry('cursor'), entry('workbuddy')]);
  const ids: PlatformId[] = ['codex', 'workbuddy', 'cursor', 'claude_manager', 't3code', 'antigravity', 'orca'];
  assert.deepEqual(ids.sort((a, b) => order[a] - order[b]),
    ['t3code', 'orca', 'antigravity', 'claude_manager', 'codex', 'cursor', 'workbuddy']);
});

test('settings follow reordering and preserve the shared Trae section and unlisted clients', () => {
  const order = platformSettingsOrderForMenu([entry('trae_cn'), entry('codex')], [entry('t3code')]);
  assert.ok(order.trae < order.codex && order.codex < order.t3code);
  assert.ok(order.antigravity > order.t3code);
  assert.equal(new Set(ALL_PLATFORM_IDS.map(id => order[id])).size, ALL_PLATFORM_IDS.length);
});


test('settings and jump use the same available sections, including Trae variants and accountless Orca', () => {
  const partial = platformSettingSections(['codex', 'trae']);
  assert.equal(partial.includes('codex'), false);
  assert.ok(partial.includes('trae') && partial.includes('orca'));
  assert.equal(partial.includes('codex_api_service'), false);
  assert.equal(platformSettingSections(['trae', 'trae_solo', 'trae_cn', 'trae_solo_cn']).includes('trae'), false);
});

test('platform headings distinguish shared Trae groups without repeating a single selection', () => {
  const variants: PlatformId[] = ['trae_solo', 'trae_cn', 'trae_solo_cn'];
  assert.deepEqual(platformSettingSections([]).filter(id => showPlatformSettingsHeading(id, [])), ['trae']);
  assert.equal(showPlatformSettingsHeading('trae', variants), false);
  for (const variant of variants) {
    const others = variants.filter(id => id !== variant);
    assert.ok(showPlatformSettingsHeading('trae', others));
    assert.ok(showPlatformSettingsHeading(variant, others));
    // The selector still reads Trae when this variant is the only enabled client.
    assert.ok(showPlatformSettingsHeading(variant, ['trae', ...others]));
  }
});
