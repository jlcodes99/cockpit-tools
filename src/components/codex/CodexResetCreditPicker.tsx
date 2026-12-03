import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import type { CodexResetCreditConfirmation } from '../../types/codex';
import './CodexResetCreditPicker.css';

interface CodexResetCreditPickerProps {
  confirmation: CodexResetCreditConfirmation;
  selectedId: string;
  disabled: boolean;
  formatTime: (timestamp?: number) => string;
  onSelect: (id: string) => void;
}

function formatExpiry(
  card: { expires_at?: number | null } | null | undefined,
  formatTime: CodexResetCreditPickerProps['formatTime'],
  t: TFunction,
) {
  return card && card.expires_at == null
    ? t('codex.quota.resetCreditNoExpiry')
    : formatTime(card?.expires_at ?? undefined);
}

export function CodexResetCreditTarget({ confirmation, selectedId, formatTime }:
  Pick<CodexResetCreditPickerProps, 'confirmation' | 'selectedId' | 'formatTime'>) {
  const { t } = useTranslation();
  if (!confirmation.credit_ids.includes(selectedId)) return null;

  const credit = confirmation.retry ? confirmation.confirmed_card
    : confirmation.snapshot?.credits.find((card) => card.id === selectedId);
  const expiry = formatExpiry(credit, formatTime, t);
  const label = `${t('codex.quota.resetCreditSelectedCard')} · ${expiry}`;
  return (
    <div className="codex-reset-credit-picker-target codex-reset-credit-picker-info" aria-live="polite">
      <strong title={label}>{label}</strong>
      <span title={selectedId}>{selectedId}</span>
    </div>
  );
}

export function CodexResetCreditPicker({ confirmation, selectedId, disabled, formatTime, onSelect }: CodexResetCreditPickerProps) {
  const { t } = useTranslation();
  const groupName = useId();

  if (confirmation.credit_ids.length === 0) {
    return <div className="codex-reset-credit-confirm-empty">{t('codex.quota.resetCreditNoCredits')}</div>;
  }

  const details = new Map(confirmation.snapshot?.credits.map((credit) => [credit.id, credit]));
  return (
    <fieldset className="codex-reset-credit-picker" disabled={disabled}>
      <legend>{t('codex.quota.resetCreditChooseCard')}</legend>
      {confirmation.retry && (
        <div className="codex-reset-credit-picker-note">{t('codex.quota.resetCreditRetryCard')}</div>
      )}
      {confirmation.credit_ids.map((id) => {
        const credit = confirmation.retry ? confirmation.confirmed_card : details.get(id);
        const expiry = `${t('codex.quota.resetCreditExpiresAt')} · ${formatExpiry(credit, formatTime, t)}`;
        return (
          <label className="codex-reset-credit-picker-option" key={id}>
            <input type="radio" name={groupName} checked={id === selectedId} onChange={() => onSelect(id)} />
            <span className="codex-reset-credit-picker-info">
              <strong title={expiry}>{expiry}</strong>
              <span title={id}>{id}</span>
            </span>
          </label>
        );
      })}
    </fieldset>
  );
}
