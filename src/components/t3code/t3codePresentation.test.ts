import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import type { T3CodeProviderInstanceView, T3CodeProviderRuntimeView } from '../../types/t3code';
import { needsT3codeCliLogin, resolveProviderRowStatus } from './t3codePresentation';

const t = ((key: string) => key) as TFunction;
const provider: T3CodeProviderInstanceView = {
  instanceId: 'antigravity',
  driver: 'antigravity',
  displayName: 'Antigravity',
  enabled: true,
  isBuiltinDefault: true,
  boundAccountId: 'account',
  boundAccountEmail: 'account@example.test',
  boundIsApiService: false,
  bindingAppliedLive: true,
  windows: [],
};

test('an interrupted model refresh settles into a retryable failure', () => {
  const pending = resolveProviderRowStatus({ ...provider, modelRefreshPending: true }, undefined, true, t);
  assert.equal(pending.tone, 'pending');
  const failed = resolveProviderRowStatus({
    ...provider,
    modelRefreshError: 'Model refresh was interrupted',
  }, undefined, true, t);
  assert.equal(failed.tone, 'warning');
  assert.equal(failed.title, 'Model refresh was interrupted');
  assert.equal(failed.canRetryModels, true);
  assert.equal(failed.needsRestart, false);
});

test('an unverified model list is distinct from a confirmed pending restart', () => {
  const staged: T3CodeProviderRuntimeView = {
    instanceId: provider.instanceId, source: 'staged', modelCount: 3, matchesGateway: false,
  };
  const unverified = resolveProviderRowStatus(provider, staged, true, t);
  assert.equal(unverified.text, 't3code.providerWorkspace.modelsUnverified');
  assert.equal(unverified.canRetryModels, true);
  assert.equal(unverified.needsRestart, false);
  const pendingDefault = resolveProviderRowStatus({
    ...provider,
    pendingDefault: { state: 'restartRequired' },
  }, staged, true, t);
  assert.equal(pendingDefault.needsRestart, true);
});

test('a verified model list and a confirmed authentication failure keep their own statuses', () => {
  const runtime: T3CodeProviderRuntimeView = {
    instanceId: provider.instanceId,
    accountEmail: provider.boundAccountEmail,
    authStatus: 'authenticated',
    availability: 'available',
    modelCount: 2,
    matchesGateway: false,
  };
  assert.equal(resolveProviderRowStatus(provider, runtime, true, t).tone, 'ready');
  const auth = resolveProviderRowStatus(provider, { ...runtime, authStatus: 'unauthenticated' }, true, t);
  assert.equal(auth.text, 't3code.providerWorkspace.authRequired');
  assert.equal(auth.canRetryModels, undefined);
});

test('T3 Code and Orca keep the Antigravity badge when only the account snapshot is loaded', async () => {
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const { T3codeAccountPlanBadge } = await import('./t3codePresentation');
  const { createInstance } = await import('i18next');
  const { I18nextProvider } = await import('react-i18next');
  const i18n = createInstance();
  await i18n.init({ lng: 'en', resources: {} });
  const render = (driver: 'codex' | 'antigravity', accountId: string) =>
    renderToStaticMarkup(createElement(I18nextProvider, { i18n },
      createElement(T3codeAccountPlanBadge, { driver, accountId, plan: 'G1-ULTRA-LITE-TIER' })));
  const direct = render('antigravity', 'source');
  assert.match(direct, /tier-badge ultra.*>ULTRA 5X</);
  assert.equal(render('codex', 'codex_antigravity_' + 'a'.repeat(32)), direct);
  assert.match(render('codex', 'other'), />G1-ULTRA-LITE-TIER</);
});

test('API service cards show platform windows beyond the first two Codex windows', async () => {
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const { T3codeQuotaSection } = await import('./t3codePresentation');
  const { createInstance } = await import('i18next');
  const { I18nextProvider } = await import('react-i18next');
  const i18n = createInstance();
  await i18n.init({ lng: 'en', resources: { en: { translation: {
    'codex.localAccess.quotaPool.average': 'Average {{value}}%',
  } } } });
  const section = createElement(T3codeQuotaSection, {
    driver: 'codex',
    allowQuotaOverflow: true,
    compact: true,
    windows: [
      { id: '5h', label: '5h', remainingPercent: 100 },
      { id: 'weekly', label: '7d', remainingPercent: 100 },
      { id: 'acp:antigravity:window:gemini-5h', label: 'Antigravity · Gemini · 5h (2/3)', remainingPercent: 92 },
      { id: 'acp:workbuddy:credits', label: 'WorkBuddy · AI credits', remainingAmount: 15507.210001 },
    ],
  });
  const html = renderToStaticMarkup(createElement(I18nextProvider, { i18n }, section));
  assert.match(html, /Average 92%/);
  assert.match(html, /Antigravity · Gemini · 5h \(2\/3\)/);
  assert.match(html, /WorkBuddy · AI credits/);
  assert.ok(html.includes((15507.21).toLocaleString(undefined)));
});

test('compact Antigravity quotas group by model ID and period without inventing a missing quota', async () => {
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const { T3codeQuotaSection } = await import('./t3codePresentation');
  const { createInstance } = await import('i18next');
  const { I18nextProvider } = await import('react-i18next');
  const i18n = createInstance();
  await i18n.init({ lng: 'en', resources: { en: { translation: {
    'settings.general.codexAppUiInjectionFiveHourLabel': '5h',
    'settings.general.codexAppUiInjectionWeeklyLabel': 'Week',
  } } } });
  const render = (period: string) => renderToStaticMarkup(createElement(I18nextProvider, { i18n },
    createElement(T3codeQuotaSection, {
      driver: 'antigravity', compact: true, cached: true, windows: [],
      quotaSummaryGroups: [
        { id: 'a', name: 'First model', windows: [
          { id: 'a-w', period, percentage: 22 }, { id: 'a-s', period: '5h', percentage: 94 },
        ] },
        { id: 'b', name: 'Second model', windows: [{ id: 'b-w', period: 'weekly', percentage: 0 }] },
      ],
    })));
  const paired = render('weekly');
  assert.match(paired, />5h<.*>Week<.*>First model<.*>94%<.*>22%<.*>Second model<.*>—<.*>0%</);
  assert.match(paired, /title="Second model"/);
  for (const period of ['daily', '5h']) {
    assert.match(render(period), />22%<.*>94%<.*>0%</);
  }
});

test('a retired desktop binding shows CLI sign-in even when T3 retained only the display name', () => {
  const old = { ...provider, driver: 'workbuddy' as const, boundAccountId: undefined };
  assert.equal(needsT3codeCliLogin(old), true);
  assert.equal(needsT3codeCliLogin({ ...old, boundAccountEmail: undefined }), false);
  assert.equal(needsT3codeCliLogin(provider), false);
  const bound = { ...old, boundAccountId: 'verified' };
  assert.equal(needsT3codeCliLogin(bound, { authExpired: true }), true);
  assert.equal(needsT3codeCliLogin(bound, { authExpired: false }), false);
});
