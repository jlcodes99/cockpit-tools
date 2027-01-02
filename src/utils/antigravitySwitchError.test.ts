import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { AntigravityPostSwitchLaunchError, formatAntigravitySwitchError } from './antigravitySwitchError.ts';

test('desktop switch errors use localized keys while path recovery remains intact', () => {
  const t = ((key: string, options?: { error: string }) => `localized:${key}${options ? ':' + options.error : ''}`) as TFunction;
  assert.equal(formatAntigravitySwitchError(t, new Error('ANTIGRAVITY_SWITCH_BUSY')), 'localized:messages.antigravitySwitchBusy');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_ACCOUNT_USED_BY_MAIN_INSTANCE'), 'localized:accounts.desktopInstanceUsage.mainConflict');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_ACCOUNT_USED_BY_NAMED_INSTANCE'), 'localized:accounts.desktopInstanceUsage.namedConflict');
  assert.equal(formatAntigravitySwitchError(t, '[transient_transport] agy usage'), 'localized:messages.antigravityRenewalFailed');
  assert.equal(formatAntigravitySwitchError(t, 'error_code=invalid_grant: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE'), 'localized:messages.antigravityUnifiedLoginUnavailable');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_SWITCH_PREPARATION_TIMEOUT'), 'localized:messages.antigravitySwitchPrepareTimeout');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_PROXY_RESTART_REQUIRED'), 'localized:antigravity.proxy.restartHint');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_PROXY_STORAGE'), 'localized:codex.proxy.unified.errorFailed');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_PROXY_ENTRY_UNAVAILABLE'), 'localized:antigravity.proxy.entryUnavailable');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_PROXY_CLIENT_FAILED'), 'localized:codex.proxy.unified.errorFailed');
  assert.equal(formatAntigravitySwitchError(t, 'APP_PATH_NOT_FOUND:antigravity'), 'APP_PATH_NOT_FOUND:antigravity');
  assert.equal(formatAntigravitySwitchError(t, 'provider failed'), 'provider failed');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE'), 'localized:messages.antigravityUnifiedLoginUnavailable');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_WINDOWS_CREDENTIAL_STORE_CAPACITY'), 'localized:messages.antigravityWindowsCredentialStoreCapacity');
  assert.equal(formatAntigravitySwitchError(t, new Error('ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE')), 'localized:messages.antigravityWindowsCredentialTooLarge');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED: disk full'), 'localized:messages.antigravitySwitchStateSaveFailed:disk full');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_CLI_NOT_FOUND'), 'localized:antigravityLaunch.cliMissing');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_CLI_SWITCHED_TERMINAL_FAILED: permission denied'), 'localized:antigravityLaunch.switchedTerminalFailed:permission denied');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_T3CODE_NOT_FOUND'), 'localized:antigravityLaunch.t3CodeNotFound');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_UNIFIED_CLI_REQUIRED'), 'localized:accounts.oauth.unifiedCliRequired');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_UNIFIED_CLI_OUTDATED'), 'localized:accounts.oauth.unifiedCliOutdated');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_OAUTH_GOOGLE_ERROR:admin_policy_enforced'), 'localized:accounts.oauth.googleCallbackError:admin_policy_enforced');
  const restartNotice = 'Account switched. Close and reopen the Antigravity desktop app to apply the change.';
  assert.equal(formatAntigravitySwitchError(t, new AntigravityPostSwitchLaunchError(restartNotice)), restartNotice);
});

test('first login distinguishes the grant, access token, identity and region failures', () => {
  const t = ((key: string) => key) as TFunction;
  for (const [code, key] of [
    ['ANTIGRAVITY_OAUTH_MODE_MISMATCH', 'mode'],
    ['ANTIGRAVITY_OAUTH_ACCESS_INVALID', 'access'],
    ['ANTIGRAVITY_OAUTH_STATUS_UNKNOWN', 'identity'],
    ['ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE', 'region'],
  ]) {
    assert.equal(formatAntigravitySwitchError(t, new Error(code)), 'accounts.oauth.diagnostic.' + key);
  }
});

test('agy exchange transport and input errors retain diagnostics without blaming the account', () => {
  const t = ((key: string) => key) as TFunction;
  for (const reason of ['EOF', 'net/http: TLS handshake timeout']) {
    const detail = 'token exchange failed due to a network error (check firewall/proxy settings): Post "[REDACTED]": ' + reason;
    assert.equal(formatAntigravitySwitchError(t, 'Error: ' + detail), 'common.shared.oauth.exchangeNetwork\n' + detail);
  }
  const noInput = 'login cancelled: no input was entered';
  assert.equal(formatAntigravitySwitchError(t, noInput), 'common.shared.oauth.emptyCode\n' + noInput);
});
