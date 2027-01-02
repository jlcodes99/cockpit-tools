import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { localUsageSummary, localWindowLabel, localWindowQuery } from './useAntigravityAccountWindows';
const t = ((key: string) => key.split('.').pop()) as TFunction;

test('Antigravity only displays known, matching, current local windows', () => {
  const now = 1_800_000_000_000;
  const resetTime = new Date(now + 3600000).toISOString();
  const item = { key:'gemini:5h', label:'Gemini', percentage:20, resetTime };
  const query = localWindowQuery('local', item, now)!;
  assert.equal(query.startAt, now - 4 * 3600000);
  assert.equal(localWindowQuery('local', { ...item, key:'carbon:weekly' }, now)?.startAt, now - 167 * 3600000);
  const usage = new Map([[item.key, { ...query, totalTokens:1500, turns:3 }]]);
  assert.equal(localWindowLabel(item, usage, t)?.title, 'badge ' + (1500).toLocaleString() + ' · turns 3');
  assert.equal(localWindowLabel({ ...item, key:'claude:5h' }, usage, t), null);
  assert.equal(localWindowLabel({ ...item, resetTime: new Date(now + 1000).toISOString() }, usage, t), null);
  assert.equal(localWindowQuery('local', { ...item, stale:true }, now), null);
  assert.equal(localWindowQuery('local', item, now + 3600000), null);
  assert.equal(localWindowQuery('local', { ...item, resetTime:'' }, now), null);
  assert.equal(localWindowQuery('local', { ...item, key:'unmapped' }, now), null);
});

test('weekly totals count each model family once and retain 5h details for hover and click', () => {
  const row = (windowKey: string, totalTokens: number, turns = 1) =>
    [windowKey, { accountId: 'local', windowKey, startAt: 0, totalTokens, turns }] as const;
  const usage = new Map([
    row('gemini:weekly', 700), row('gemini:5h', 200, 3),
    row('claude:weekly', 125), row('claude:5h', 50), row('carbon:weekly', 100),
  ]);
  const summary = localUsageSummary(usage, t)!;
  assert.equal(summary.value, '925');
  assert.equal(summary.rows.length, 5);
  assert.match(summary.title, /Gemini · 5h · 200 · turns 3/);
  assert.match(summary.title, /Claude · weeklyWindow · 125/);
  assert.equal(localUsageSummary(new Map([row('gemini:5h', 25)]), t)?.label, 'badge · 5h');
  assert.equal(localUsageSummary(new Map([row('gemini:weekly', 0), row('claude:5h', 30)]), t)?.value, '0');
  assert.equal(localUsageSummary(new Map([row('gemini:weekly', 70, 0), row('claude:5h', -1)]), t), null);
  assert.equal(localUsageSummary(new Map(), t), null);
});
