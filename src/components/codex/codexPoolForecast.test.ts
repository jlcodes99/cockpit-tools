import assert from 'node:assert/strict';
import test from 'node:test';
import { DAY, PERIOD, poolTimeline, poolSeries, poolWindows } from './codexPoolForecast';
import type { CodexAccount } from '../../types/codex';

test('the pool chart distinguishes exhausted windows from incomplete samples', () => {
  const point = { bucketStart: 0, observedAt: 0, shortRemaining: 0, weeklyRemaining: 80 };
  const samples = [[point], [point, { ...point, bucketStart: PERIOD }]];
  assert.deepEqual(poolSeries(samples, true, 0).slice(0,2), [160, null]);
  assert.equal(poolSeries(samples, false, 0)[0], 0);
});

test('weekly-only accounts appear once, expired or rejected windows are excluded', () => {
  const a = { quota: { hourly_window_present:true, weekly_window_present:false, hourly_window_minutes:10080,
    hourly_reset_time: 4*DAY/1000, hourly_percentage: 75 } } as CodexAccount;
  assert.deepEqual(poolWindows([{quota:{hourly_window_present:false,weekly_window_present:false}} as CodexAccount], DAY), []);
  const rows = poolWindows([a, {...a, requires_reauth:true}], DAY);
  assert.equal(rows.length,1);
  assert.equal(rows[0].floor,300/7);
  assert.equal(rows[0].remaining,75);
  assert.equal(poolWindows([a], 5*DAY).length,0);
});

test('project only confirmed cycles, stop at expiration and respect weekly blocks', () => {
  const a = {subscription_active_until: new Date(12*DAY).toISOString(),
    quota: {weekly_percentage: 30, weekly_reset_time: 3*DAY/1000, weekly_window_minutes:10080,
      hourly_percentage:25, hourly_reset_time:DAY/1000+600}} as CodexAccount;
  const rows = poolWindows([a],DAY);
  assert.deepEqual(poolTimeline(rows[1],DAY,28*DAY).map(s => [s.stop/DAY,s.value]), [[3,30],[10,100],[12,100]]);
  a.quota!.weekly_percentage = 0;
  assert.deepEqual(poolTimeline(poolWindows([a],DAY)[0],DAY,DAY/4).map(s => s.value),[0]);
});
