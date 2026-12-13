import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import type { TFunction } from 'i18next';
import type { GeminiDesktopAccount, GeminiUsageSnapshot } from '../types/geminiDesktop';
import {
  buildGeminiAccountPresentation,
  formatGeminiCredits,
  formatGeminiResetTime,
  getGeminiAccountIdentity,
  getGeminiSwitchSessionNotice,
  getGeminiTierBadge,
  getGeminiUsedPercent,
  presentGeminiAccount,
} from './geminiAccountPresentation';

const account: GeminiDesktopAccount = {
  id: 'example',
  email: 'example@example.com',
  auth_source: 'oauth',
  pending_oauth: false,
  needs_reauth: false,
  has_refresh_token: true,
  has_local_snapshot: false,
  tags: [],
  created_at: 1,
  updated_at: 1,
};

test('Gemini quota bars share the horizontal meter with their percentage in cards, lists and details', (t) => {
  const component = loadHookModule(new URL('../components/gemini/GeminiQuotaSection.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      t: (key: string, args?: { percent?: number }) =>
        args?.percent != null ? `已使用 ${args.percent}%` : key,
      i18n: { language: 'zh-CN' },
    }) },
    '@tauri-apps/plugin-opener': {},
  });
  t.after(component.unmount);
  const usage: GeminiUsageSnapshot = {
    schema_version: 1, fetched_at: 1, source: 'test', status: 'ok',
    five_hour: { budget_pool_type: 1, pct_used: 0, tooltip: 'Details for this window only' },
    weekly: { budget_pool_type: 2, pct_used: 0 },
  };
  const render = (snapshot: GeminiUsageSnapshot, props = {}) => {
    const presentation = buildGeminiAccountPresentation({ ...account, usage: snapshot }, 'zh-CN');
    return renderToStaticMarkup(component.render(() =>
      component.exports.GeminiQuotaSection({ presentation, ...props })));
  };
  for (const props of [{}, { compact: true }, { detailed: true }]) {
    const html = render(usage, props);
    assert.equal(html.split('class="ag-quota-cell-meter"><div class="ag-quota-bar-track"').length - 1, 2);
    assert.equal(html.split('aria-valuenow="0"').length - 1, 2);
    assert.equal(html.split('>已使用 0%</span>').length - 1, 2);
  }
  const partial = render({ ...usage, weekly: undefined });
  assert.equal(partial.split('class="ag-quota-bar-track"').length - 1, 1);
  assert.match(partial, /ag-quota-cell-pct neutral[^>]*>—<\/span>/);
});

test('Gemini does not report a launched client as signed in if the session is rejected or unconfirmed', () => {
  const switched = { account, user_alias: 'user1', switched: true, launched: true };
  assert.deepEqual(getGeminiSwitchSessionNotice({ ...switched, session_status: 'login_required' }), {
    kind: 'info', key: 'geminiDesktop.sessionLoginRequired',
  });
  assert.deepEqual(getGeminiSwitchSessionNotice({ ...switched, session_status: 'rejected' }), {
    kind: 'error', key: 'geminiDesktop.sessionRejected',
  });
  assert.deepEqual(getGeminiSwitchSessionNotice({ ...switched, session_status: 'unconfirmed' }), {
    kind: 'info', key: 'geminiDesktop.sessionUnconfirmed',
  });
  assert.equal(getGeminiSwitchSessionNotice({ ...switched, session_status: 'established' }), undefined);
});

test('plan labels preserve raw Gemini tiers, including unfamiliar values', () => {
  assert.deepEqual(getGeminiTierBadge({ ...account, plan_tier: 'TIER2' }), { raw: 'TIER2', tone: 'tier2' });
  assert.deepEqual(getGeminiTierBadge({ ...account, plan_tier: 'Future_Tier' }), { raw: 'Future_Tier', tone: 'neutral' });
  assert.equal(getGeminiTierBadge({ ...account, pending_oauth: true, plan_tier: 'TIER2' }).raw, null);
  assert.equal(getGeminiTierBadge(account).raw, null);
});

test('used percent truncates toward zero and credits distinguish zero from missing', () => {
  assert.equal(getGeminiUsedPercent(99.9), 99);
  assert.equal(getGeminiUsedPercent(0.9), 0);
  assert.equal(getGeminiUsedPercent(undefined), null);
  assert.equal(getGeminiUsedPercent(NaN), null);
  assert.equal(formatGeminiCredits(0, 'en-US'), '0');
  assert.equal(formatGeminiCredits(null, 'en-US'), null);
});

test('reset times use a local 24-hour clock and include the date only for weekly limits', () => {
  const date = new Date(2026, 10, 7, 9, 5);
  assert.equal(formatGeminiResetTime(date.getTime() / 1000, 'en-US'), '09:05');
  assert.match(formatGeminiResetTime(date.getTime() / 1000, 'zh-CN', true) ?? '', /11月7日.*09:05/u);
  assert.equal(formatGeminiResetTime(null, 'en-US'), null);
});

test('unavailable usage preserves the last successful snapshot without hiding the current status', () => {
  const success: GeminiUsageSnapshot = {
    schema_version: 1, fetched_at: 1, source: 'test', status: 'ok',
    five_hour: { budget_pool_type: 1, pct_used: 75.7 },
    overage_credits: { credits_remaining: 0 },
  };
  const presentation = buildGeminiAccountPresentation({
    ...account, usage: { schema_version: 1, fetched_at: 2, source: 'test', status: 'error' },
  }, 'en-US', success);
  assert.equal(presentation.status, 'unavailable');
  assert.equal(presentation.stale, true);
  assert.deepEqual(presentation.windows.map(({ percent, tone }) => [percent, tone]), [[75, 'medium'], [null, 'unknown']]);
  assert.equal(presentation.credits, '0');
});

test('accounts imported without an email can still display their local alias', () => {
  assert.equal(getGeminiAccountIdentity({ email: '', user_alias: 'local-profile' }), 'local-profile');
  assert.equal(getGeminiAccountIdentity({ email: 'example@example.com', user_alias: 'local-profile' }), 'example@example.com');
});

test('floating quota rows retain both reset times, raw tier, and zero credits', () => {
  const resetAt = new Date(2026, 10, 7, 9, 5).getTime() / 1000;
  const translate = ((key: string, args?: { percent?: number; time?: string; credits?: string }) => {
    if (args?.percent != null) return `${args.percent}% used`;
    if (args?.time) return `Resets at ${args.time}`;
    if (args?.credits) return `${args.credits} credits left`;
    return key;
  }) as TFunction;
  const presentation = presentGeminiAccount({
    ...account,
    plan_tier: 'Future_Tier',
    usage: {
      schema_version: 1, fetched_at: 10, source: 'test', status: 'ok',
      five_hour: { budget_pool_type: 1, pct_used: 90.9, refreshes_at: resetAt },
      weekly: { budget_pool_type: 2, pct_used: 20, refreshes_at: resetAt },
      overage_credits: { credits_remaining: 0 },
    },
  }, translate, 'en-US');
  assert.equal(presentation.planLabel, 'Future_Tier');
  assert.deepEqual(presentation.quotaItems.map(({ valueText, showProgress }) => [valueText, showProgress]), [
    ['90% used', true], ['20% used', true], ['0 credits left', false],
  ]);
  assert.equal(presentation.quotaItems[0].resetText, 'Resets at 09:05');
  assert.match(presentation.quotaItems[1].resetText ?? '', /November 7.*09:05/u);
  assert.equal(presentation.quotaItems[2].resetText, undefined);
});
