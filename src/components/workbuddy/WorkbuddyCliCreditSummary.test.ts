import test from 'node:test';
import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import type { WorkbuddyCliCredits } from '../../types/codexLocalAccess';

test('CLI credits distinguish a true zero, masked failures and a missing value', t => {
  const view = loadHookModule(new URL('./WorkbuddyCliCreditSummary.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      i18n: { language: 'en' }, t: (key: string, opt?: { time: string }) => opt ? key + ' ' + opt.time : key,
    }) },
  });
  t.after(view.unmount);
  const render = (overrides: Partial<WorkbuddyCliCredits>) => renderToStaticMarkup(view.render(() =>
    view.exports.WorkbuddyCliCreditSummary({ credits: {
      remaining: 1200.25, expiring24h: 9.5, nextExpiryAt: 1050000300000, updatedAt: 1050000000000,
      stale: false, refreshing: false, error: null, ...overrides,
    } })));
  const healthy = render({});
  assert.match(healthy, /1,200.25.*expiryHours.*9.5.*nearestExpiry.*lastSuccessfulQuery/);
  const zero = render({ remaining: 0, expiring24h: 0, nextExpiryAt: null });
  assert.match(zero, /<strong[^>]*>0<\/strong>/);
  assert.doesNotMatch(zero, /nearestExpiry|creditPending/);
  const empty = render({ remaining: null, expiring24h: null, updatedAt: null, nextExpiryAt: null });
  assert.match(empty, /creditPending/);
  assert.doesNotMatch(empty, /nearestExpiry|expiryHours|lastSuccessfulQuery/);
  const incomplete = render({ expiring24h: null, nextExpiryAt: null });
  assert.match(incomplete, /1,200.25.*expiryHours.*workbuddy.credits.empty/);
  assert.doesNotMatch(incomplete, /nearestExpiry|<bdi>0/);
  const pending = render({ refreshing: true });
  assert.match(pending, /aria-busy="true".*creditRefreshing.*disabled="".*lastSuccessfulQuery/);
  const queued = render({ refreshing: true, queued: true, error: 'queue_timeout' });
  assert.match(queued, /aria-busy="true".*creditQueued.*disabled="".*lastSuccessfulQuery/);
  assert.doesNotMatch(queued, /creditBusy|creditQueueTimeout|creditRefreshing/);
  const timedOut = render({ stale: false, refreshing: false, queued: false, error: 'queue_timeout' });
  assert.match(timedOut, /1,200.25.*lastSuccessfulQuery.*creditQueueTimeout/);
  assert.doesNotMatch(timedOut, /cachedData|disabled=""|creditBusy/);
  for (const [code, key] of [
    ['quota_denied', 'creditDenied'], ['auth_required', 'authRequired'],
    ['identity_mismatch', 'identityMismatch'], ['identity_unverified', 'identityUnverified'],
    ['unsupported', 'creditUnsupported'], ['busy', 'creditBusy'], ['timeout', 'creditTimeout'],
    ['profile_unavailable', 'profileUnavailable'], ['X:/private/identity', 'creditFailed'],
    ['__proto__', 'creditFailed'],
  ]) {
    const warning = render({ error: code, stale: true });
    assert.ok(warning.includes(key) && warning.includes('lastSuccessfulQuery') && warning.includes('cachedData'));
    assert.doesNotMatch(warning, /X:|private|__proto__|workbuddy-oauth:/);
  }
});
