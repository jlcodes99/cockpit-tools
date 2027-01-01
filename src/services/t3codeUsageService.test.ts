import assert from 'node:assert/strict';
import { test, type TestContext } from 'node:test';
import { buildT3codeUsageQuery } from './t3codeUsageService';

function setLocalTime(t: TestContext, timeZone: string, utcTime: string) {
  const previousTimeZone = process.env.TZ;
  process.env.TZ = timeZone;
  t.after(() => {
    if (previousTimeZone === undefined) {
      delete process.env.TZ;
    } else {
      process.env.TZ = previousTimeZone;
    }
  });
  t.mock.timers.enable({ apis: ['Date'], now: new Date(utcTime) });
}

test('multi-day usage ranges include the chosen number of dates after the spring DST change', (t) => {
  setLocalTime(t, 'America/New_York', '2026-03-09T04:30:00.000Z');
  const ranges = [[7, '2026-03-03'], [30, '2026-02-08'], [90, '2025-12-10']] as const;

  for (const [days, expectedStart] of ranges) {
    const query = buildT3codeUsageQuery(undefined, days);
    assert.equal(query.untilDay, '2026-03-09');
    assert.equal(query.sinceDay, expectedStart);
  }
});

test('multi-day usage ranges include the first expected date after the fall DST change', (t) => {
  setLocalTime(t, 'America/New_York', '2026-11-02T04:30:00.000Z');
  const query = buildT3codeUsageQuery(undefined, 7);
  assert.equal(query.untilDay, '2026-11-01');
  assert.equal(query.sinceDay, '2026-10-26');
});

test('the first date remains included when its local evening jumps to midnight', (t) => {
  setLocalTime(t, 'America/Nuuk', '2026-04-04T00:30:00.000Z');
  const query = buildT3codeUsageQuery(undefined, 7);
  assert.equal(query.untilDay, '2026-04-03');
  assert.equal(query.sinceDay, '2026-03-28');
});

test('the hourly usage range covers exactly 24 elapsed hours across the DST change', (t) => {
  setLocalTime(t, 'America/New_York', '2026-03-09T04:30:00.000Z');
  const query = buildT3codeUsageQuery(undefined, 1);
  assert.equal(query.sinceTime, '2026-03-08T04:30:00.000Z');
  assert.equal(query.untilTime, '2026-03-09T04:30:00.000Z');
});

test('visiting many instances releases older snapshots but keeps the current range available', async () => {
  const { loadHookModule } = await import('../../tests/helpers/reactHookHarness');
  const { exports: service } = loadHookModule(new URL('./t3codeUsageService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (_: string, { query }: { query: { instanceId: string } }) =>
        ({ instanceId: query.instanceId, summary: { buckets: [] } }),
    },
  });
  for (let i = 0; i < 48; i++) await service.getT3codeUsageSummary({ instanceId: String(i), rangeDays: 90 });
  assert.equal(service.peekT3codeUsageCache('0', 90), null);
  assert.equal(service.peekT3codeUsageCache('47', 90).instanceId, '47');
  assert.equal(service.peekT3codeUsageCache('47', 30), null);
});
