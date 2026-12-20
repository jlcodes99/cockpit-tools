import type { TFunction } from 'i18next';

export class AntigravityPostSwitchLaunchError extends Error {}

export function formatAntigravitySwitchError(t: TFunction, error: unknown): string {
  const raw = String(error).replace(/^Error:\s*/, '').trim();
  if (raw === 'ANTIGRAVITY_ACCOUNT_USED_BY_MAIN_INSTANCE') return t('accounts.desktopInstanceUsage.mainConflict');
  if (raw === 'ANTIGRAVITY_ACCOUNT_USED_BY_NAMED_INSTANCE') return t('accounts.desktopInstanceUsage.namedConflict');
  if (raw === 'ANTIGRAVITY_PROXY_RESTART_REQUIRED') return t('antigravity.proxy.restartHint');
  if (raw === 'ANTIGRAVITY_PROXY_LEGACY_MIGRATE') return t('antigravity.proxy.legacyMigrate');
  if (raw === 'ANTIGRAVITY_PROXY_ENTRY_UNAVAILABLE') return t('antigravity.proxy.entryUnavailable');
  if (/^ANTIGRAVITY_PROXY_(STORAGE|ACCOUNT_MISSING|TIMEOUT|BUSY|STALE|CLIENT_FAILED)$/.test(raw)) return t('codex.proxy.unified.errorFailed');
  if (raw === 'ANTIGRAVITY_SWITCH_BUSY') return t('messages.antigravitySwitchBusy');
  if (raw === 'ANTIGRAVITY_SWITCH_PREPARATION_TIMEOUT') return t('messages.antigravitySwitchPrepareTimeout');
  if (raw === 'ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE') return t('messages.antigravityUnifiedLoginUnavailable');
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
  if (raw === 'ANTIGRAVITY_UNIFIED_CLI_REQUIRED') return t('accounts.oauth.unifiedCliRequired');
  if (raw === 'ANTIGRAVITY_UNIFIED_CLI_OUTDATED') return t('accounts.oauth.unifiedCliOutdated');
  const googleOAuth = /^ANTIGRAVITY_OAUTH_GOOGLE_ERROR:\s*([\s\S]*)$/.exec(raw);
  if (googleOAuth) return t('accounts.oauth.googleCallbackError', { error: googleOAuth[1] });
  const terminal = /^ANTIGRAVITY_CLI_(SWITCHED_)?TERMINAL_FAILED:\s*([\s\S]*)$/.exec(raw);
  if (terminal) return t(terminal[1] ? 'antigravityLaunch.switchedTerminalFailed' : 'antigravityLaunch.terminalFailed', { error: terminal[2] });
  const partial = /^ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED:\s*([\s\S]*)$/.exec(raw);
  if (partial) return t('messages.antigravitySwitchStateSaveFailed', { error: partial[1] });
  return error instanceof AntigravityPostSwitchLaunchError ? error.message : String(error);
}
