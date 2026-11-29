const OFFICIAL_LS_UNAVAILABLE_PREFIX = 'WAKEUP_OFFICIAL_LS_UNAVAILABLE:';
const ACP_MODEL_UNAVAILABLE_PREFIX = 'WAKEUP_ACP_MODEL_UNAVAILABLE:';
const ACP_ERRORS: Readonly<Record<string, string>> = {
  WAKEUP_ACP_CLI_UNAVAILABLE: 'wakeup.errorUi.acpCliUnavailable',
  WAKEUP_ACP_AUTH_REQUIRED: 'wakeup.errorUi.acpAuthRequired',
  WAKEUP_ACP_TIMEOUT: 'wakeup.errorUi.acpTimeout',
  WAKEUP_ACP_INTERACTIVE: 'wakeup.errorUi.acpInteractive',
  WAKEUP_ACP_PROCESS_FAILED: 'wakeup.errorUi.acpProcessFailed',
  WAKEUP_ACP_NO_REPLY: 'wakeup.format.noReply',
};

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
