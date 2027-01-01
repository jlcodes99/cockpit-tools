import assert from 'node:assert/strict';
import test from 'node:test';
import { aggregateCycleResources, parseCycleRemain, parseCycleTotal } from './codebuddy-suite/parser';
import { resolveCodexWindowStartSeconds } from './codexWindowStats';
import { formatResetTimeAbsolute } from './account';

test('aggregateCycleResources drops CapacityType 4 slice metadata when merging multiple packages', () => {
  const pkg1 = {
    CapacityType: 4,
    CycleCapacitySizePrecise: '100',
    CycleCapacityRemainPrecise: '60',
    SlicePeriodUsageDetails: [{
      SlicePeriodCapacitySizePrecise: '20',
      SlicePeriodCapacityRemainPrecise: '10',
    }],
  };
  const pkg2 = {
    CycleCapacitySizePrecise: '50',
    CycleCapacityRemainPrecise: '30',
  };
  const merged = aggregateCycleResources([pkg1, pkg2])!;
  assert.equal(parseCycleTotal(merged), 70);
  assert.equal(parseCycleRemain(merged), 40);
  assert.equal('CapacityType' in merged, false);
  assert.equal('SlicePeriodUsageDetails' in merged, false);

  const single = aggregateCycleResources([pkg1])!;
  assert.equal(parseCycleTotal(single), 20);
  assert.equal(parseCycleRemain(single), 10);
});

test('resolveCodexWindowStartSeconds ignores zero sentinel and normalizes millisecond resetAt', () => {
  const nowSeconds = 1_700_000_000;
  assert.equal(resolveCodexWindowStartSeconds(0, 300, nowSeconds, 300), nowSeconds - 300 * 60);
  assert.equal(resolveCodexWindowStartSeconds(-10, 300, nowSeconds, 300), nowSeconds - 300 * 60);
  assert.equal(
    resolveCodexWindowStartSeconds((nowSeconds + 3600) * 1000, 300, nowSeconds, 300),
    nowSeconds + 3600 - 300 * 60,
  );
  assert.equal(
    resolveCodexWindowStartSeconds((nowSeconds - 120) * 1000, 300, nowSeconds, 300),
    nowSeconds - 120,
  );
});

test('formatResetTimeAbsolute formats valid ISO timestamps and ignores empty/invalid input', () => {
  assert.equal(formatResetTimeAbsolute(''), '');
  assert.equal(formatResetTimeAbsolute('not-a-date'), '');
  const formatted = formatResetTimeAbsolute('2026-06-15T12:30:00Z');
  assert.match(formatted, /^\d{2}\/\d{2} \d{2}:\d{2}$/);
});
