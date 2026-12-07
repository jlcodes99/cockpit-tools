import assert from 'node:assert/strict';
import { test } from 'node:test';
import { calculateNextIntervalRuns } from './antigravityWakeupSchedule';

test('an overnight window keeps the next run after midnight across a year boundary', () => {
  const runs = calculateNextIntervalRuns(22 * 60, 2 * 60, 2, 3, new Date(2026, 0, 1, 0, 1));
  assert.deepEqual(runs, [
    new Date(2026, 0, 1, 2),
    new Date(2026, 0, 1, 22),
    new Date(2026, 0, 2, 0),
  ]);
});

test('a run is strictly after the cursor and equal window bounds give one run per day', () => {
  assert.deepEqual(
    calculateNextIntervalRuns(22 * 60, 2 * 60, 2, 1, new Date(2026, 0, 1, 2)),
    [new Date(2026, 0, 1, 22)],
  );
  assert.deepEqual(
    calculateNextIntervalRuns(10 * 60, 10 * 60, 2, 2, new Date(2026, 0, 1, 10)),
    [new Date(2026, 0, 2, 10), new Date(2026, 0, 3, 10)],
  );
});

test('an overnight window uses local end time and elapsed-hour intervals across DST', () => {
  const previousTimeZone = process.env.TZ;
  process.env.TZ = 'America/New_York';
  try {
    const spring = calculateNextIntervalRuns(22 * 60, 4 * 60, 2, 2, new Date('2026-03-08T00:01:00-05:00'));
    assert.deepEqual(spring.map(run => run.toISOString()), ['2026-03-08T07:00:00.000Z', '2026-03-09T02:00:00.000Z']);

    const springGap = calculateNextIntervalRuns(22 * 60, 2 * 60, 2, 3, new Date('2026-03-07T21:59:00-05:00'));
    assert.deepEqual(springGap.map(run => run.toISOString()), [
      '2026-03-08T03:00:00.000Z',
      '2026-03-08T05:00:00.000Z',
      '2026-03-08T07:00:00.000Z',
    ]);

    const overlapping = calculateNextIntervalRuns(185, 175, 1, 2, new Date('2026-03-08T03:04:00-04:00'));
    assert.deepEqual(overlapping.map(run => run.toISOString()), ['2026-03-08T07:05:00.000Z', '2026-03-08T08:05:00.000Z']);

    const autumn = calculateNextIntervalRuns(22 * 60, 4 * 60, 2, 2, new Date('2026-11-01T00:01:00-04:00'));
    assert.deepEqual(autumn.map(run => run.toISOString()), ['2026-11-01T06:00:00.000Z', '2026-11-01T08:00:00.000Z']);

    const autumnFold = calculateNextIntervalRuns(22 * 60, 90, 1, 2, new Date('2026-11-01T00:01:00-04:00'));
    assert.deepEqual(autumnFold.map(run => run.toISOString()), ['2026-11-01T05:00:00.000Z', '2026-11-02T03:00:00.000Z']);
  } finally {
    if (previousTimeZone === undefined) {
      delete process.env.TZ;
    } else {
      process.env.TZ = previousTimeZone;
    }
  }
});
