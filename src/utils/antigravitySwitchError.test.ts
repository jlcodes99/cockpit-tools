import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { AntigravityPostSwitchLaunchError, formatAntigravitySwitchError } from './antigravitySwitchError.ts';

test('a failed agy version check never recommends upgrading a current CLI', () => {
  const t = ((key: string) => key) as TFunction;
  for (const [code, key] of [
    ['ANTIGRAVITY_CLI_PROBE_TIMEOUT', 'cliProbeTimeout'],
    ['ANTIGRAVITY_CLI_PROBE_FAILED', 'cliProbeFailed'],
    ['ANTIGRAVITY_CLI_PROBE_INVALID_VERSION', 'cliProbeFailed'],
    ['ANTIGRAVITY_UNIFIED_CLI_OUTDATED', 'unifiedCliOutdated'],
    ['ANTIGRAVITY_UNIFIED_CLI_REQUIRED', 'unifiedCliRequired'],
  ]) {
    assert.equal(formatAntigravitySwitchError(t, code), `accounts.oauth.${key}`);
    assert.equal(formatAntigravitySwitchError(t, new Error(`Token: ${code}`)), `accounts.oauth.${key}`);
  }
});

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
  const restartNotice = 'Account switched. Close and reopen the Antigravity desktop app to apply the change.';
  assert.equal(formatAntigravitySwitchError(t, new AntigravityPostSwitchLaunchError(restartNotice)), restartNotice);
});
