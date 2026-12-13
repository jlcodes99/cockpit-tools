import { codexCountryErrorKey } from './codexProxyCountry';
import type { CodexSwitchAuthFailure } from './codexSwitchAuthFailure';
import { CODEX_API_SERVICE_BIND_ID, type InstanceProfile } from '../types/instance';
import type { PendingCodexSwitch } from '../services/codexInstanceService';

// An already activated API Service retries against its committed binding.
// Starting the same CLI instance directly still opens the command dialog.
export function shouldDispatchSwitchedCli(
  instance: Pick<InstanceProfile, 'launchMode'>,
  retry: { pendingSwitch?: PendingCodexSwitch; expectedSwitchBinding?: string },
): boolean {
  return retry.pendingSwitch?.launchMode === 'cli'
    || (retry.expectedSwitchBinding === CODEX_API_SERVICE_BIND_ID && instance.launchMode === 'cli');
}

/** Lifecycle failures are retryable setup errors, not requests to reauthorize. */
export function codexLaunchErrorKey(error: unknown): string | null {
  const code = String(error ?? '').replace(/^Error:\s*/, '');
  const countryKey = codexCountryErrorKey(error);
  if (countryKey) return countryKey;
  // Startup repair adds instance/path context around these safe error codes.
  // Both switch-and-start and instance launch use this shared presentation.
  if (/\bCODEX_SESSION_VISIBILITY_ROLLBACK_FAILED\b/.test(code)) {
    return 'codex.launchErrors.sessionRestoreFailed';
  }
  if (code === 'CODEX_SWITCH_BINDING_FAILED') return 'codex.launchErrors.bindingFailed';
  if (code === 'CODEX_PROCESS_SCAN_FAILED') return 'codex.launchErrors.processScanFailed';
  if (code === 'CODEX_PROXY_DOTENV_UNAVAILABLE') return 'codex.launchErrors.proxyEnvUnavailable';
  if (code === 'CODEX_PROXY_DOTENV_CHANGED') return 'codex.launchErrors.proxyEnvChanged';
  if (code === 'CODEX_PROXY_DOTENV_STOP_FAILED') return 'codex.launchErrors.proxyEnvStopFailed';
  if (code === 'PROXY_ENTRY_PORT_UNAVAILABLE' || code === 'PROXY_RUNTIME_NOT_READY') {
    return 'codex.launchErrors.proxyEntryFailed';
  }
  if (code === 'PROXY_RESOURCE_INVALID' || code === 'PROXY_RESOURCE_SELECTION_REQUIRED') {
    return 'codex.proxy.sourceUnavailable';
  }
  if (code === 'PROXY_INVALID_URL') return 'codex.proxy.invalidUrl';
  const launchProxyErrors: Record<string, string> = {
    PROXY_ENV_INVALID: 'codex.proxy.env.invalid',
    PROXY_ENV_CHANGED: 'codex.proxy.launch.envChanged',
    PROXY_ENV_STORAGE: 'codex.proxy.launch.envStorage',
    PROXY_ENV_UNSUPPORTED: 'codex.proxy.launch.envUnsupported',
    PROXY_LAUNCH_STOP_FAILED: 'codex.proxy.launch.stopFailed',
  };
  if (Object.prototype.hasOwnProperty.call(launchProxyErrors, code)) return launchProxyErrors[code];
  const clientProxyErrors: Record<string, string> = {
    CLIENT_PROXY_STORAGE: 'runtimeReadFailed',
    CLIENT_PROXY_INVALID_MODE: 'saveFailed',
    CLIENT_PROXY_TARGET_UNSUPPORTED: 'unsupportedAccount',
    CLIENT_PROXY_BOUND_OAUTH_MISSING: 'boundAccountUnavailable',
    CLIENT_PROXY_BOUND_PROXY_MISSING: 'boundProxyUnavailable',
    CLIENT_PROXY_STALE: 'sourceUnavailable',
    CLIENT_PROXY_FAILED: 'saveFailed',
    CLIENT_PROXY_TIMEOUT: 'operationTimeout',
  };
  if (Object.prototype.hasOwnProperty.call(clientProxyErrors, code)) {
    return `codex.proxy.${clientProxyErrors[code]}`;
  }
  return null;
}

export function codexLaunchCanEditProxy(error: unknown): boolean {
  const key = codexLaunchErrorKey(error);
  return Boolean(key && (
    key.startsWith('codex.proxy.country.')
    || key === 'codex.launchErrors.proxyEntryFailed'
    || key === 'codex.proxy.invalidUrl'
    || key === 'codex.proxy.sourceUnavailable'
    || key === 'codex.proxy.boundAccountUnavailable'
    || key === 'codex.proxy.boundProxyUnavailable'
    || key === 'codex.proxy.runtimeReadFailed'
  ));
}

export type CodexLaunchOperation = 'instance-launch' | 'switch-and-start';

export type CodexLaunchStepId =
  | 'checkInstance'
  | 'checkAccount'
  | 'checkOccupancy'
  | 'stopPrevious'
  | 'prepareCredentials'
  | 'writeProfile'
  | 'checkProxyCountry'
  | 'startClient';

export type CodexLaunchStepStatus =
  | 'pending'
  | 'running'
  | 'completed'
  | 'warning'
  | 'skipped'
  | 'error';

export interface CodexMappedLaunchProgress {
  type?: 'start' | 'complete' | 'cancelled' | 'error';
  instanceId: string;
  instanceName: string;
  isDefault: true;
  accountId: string;
  operation: 'switch-and-start';
  progress?: number;
  step?: CodexLaunchStepId;
  stepStatus?: CodexLaunchStepStatus;
  details: Record<string, unknown>;
  error?: string;
  authFailure?: CodexSwitchAuthFailure | null;
  canRetry?: boolean;
  source: 'switch-service';
}

const SWITCH_STEP_MAP: Record<string, CodexLaunchStepId> = {
  credentials: 'checkAccount',
  accessToken: 'checkAccount',
  refreshTokens: 'prepareCredentials',
  stopRuntime: 'stopPrevious',
  writeCredentials: 'writeProfile',
  syncSettings: 'writeProfile',
  checkProxyCountry: 'checkProxyCountry',
  startClient: 'startClient',
};

function normalizedSwitchDetails(
  step: string | undefined,
  details: Record<string, unknown>,
  accountId: string,
): Record<string, unknown> {
  const normalized: Record<string, unknown> = { ...details, accountId };
  if (step === 'accessToken') {
    normalized.accessTokenExpiresAt = details.expiresAt;
    normalized.accessTokenRefreshDue = details.refreshDue;
    delete normalized.expiresAt;
    delete normalized.refreshDue;
  } else if (step === 'refreshTokens') {
    normalized.refreshRequired = details.required;
    delete normalized.required;
  }
  return normalized;
}

export function mapCodexSwitchProgressToLaunch(
  payload: Record<string, unknown>,
): CodexMappedLaunchProgress | null {
  const accountId = typeof payload.accountId === 'string' ? payload.accountId : '';
  if (!accountId) return null;
  const switchStep = typeof payload.step === 'string' ? payload.step : undefined;
  const details =
    payload.details && typeof payload.details === 'object'
      ? (payload.details as Record<string, unknown>)
      : {};
  return {
    type:
      payload.type === 'start' || payload.type === 'complete' || payload.type === 'cancelled' || payload.type === 'error'
        ? payload.type
        : undefined,
    instanceId: '__default__',
    instanceName: '',
    isDefault: true,
    accountId,
    operation: 'switch-and-start',
    progress: typeof payload.progress === 'number' ? payload.progress : undefined,
    step: switchStep ? SWITCH_STEP_MAP[switchStep] : undefined,
    stepStatus:
      typeof payload.stepStatus === 'string'
        ? (payload.stepStatus as CodexLaunchStepStatus)
        : undefined,
    details: normalizedSwitchDetails(switchStep, details, accountId),
    error: typeof payload.error === 'string' ? payload.error : undefined,
    authFailure: (payload.authFailure as CodexSwitchAuthFailure | null | undefined) ?? null,
    canRetry: payload.canRetry === true,
    source: 'switch-service',
  };
}
