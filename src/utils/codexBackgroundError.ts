import type { TFunction } from 'i18next';
import { chatGptPlanErrorKey } from '../services/chatgptPlanService';

/** Preserve ordinary diagnostics; official credential errors use shared translations. */
export function codexBackgroundError(error: unknown, t: TFunction): string {
  const message = error instanceof Error ? error.message : String(error);
  const decode = /^CODEX_WAKEUP_RESPONSE_DECODE \(HTTP (\d{3})\)$/.exec(message);
  if (decode) return t('codex.wakeup.responseDecodeFailed', { status: decode[1] });
  return /^CHATGPT_PLAN_[A-Z_]+$/.test(message) ? t(chatGptPlanErrorKey(message)) : message;
}
