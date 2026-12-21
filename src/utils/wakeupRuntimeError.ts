const OFFICIAL_LS_UNAVAILABLE_PREFIX = 'WAKEUP_OFFICIAL_LS_UNAVAILABLE:';
const ACP_MODEL_UNAVAILABLE_PREFIX = 'WAKEUP_ACP_MODEL_UNAVAILABLE:';
const WAKEUP_ERROR_JSON_PREFIX = 'AG_WAKEUP_ERROR_JSON:';
const ACP_ERRORS: Readonly<Record<string, string>> = {
  WAKEUP_ACP_CLI_UNAVAILABLE: 'wakeup.errorUi.acpCliUnavailable',
  WAKEUP_ACP_PROBE_TIMEOUT: 'wakeup.errorUi.acpProbeTimeout',
  WAKEUP_ACP_AUTH_REQUIRED: 'wakeup.errorUi.acpAuthRequired',
  WAKEUP_ACP_TIMEOUT: 'wakeup.errorUi.acpTimeout',
  WAKEUP_ACP_INTERACTIVE: 'wakeup.errorUi.acpInteractive',
  WAKEUP_ACP_PROCESS_FAILED: 'wakeup.errorUi.acpProcessFailed',
  WAKEUP_ACP_NO_REPLY: 'wakeup.format.noReply',
};

export interface WakeupStructuredErrorPayload {
  version?: number;
  kind?: 'auth_required' | 'verification_required' | 'tos_violation' | 'quota' | 'temporary' | 'generic';
  message?: string;
  errorCode?: number | null;
  validationUrl?: string | null;
  appealUrl?: string | null;
  trajectoryId?: string | null;
  errorMessageJson?: string | null;
  stepJson?: string | null;
}

export function parseWakeupStructuredError(message?: string | null): WakeupStructuredErrorPayload | null {
  if (!message?.startsWith(WAKEUP_ERROR_JSON_PREFIX)) return null;
  try {
    const parsed = JSON.parse(message.slice(WAKEUP_ERROR_JSON_PREFIX.length)) as WakeupStructuredErrorPayload;
    return parsed && typeof parsed === 'object' ? parsed : null;
  } catch {
    return null;
  }
}

export function getWakeupErrorDisplayText(message?: string | null): string {
  const payload = parseWakeupStructuredError(message);
  return payload ? payload.message?.trim() || '' : message || '';
}

export function formatWakeupRuntimeError(
  message: string,
  t: (key: string, options?: Record<string, unknown>) => string,
): string {
  if (message === 'WAKEUP_DIRECT_NO_REPLY') return t('wakeup.format.noReply');
  if (Object.prototype.hasOwnProperty.call(ACP_ERRORS, message)) return t(ACP_ERRORS[message]);
  if (message.startsWith(ACP_MODEL_UNAVAILABLE_PREFIX)) {
    return t('wakeup.errorUi.acpModelUnavailable', { model: message.slice(ACP_MODEL_UNAVAILABLE_PREFIX.length) });
  }
  if (!message.startsWith(OFFICIAL_LS_UNAVAILABLE_PREFIX)) return message;
  return t('wakeup.errorUi.officialLanguageServerUnavailable', {
    path: message.slice(OFFICIAL_LS_UNAVAILABLE_PREFIX.length),
  });
}
