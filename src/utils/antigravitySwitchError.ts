import { agyRenewalDetail } from './antigravityCliError';
import type { TFunction } from 'i18next';

export class AntigravityPostSwitchLaunchError extends Error {}

export function formatAntigravitySwitchError(t: TFunction, error: unknown): string {
  const raw = String(error).replace(/^Error:\s*/, '').replace(/^Account error:\s*/, '').trim();
  const detail = agyRenewalDetail(raw);
  if (detail) return detail;
  if (raw === 'ANTIGRAVITY_INSUFFICIENT_SCOPE' || raw.startsWith('error_code=insufficient_scope:')) return t('messages.antigravityInsufficientScope');
  if (raw.startsWith('error_code=access_denied:')) return t('common.shared.oauth.denied');
  if (/^error_code=(unauthorized_client|invalid_client):/.test(raw)) return raw.split(':')[0].slice('error_code='.length);
  if (raw === 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE') return t('accounts.oauth.diagnostic.region');
  if (raw === 'ANTIGRAVITY_OAUTH_MODE_MISMATCH') return t('accounts.oauth.diagnostic.mode');
  if (raw === 'ANTIGRAVITY_OAUTH_ACCESS_INVALID') return t('accounts.oauth.diagnostic.access');
  if (raw === 'ANTIGRAVITY_OAUTH_STATUS_UNKNOWN') return t('accounts.oauth.diagnostic.identity');
  if (raw === 'ANTIGRAVITY_QUOTA_AUTH_REQUIRED' || raw === 'invalid_grant' || raw === 'invalid_token') return t('messages.antigravityUnifiedLoginUnavailable');
  if (raw === 'ANTIGRAVITY_OAUTH_CODE_REJECTED') return t('common.shared.oauth.codeRejected');
  if (raw === 'ANTIGRAVITY_OAUTH_TIMEOUT') return t('common.shared.oauth.sessionTimeout');
  if (raw === 'ANTIGRAVITY_OAUTH_DENIED') return t('common.shared.oauth.denied');
  if (raw === 'ANTIGRAVITY_OAUTH_NETWORK') return t('common.shared.oauth.exchangeNetwork');
  if (/^(?:AGY_ERROR:\s*)?token exchange failed due to a network error\b/i.test(raw)) {
    return [t('common.shared.oauth.exchangeNetwork'), raw].join('\n');
  }
  if (/^(?:AGY_ERROR:\s*)?login cancel(?:l)?ed: no input was entered\b/i.test(raw)) {
    return [t('common.shared.oauth.emptyCode'), raw].join('\n');
  }
  if (raw === 'ANTIGRAVITY_OAUTH_FAILED') return t('common.shared.oauth.retryLogin');
  if (raw === 'ANTIGRAVITY_ACCOUNT_USED_BY_MAIN_INSTANCE') return t('accounts.desktopInstanceUsage.mainConflict');
  if (raw === 'ANTIGRAVITY_ACCOUNT_USED_BY_NAMED_INSTANCE') return t('accounts.desktopInstanceUsage.namedConflict');
  if (raw === 'ANTIGRAVITY_PROXY_RESTART_REQUIRED') return t('antigravity.proxy.restartHint');
  if (raw === 'ANTIGRAVITY_PROXY_LEGACY_MIGRATE') return t('antigravity.proxy.legacyMigrate');
  if (raw === 'ANTIGRAVITY_PROXY_ENTRY_UNAVAILABLE') return t('antigravity.proxy.entryUnavailable');
  if (/^ANTIGRAVITY_PROXY_(STORAGE|ACCOUNT_MISSING|TIMEOUT|BUSY|STALE|CLIENT_FAILED)$/.test(raw)) return t('codex.proxy.unified.errorFailed');
  if (raw === 'ANTIGRAVITY_SWITCH_BUSY') return t('messages.antigravitySwitchBusy');
  if (raw === 'ANTIGRAVITY_RENEWAL_FAILED' || raw.includes('[transient_transport]')) return t('messages.antigravityRenewalFailed');
  if (raw === 'ANTIGRAVITY_SWITCH_PREPARATION_TIMEOUT') return t('messages.antigravitySwitchPrepareTimeout');
  if (raw.endsWith('ANTIGRAVITY_CLI_PROBE_TIMEOUT')) return t('accounts.oauth.cliProbeTimeout');
  if (raw.endsWith('ANTIGRAVITY_CLI_PROBE_INVALID_VERSION')) return t('accounts.oauth.cliProbeInvalidVersion');
  if (/ANTIGRAVITY_CLI_PROBE_(FAILED|IO)$/.test(raw)) return t('accounts.oauth.cliProbeFailed');
  if (raw.endsWith('ANTIGRAVITY_UNIFIED_CLI_REQUIRED') || raw === 'ANTIGRAVITY_QUOTA_CLI_REQUIRED') return t('accounts.oauth.unifiedCliRequired');
  if (raw.endsWith('ANTIGRAVITY_UNIFIED_CLI_OUTDATED') || raw === 'ANTIGRAVITY_QUOTA_CLI_OUTDATED') return t('accounts.oauth.unifiedCliOutdated');
  if (raw === 'ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH') return t('common.shared.oauth.reauthorizationAccountMismatch');
  if (raw === 'ANTIGRAVITY_DESKTOP_OUTDATED') return t('accounts.oauth.updateClient', { client: 'Antigravity', version: '2.42.0' });
  if (raw === 'ANTIGRAVITY_IDE_OUTDATED') return t('accounts.oauth.updateClient', { client: 'Antigravity IDE', version: '2.7.0' });
  if (raw === 'ANTIGRAVITY_VERSION_UNKNOWN') return t('accounts.oauth.versionUnknown');
  if (raw === 'ANTIGRAVITY_UNIFIED_LOGIN_REQUIRED' || raw.endsWith('ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE')) return t('messages.antigravityUnifiedLoginUnavailable');
  if (raw === 'ANTIGRAVITY_WINDOWS_CREDENTIAL_STORE_CAPACITY') return t('messages.antigravityWindowsCredentialStoreCapacity');
  if (raw === 'ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE') return t('messages.antigravityWindowsCredentialTooLarge');
  if (raw === 'ANTIGRAVITY_IDE_INITIALIZATION_REQUIRED') return t('antigravityLaunch.initializeHint');
  if (raw === 'ANTIGRAVITY_CLI_INCOMPATIBLE') return t('antigravityLaunch.isolatedVersion');
  if (raw === 'ANTIGRAVITY_CLI_PROFILE_FAILED') return t('antigravityLaunch.isolatedFailed');
  if (raw === 'ANTIGRAVITY_CLI_NOT_FOUND') return t('antigravityLaunch.cliMissing');
  if (raw === 'ANTIGRAVITY_ACP_REAUTHORIZE') return t('antigravityLaunch.standaloneAcpReauthorize');
  if (raw === 'ANTIGRAVITY_ACP_ACCOUNT_CHANGED') return t('antigravityLaunch.standaloneAcpAccountChanged');
  if (raw === 'ANTIGRAVITY_ACP_RELATIVE_HOME') return t('antigravityLaunch.standaloneAcpRelativeHome');
  if (raw === 'ANTIGRAVITY_T3CODE_NOT_FOUND') return t('antigravityLaunch.t3CodeNotFound');
  const googleOAuth = /^ANTIGRAVITY_OAUTH_GOOGLE_ERROR:\s*([\s\S]*)$/.exec(raw);
  if (googleOAuth) return t('accounts.oauth.googleCallbackError', { error: googleOAuth[1] });
  const terminal = /^ANTIGRAVITY_CLI_(SWITCHED_)?TERMINAL_FAILED:\s*([\s\S]*)$/.exec(raw);
  if (terminal) return t(terminal[1] ? 'antigravityLaunch.switchedTerminalFailed' : 'antigravityLaunch.terminalFailed', { error: terminal[2] });
  const partial = /^ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED:\s*([\s\S]*)$/.exec(raw);
  if (partial) return t('messages.antigravitySwitchStateSaveFailed', { error: partial[1] });
  return error instanceof AntigravityPostSwitchLaunchError ? error.message : String(error);
}
