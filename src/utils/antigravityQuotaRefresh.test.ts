import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { I18nextProvider } from 'react-i18next';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { AntigravityQuotaStatusNotice, isLegacyLogin, previousQuotaTime } from '../components/antigravity/AntigravityQuotaStatusNotice';
import { AntigravityQuotaSection } from '../components/AntigravityQuotaSection';
import zh from '../locales/zh-CN.json';
import { isAccountNeedsReauth } from '../presentation/platformAccountPresentation';
import type { useAccountStore } from '../stores/useAccountStore';
import type { Account } from '../types/account';
import { classifyQuotaFailure, quotaIssue, quotaRefreshFeedback } from './antigravityQuotaIssue';
import { canSwitchQuotaMethod } from '../components/antigravity/AntigravityQuotaStatusNotice';
import { getAntigravityQuotaRefreshError } from './account';

const quota = {
  models: [{ name: 'gemini-3.1-pro-high', percentage: 78, reset_time: '2026-12-08T17:00:00Z' }],
  last_updated: 100,
};

const account: Account = {
  id: 'account-id',
  email: 'account@example.test',
  created_at: 0,
  last_used: 0,
  token: { access_token: '', refresh_token: '', expiry_timestamp: 0, expires_in: 0, token_type: 'Bearer' },
  quota,
};

const timeout = {
  started_at: 200_000_000,
  error: { reason: 'ANTIGRAVITY_QUOTA_CLI_TIMEOUT' },
};

function loadAccountStore(fetchAccountQuota: (id: string) => Promise<Account>) {
  const { exports } = loadHookModule(new URL('../stores/useAccountStore.ts', import.meta.url), {
    '../services/accountService': { fetchAccountQuota },
  }, { localStorage: { getItem: () => null, setItem: () => {} } });
  const store: typeof useAccountStore = exports.useAccountStore;
  store.setState({ accounts: [account], fetchCurrentAccount: async () => {} });
  return store;
}

test('manual refresh succeeds when quota is available after a CLI timeout', async () => {
  const refreshed = {
    ...account,
    quota: { ...quota, last_updated: 200, queried_with_agy: false },
    agy_quota_check: { ...timeout, fallback_succeeded: true },
    quota_error: { message: 'Additional quota window unavailable', timestamp: 200 },
  };
  const store = loadAccountStore(async () => refreshed);
  await store.getState().refreshQuota(account.id);
  const updated = store.getState().accounts[0];
  assert.equal(updated.quota?.last_updated, 200);
  assert.equal(getAntigravityQuotaRefreshError(updated), undefined);
});

test('an unsuccessful refresh remains a failure when the displayed quota is from a previous refresh', () => {
  const error = { message: 'ANTIGRAVITY_QUOTA_LEGACY_EMPTY', reason: 'ANTIGRAVITY_QUOTA_LEGACY_EMPTY', timestamp: 200 };
  const failed = { ...account, agy_quota_check: { ...timeout, fallback_succeeded: false }, quota_error: error };
  assert.equal(getAntigravityQuotaRefreshError(failed), error);
});

test('existing accounts still report quota failures, and missing CLI is handled by the install guide', () => {
  const error = { message: 'Connection failed', timestamp: 200 };
  assert.equal(getAntigravityQuotaRefreshError({ ...account, quota_error: error }), error);

  for (const reason of ['ANTIGRAVITY_QUOTA_CLI_REQUIRED', 'ANTIGRAVITY_QUOTA_CLI_OUTDATED']) {
    assert.equal(getAntigravityQuotaRefreshError({ ...account, quota_error: { ...error, reason } }), undefined);
  }
});

test('an account that needs verification retains its verification action even when quota is available', () => {
  const refreshed = {
    ...account,
    agy_quota_check: { ...timeout, fallback_succeeded: true },
    quota_error: { message: 'Verify your account', reason: 'VALIDATION_REQUIRED', timestamp: 200 },
  };
  assert.equal(getAntigravityQuotaRefreshError(refreshed), undefined);
  assert.equal(isAccountNeedsReauth(refreshed), true);
});

const i18n = createInstance();
void i18n.init({ lng: 'zh-CN', resources: { 'zh-CN': { translation: zh } }, initImmediate: false });

function renderAgyNotice(account: Account) {
  return renderToStaticMarkup(createElement(I18nextProvider, { i18n },
    createElement(AntigravityQuotaStatusNotice, { account, onDetails: () => {} }),
  ));
}

test('region eligibility remains visible whether or not the refresh obtains quota', () => {
  const reason = 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE';
  for (const fallback_succeeded of [true, false]) {
    const agy_quota_check = { started_at: 1, error: { reason }, fallback_succeeded };
    assert.match(renderAgyNotice({ ...account, agy_quota_check }), />地区资格不符<\/span>/);
  }
  const quota_error = { reason, message: reason, timestamp: 1 };
  assert.match(renderAgyNotice({ ...account, quota_error }), />地区资格不符<\/span>/);
  assert.equal(renderAgyNotice({ ...account, quota_error, agy_quota_check: { started_at: 2, fallback_succeeded: false } }), '');
});

test('a CLI timeout or missing CLI does not get a region eligibility warning', () => {
  for (const reason of [timeout.error.reason, 'ANTIGRAVITY_QUOTA_CLI_REQUIRED']) {
    const agy_quota_check = { started_at: 1, error: { reason }, fallback_succeeded: true };
    assert.equal(renderAgyNotice({ ...account, agy_quota_check }), '');
  }
});

test('a Google userinfo EOF is diagnostic only, including when fallback succeeds', () => {
  const detail = 'Error: Eligibility check failed: Get "https://www.googleapis.com/oauth2/v2/userinfo": EOF';
  for (const reason of ['ANTIGRAVITY_QUOTA_CLI_USERINFO_CONNECTION_CLOSED', 'ANTIGRAVITY_QUOTA_CLI_FAILED']) {
    const refreshed = {
      ...account,
      agy_quota_check: { started_at: 1, error: { reason, detail }, fallback_succeeded: true },
    };
    assert.equal(renderAgyNotice(refreshed), '');
    const failed = { ...refreshed, agy_quota_check: { ...refreshed.agy_quota_check, fallback_succeeded: false } };
    assert.equal(quotaIssue(failed)?.key, 'accounts.agyQuota.userinfoConnectionClosed');
    assert.equal(renderAgyNotice(failed), '');
    assert.equal(isAccountNeedsReauth(refreshed), false);
  }
});

test('unsupported quota stays distinct from failed authentication and exposes lookup information', () => {
  const unsupportedAccount: Account = {
    ...account,
    quota: { models: [], last_updated: 200, queried_with_agy: true, quota_unsupported: true },
    agy_quota_check: { started_at: 200, error: { reason: 'ANTIGRAVITY_QUOTA_UNSUPPORTED' }, fallback_succeeded: false },
    quota_error: { reason: 'ANTIGRAVITY_QUOTA_UNSUPPORTED', message: 'ANTIGRAVITY_QUOTA_UNSUPPORTED', timestamp: 200 },
  };
  assert.equal(getAntigravityQuotaRefreshError(unsupportedAccount), undefined);
  assert.match(renderAgyNotice(unsupportedAccount), /暂不支持额度/);
  const subsequentError = { reason: 'invalid_grant', message: 'invalid_grant', timestamp: 201 };
  const unsupportedThenFailed: Account = {
    ...unsupportedAccount,
    agy_quota_check: { started_at: 201, error: { reason: 'invalid_grant' }, fallback_succeeded: false },
    quota_error: subsequentError,
  };
  assert.equal(getAntigravityQuotaRefreshError(unsupportedThenFailed), subsequentError);
  const t = ((key: string) => zh.accounts.agyQuota[key.split('.').pop() as keyof typeof zh.accounts.agyQuota] ?? key) as Parameters<typeof AntigravityQuotaSection>[0]['t'];
  assert.match(
    renderToStaticMarkup(createElement(AntigravityQuotaSection, { items: [], quotaUnsupported: true, t })),
    /暂不支持额度显示/,
  );
  const { exports: compactExports } = loadHookModule(
    new URL('../components/antigravity/AntigravityCompactQuotas.tsx', import.meta.url),
    { '../../styles/CompactView.module.css': { default: { quotaLabel: 'quota-label' } } },
  );
  assert.match(
    renderToStaticMarkup(createElement(compactExports.AntigravityCompactQuotas, { groups: [], quotaUnsupported: true, t })),
    /暂不支持额度/,
  );
});

test('quota failures keep the last successful time, including zero, without relabeling newer readings', () => {
  const failed = { ...account, quota: { ...quota, models: [{ ...quota.models[0], percentage: 0 }] },
    agy_quota_check: { ...timeout, fallback_succeeded: false } };
  const html = renderToStaticMarkup(createElement(I18nextProvider, { i18n },
    createElement(AntigravityQuotaStatusNotice, {
      account: failed, onMethods: () => {}, onDetails: () => {}, formatDate: time => String(time),
    }),
  ));
  assert.equal(html, '');
  assert.equal(quotaIssue(failed)?.key, 'accounts.agyQuota.timeout');
  assert.equal(previousQuotaTime(failed), 100);
  assert.equal(canSwitchQuotaMethod(failed), true);
  assert.equal(quotaRefreshFeedback(failed), 'common.codexUsage.refreshFailed');
  assert.equal(quotaRefreshFeedback({ ...failed, quota: undefined }), 'common.codexUsage.accountRefreshFailed');
  assert.equal(previousQuotaTime({ ...failed, quota: undefined }), undefined);
  assert.equal(previousQuotaTime({ ...failed, quota: { ...quota, last_updated: 300 } }), undefined);
  assert.equal(previousQuotaTime({ ...failed, agy_quota_check: { ...timeout, fallback_succeeded: true } }), undefined);
  assert.equal(previousQuotaTime({ ...failed, quota: { ...quota, quota_data_stale: true, quota_summary_updated_at: 50 } }), 50);
  assert.equal(renderAgyNotice({ ...failed, pending_oauth: true }), '');
});

test('only known legacy grants show a saved-account verification message', () => {
  const legacy = { ...account, token: { ...account.token, oauth_client_key: 'antigravity_enterprise' },
    agy_quota_check: { ...timeout, fallback_succeeded: false, error: { reason: 'VALIDATION_REQUIRED' } } };
  assert.equal(isLegacyLogin(legacy), true);
  assert.equal(isLegacyLogin(account), false);
  assert.equal(isLegacyLogin({ ...legacy, pending_oauth: true }), false);
  assert.equal(isLegacyLogin({ ...legacy, token: { ...legacy.token, granted_scopes: 'https://www.googleapis.com/auth/flexible-api' } }), false);
  assert.match(renderAgyNotice(legacy), /账号已保存.*需网页验证/);
});

test('healthy legacy accounts stay unmarked and direct quota keeps its reversible warning', () => {
  const legacy = { ...account, token: { ...account.token, oauth_client_key: 'antigravity_enterprise' }, quota };
  function notice(direct_quota: boolean) {
    return renderToStaticMarkup(createElement(I18nextProvider, { i18n },
      createElement(AntigravityQuotaStatusNotice, {
        account: { ...legacy, direct_quota }, onMethods: () => {}, onDetails: () => {},
      }),
    ));
  }
  assert.equal(notice(false), '');
  assert.match(notice(true), /Token 直查（风险）/);
  assert.doesNotMatch(notice(true), /旧版授权/);
});


test('a temporary failure leaves the saved quota usable and hides card actions, including with no history', () => {
  for (const reason of ['ANTIGRAVITY_QUOTA_CLI_FAILED', 'ANTIGRAVITY_QUOTA_CLI_TIMEOUT',
    'ANTIGRAVITY_QUOTA_CLI_INVALID_RESPONSE', 'ANTIGRAVITY_QUOTA_CLI_IO', 'HTTP 503', 'network error', 'unknown']) {
    for (const history of [quota, undefined]) {
      const failed = {
        ...account, quota: history, quota_error: { reason, message: reason, timestamp: 200 },
        agy_quota_check: { ...timeout, error: { reason }, fallback_succeeded: false },
      };
      assert.equal(quotaIssue(failed)?.kind, 'temporary');
      assert.equal(renderAgyNotice(failed), '');
      assert.equal(getAntigravityQuotaRefreshError(failed)?.reason, reason);
      assert.equal(isAccountNeedsReauth(failed), false);
      assert.equal(canSwitchQuotaMethod(failed), true);
      assert.equal(previousQuotaTime(failed), history?.last_updated);
    }
  }
});

test('explicit account and CLI errors stay visible when older quota is available', () => {
  for (const reason of ['invalid_grant', 'ANTIGRAVITY_QUOTA_AUTH_REQUIRED', 'SUBSCRIPTION_REQUIRED',
    'VALIDATION_REQUIRED', 'TOS_VIOLATION', 'PERMISSION_DENIED', 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE',
    'ANTIGRAVITY_QUOTA_CLI_IDENTITY_MISMATCH', 'ANTIGRAVITY_QUOTA_CLI_REQUIRED', 'ANTIGRAVITY_QUOTA_CLI_OUTDATED']) {
    const failed = { ...account, agy_quota_check: { ...timeout, error: { reason }, fallback_succeeded: false } };
    const kind = /CLI_(REQUIRED|OUTDATED|IDENTITY_MISMATCH)$/.test(reason) ? 'environment' : 'account';
    assert.equal(classifyQuotaFailure(new Error('Account error: ' + reason)).kind, kind);
    assert.equal(quotaIssue(failed)?.kind, kind);
    assert.match(renderAgyNotice(failed), /<button/);
  }
});
