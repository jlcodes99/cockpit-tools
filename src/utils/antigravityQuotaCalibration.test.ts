import assert from 'node:assert/strict';
import test from 'node:test';
import {
  formatCalibrationUsd,
  formatTierBadgeLabel,
  maskQuotaCalibrationEmail,
  parseLocalDateTimeInputMs,
  resolveActiveCalibrationEra,
} from './antigravityQuotaCalibration';
import type {
  QuotaCalibrationEra,
  QuotaCalibrationResponse,
} from '../types/antigravityTokenUsage';

function sampleEra(id: string, index: number, isCurrent: boolean): QuotaCalibrationEra {
  return {
    id,
    index,
    isCurrent,
    startMs: 1_796_000_000_000 + index * 1000,
    endMs: 1_796_000_000_000 + (index + 1) * 1000,
    weeklyDrop: 25,
    h5Drop: 50,
    thirdPartyDrop: 0,
    ratio5hToWeekly: 2,
    geminiTurns: 10,
    thirdPartyTurns: 0,
    totalTokens: 1_000_000,
    inputTokens: 90_000,
    outputTokens: 10_000,
    cacheReadTokens: 900_000,
    cacheWriteTokens: 0,
    cacheHitPct: 90.91,
    geminiCostUsd: 25,
    thirdPartyCostUsd: 0,
    estWeeklyUsd: 100,
    est5hUsd: 50,
    projWeeklyFrom5hUsd: 200,
    bestWeeklyUsd: 100,
    best5hUsd: 50,
    mixIsObserved: true,
    confidence: 'medium',
    modelCapacities: [],
    byModel: [],
    perAccount: [],
  };
}

test('maskQuotaCalibrationEmail masks local part while preserving domain', () => {
  assert.equal(maskQuotaCalibrationEmail('alice@example.com'), 'al***@example.com');
  assert.equal(maskQuotaCalibrationEmail('a@example.com'), 'a***@example.com');
  assert.equal(maskQuotaCalibrationEmail('user'), 'us***');
  assert.equal(maskQuotaCalibrationEmail('  '), '***');
});

test('formatCalibrationUsd and formatTierBadgeLabel format cleanly', () => {
  assert.equal(formatCalibrationUsd(100.126), '$100.13');
  assert.equal(formatCalibrationUsd(0.1234, 4), '$0.1234');
  assert.equal(formatCalibrationUsd(null), '—');
  assert.equal(formatTierBadgeLabel('pro'), 'Pro');
  assert.equal(formatTierBadgeLabel('ultra'), 'Ultra');
  assert.equal(formatTierBadgeLabel('free'), 'Free');
});

test('parseLocalDateTimeInputMs parses valid datetime strings and rejects empty/invalid', () => {
  assert.equal(parseLocalDateTimeInputMs(''), null);
  assert.equal(parseLocalDateTimeInputMs('not-a-date'), null);
  const parsed = parseLocalDateTimeInputMs('2026-12-06T07:03');
  assert.ok(typeof parsed === 'number' && parsed > 0);
});

test('resolveActiveCalibrationEra selects explicit era, customWindow, or latest era', () => {
  const era1 = sampleEra('era-1', 1, false);
  const era2 = sampleEra('era-2', 2, true);
  const custom = sampleEra('custom', 0, true);
  const resp: QuotaCalibrationResponse = {
    generatedAtMs: 1_796_100_000_000,
    hasQuotaHistory: true,
    resolvedTier: 'pro',
    selectedAccountId: null,
    attributionMode: 'local_pool',
    availableTiers: ['pro'],
    accounts: [],
    resetEvents: [],
    eras: [era1, era2],
    customWindow: custom,
  };

  assert.equal(resolveActiveCalibrationEra(resp, null)?.id, 'custom');
  assert.equal(resolveActiveCalibrationEra(resp, 'era-1')?.id, 'era-1');
  assert.equal(resolveActiveCalibrationEra({ ...resp, customWindow: null }, null)?.id, 'era-2');
  assert.equal(resolveActiveCalibrationEra(null, null), null);
});
