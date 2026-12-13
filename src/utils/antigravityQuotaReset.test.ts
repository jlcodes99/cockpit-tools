import assert from 'node:assert/strict';
import test from 'node:test';
import {
  getEarliestUpcomingAntigravityResetMs,
  resolveEffectiveAntigravityQuota,
  scheduleNextAntigravityQuotaReset,
} from './antigravityQuotaReset';
import { createImportQuotaSync, shouldSyncAntigravityAccountsOnChangedEvent } from './accountSyncEvents';

test('shouldSyncAntigravityAccountsOnChangedEvent accepts Antigravity quota sync reasons', () => {
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({ platformId: 'antigravity', reason: 'import-quota-refresh' }),
    true,
  );
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'antigravity',
      reason: 'automatic-quota-refresh',
    }),
    true,
  );
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'antigravity',
      reason: 'cdp-quota-sync',
    }),
    true,
  );
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'antigravity',
      reason: 'local-reset-elapsed',
    }),
    true,
  );
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'antigravity',
      reason: 'oauth-quota-refresh',
    }),
    true,
  );
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'antigravity',
      reason: 'manual-other',
    }),
    false,
  );
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'codex',
      reason: 'cdp-quota-sync',
    }),
    false,
  );
});

test('slow import list reads keep the first result and merge queued updates into one final read', async () => {
  const reads: number[] = [];
  let persisted = 1;
  let release!: () => void;
  const pending = new Promise<void>((resolve) => { release = resolve; });
  const sync = createImportQuotaSync(async () => {
    const reading = persisted;
    await pending;
    reads.push(reading);
  });
  const finished = sync();
  while (persisted < 30) {
    persisted++;
    void sync();
  }
  release();
  await finished;
  assert.deepEqual(reads, [1, 30]);
});

test('getEarliestUpcomingAntigravityResetMs ignores expired, disabled, forbidden, and stale snapshots', () => {
  const now = Date.parse('2026-12-03T12:00:00Z');
  const earliest = getEarliestUpcomingAntigravityResetMs(
    [
      {
        disabled: true,
        quota: {
          last_updated: 0,
          models: [{ name: 'claude:5h', percentage: 20, reset_time: '2026-12-03T12:01:00Z' }],
        },
      },
      {
        quota: {
          last_updated: 0,
          is_forbidden: true,
          models: [{ name: 'claude:5h', percentage: 0, reset_time: '2026-12-03T12:02:00Z' }],
        },
      },
      {
        quota: {
          last_updated: 0,
          quota_data_stale: true,
          models: [{ name: 'claude:5h', percentage: 10, reset_time: '2026-12-03T12:03:00Z' }],
        },
      },
      {
        quota: {
          last_updated: 0,
          models: [
            { name: 'claude:5h', percentage: 0, reset_time: '2026-12-03T11:59:00Z' },
            { name: 'argon:5h', percentage: 0, reset_time: '2026-12-03T12:04:00Z' },
            { name: 'gemini:weekly', percentage: 80, reset_time: '2026-12-05T12:00:00Z' },
          ],
          quota_summary_groups: [
            {
              id: 'claude',
              name: 'Claude',
              windows: [{ id: 'claude:5h', period: '5h', percentage: 30, reset_time: '2026-12-03T12:05:00Z' }],
            },
          ],
        },
      },
    ],
    now,
  );

  assert.equal(earliest, Date.parse('2026-12-03T12:05:00Z'));
  assert.equal(getEarliestUpcomingAntigravityResetMs([], now), null);
});

test('scheduleNextAntigravityQuotaReset triggers right after expiry and cleans up cleanly', async () => {
  const now = Date.now();
  let fired = 0;
  const cancel = scheduleNextAntigravityQuotaReset(
    [
      {
        quota: {
          last_updated: 0,
          models: [{ name: 'claude:5h', percentage: 34, reset_time: new Date(now + 20).toISOString() }],
        },
      },
    ],
    () => {
      fired += 1;
    },
    now,
  );
  assert.ok(cancel);
  await new Promise((resolve) => setTimeout(resolve, 350));
  assert.equal(fired, 1);

  let canceledFired = 0;
  const cancelFuture = scheduleNextAntigravityQuotaReset(
    [
      {
        quota: {
          last_updated: 0,
          models: [{ name: 'claude:5h', percentage: 34, reset_time: new Date(now + 50).toISOString() }],
        },
      },
    ],
    () => {
      canceledFired += 1;
    },
    now,
  );
  assert.ok(cancelFuture);
  cancelFuture();
  await new Promise((resolve) => setTimeout(resolve, 350));
  assert.equal(canceledFired, 0);

  const effective = resolveEffectiveAntigravityQuota(
    {
      last_updated: 0,
      models: [
        { name: 'claude:5h', percentage: 34, reset_time: new Date(now - 1_000).toISOString() },
        { name: 'claude:weekly', percentage: 84, reset_time: new Date(now + 60_000).toISOString() },
      ],
    },
    now,
    false,
  );
  assert.equal(effective?.models[0].percentage, 100);
  assert.equal(effective?.models[1].percentage, 84);
});
