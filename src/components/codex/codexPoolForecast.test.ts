import assert from 'node:assert/strict';
import test from 'node:test';
import { DAY, PERIOD, poolTimeline, poolSeries, poolWindows, poolSteps, poolReserveSeries, poolTotals, poolViewport } from './codexPoolForecast';
import type { CodexAccount } from '../../types/codex';

test('zoom keeps the selected time fixed, panning stays in range and zooming out restores the full chart', () => {
  const full = { offset: 0, span: 1 };
  const zoomed = poolViewport(full, 0.5, 0.25, 0.25, 1/8);
  assert.deepEqual(zoomed, { offset: 0.125, span: 0.5 });
  assert.deepEqual(poolViewport(zoomed, 1, 1, 0, 1/8), { offset: 0.5, span: 0.5 });
  assert.deepEqual(poolViewport(zoomed, 0.01, 0, 1, 1/8), { offset: 0, span: 1/8 });
  assert.deepEqual(poolViewport(zoomed, 3, 0.9, 0.1, 1/8), full);
});

test('the pool chart distinguishes exhausted windows from incomplete samples', () => {
  const point = { bucketStart: 0, observedAt: 0, shortRemaining: 0, weeklyRemaining: 80 };
  const samples = [[point], [point, { ...point, bucketStart: PERIOD }]];
  assert.deepEqual(poolSeries(samples, true, 0).slice(0,2), [160, null]);
  assert.equal(poolSeries(samples, false, 0)[0], 0);
  assert.equal(poolSeries([[{...point, shortRemaining: 70, weeklyRemaining: 0}]], false, 0)[0], 0);
  assert.equal(poolSeries([[{...point, shortRemaining: null, weeklyRemaining: 0}]], false, 0)[0], null);
});

test('two windows of the same kind contribute once using the same slot as history', () => {
  const account = {quota: {hourly_percentage: 80, weekly_percentage: 30,
    hourly_window_minutes: 10080, weekly_window_minutes: 10080}} as CodexAccount;
  assert.deepEqual(poolWindows([account], DAY).map(row => row.remaining), [30]);
  account.quota!.hourly_window_minutes = 300;
  account.quota!.weekly_window_minutes = 1440;
  assert.deepEqual(poolWindows([account], DAY).map(row => row.remaining), [80]);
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

test('pool steps combine simultaneous recoveries without reviving blocked or expired accounts', () => {
  const row = (id: string, remaining: number, expires: number, week: number) => ({
    id, subscription_active_until: new Date(expires).toISOString(),
    quota: {hourly_percentage:remaining, hourly_reset_time:2*DAY/1000, hourly_window_minutes:300,
      weekly_percentage:week, weekly_reset_time:5*DAY/1000, weekly_window_minutes:10080},
  }) as CodexAccount;
  const rows = poolWindows([row('a',20,4*DAY,80), row('b',50,6*DAY,2),
    row('c',35,2*DAY,25), row('blocked',80,7*DAY,0)],DAY).filter(r => !r.weekly);
  assert.deepEqual(poolSteps(rows, false, DAY, 4*DAY), [
    {at:DAY,value:105}, {at:2*DAY,value:200}, {at:4*DAY,value:100},
  ]);
  assert.equal(poolTotals(rows).spendable, null);
});

test('reserve does not project older cycles and weekly capacity drops at expiration', () => {
  const a = {subscription_active_until:new Date(9*DAY).toISOString(),
    quota:{weekly_reset_time:7*DAY/1000,weekly_window_minutes:10080,weekly_percentage:95,
      weekly_window_present:true,hourly_window_present:false}} as CodexAccount;
  const rows = poolWindows([a], DAY);
  assert.deepEqual(poolReserveSeries(rows, -PERIOD).slice(0,3), [null,100,600/7]);
  assert.deepEqual(poolSteps(rows,true,DAY,14*DAY), [{at:DAY,value:100/7},{at:9*DAY,value:0}]);
  assert.equal(poolTotals(rows).spendable, 95-600/7);
  assert.equal(poolTotals([{...rows[0],remaining:0}]).spendable,0);
  assert.deepEqual(poolSteps([{...rows[0],repeats:false}],true,DAY,14*DAY),[]);
  assert.equal(poolTotals([{...rows[0],expiresFirst:true}]).floor, null);
});

test('expiry in seconds and milliseconds has the same cutoff and cannot create a future reset', () => {
  const now = Date.UTC(2026, 0, 1);
  const expiry = now + PERIOD;
  for (const until of [String(expiry / 1000), String(expiry)]) {
    const account = { subscription_active_until: until, quota: {
      hourly_percentage: 40, hourly_reset_time: expiry / 1000, hourly_window_minutes: 300,
      hourly_window_present: true, weekly_window_present: false,
    } } as CodexAccount;
    const rows = poolWindows([account], now);
    assert.equal(rows[0].expiresFirst, true);
    assert.deepEqual(poolSteps(rows, false, now, DAY), [{ at: now, value: 40 }, { at: expiry, value: 0 }]);
    assert.deepEqual(poolWindows([account], expiry), []);
  }
});
