import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexLocalAccessQuotaFloors } from '../../types/codexLocalAccess';

interface Props {
  value?: CodexLocalAccessQuotaFloors;
  disabled?: boolean;
  onSave: (value: CodexLocalAccessQuotaFloors) => Promise<void>;
}

const windows = [
  ['hourlyPercent', 'codex.quota.hourly'],
  ['weeklyPercent', 'codex.quota.weekly'],
] as const;

export function CodexPoolQuotaFloor({ value, disabled, onSave }: Props) {
  const { t } = useTranslation();
  const name = t('codex.apiService.routing.accountQuotaFloor');
  const hintId = useId();
  const details = useRef<HTMLDetailsElement>(null);
  const hourly = value?.hourlyPercent ?? null;
  const weekly = value?.weeklyPercent ?? null;
  const [draft, setDraft] = useState({ hourlyPercent: String(hourly ?? ''), weeklyPercent: String(weekly ?? '') });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    setDraft({ hourlyPercent: String(hourly ?? ''), weeklyPercent: String(weekly ?? '') });
  }, [hourly, weekly]);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (windows.some(([field]) => {
      const input = draft[field].trim();
      return input !== '' && (!/^\d+$/.test(input) || Number(input) < 1 || Number(input) > 100);
    })) {
      setError(t('codex.apiService.routing.accountQuotaFloorInvalid'));
      return;
    }
    if (disabled || saving) return;
    setSaving(true);
    setError('');
    try {
      await onSave({
        hourlyPercent: draft.hourlyPercent.trim() ? Number(draft.hourlyPercent) : null,
        weeklyPercent: draft.weeklyPercent.trim() ? Number(draft.weeklyPercent) : null,
      });
      if (details.current) details.current.open = false;
    } catch {
      setError(t('codex.apiService.routing.accountQuotaFloorSaveFailed'));
    } finally {
      setSaving(false);
    }
  }

  return (
    <details ref={details} className="codex-pool-quota-floor">
      <summary>{name}{windows.map(([field, label]) => value?.[field] != null ? ` · ${t(label)} ${value[field]}%` : '')}</summary>
      <form onSubmit={(event) => void submit(event)}>
        <p id={hintId}>{t('codex.apiService.routing.accountQuotaFloorHint')}</p>
        <div className="codex-pool-quota-windows">
          {windows.map(([field, label]) => <label key={field}>
            <span>{t(label)}</span>
            <input type="text" inputMode="numeric" value={draft[field]} aria-describedby={hintId}
              onChange={(event) => { setDraft({ ...draft, [field]: event.target.value }); setError(''); }} disabled={disabled || saving} />
            <span aria-hidden="true">%</span>
          </label>)}
          <button type="submit" className="btn btn-secondary btn-sm" disabled={disabled || saving}>
            {t(saving ? 'common.saving' : 'common.save')}
          </button>
        </div>
        {error && <p role="alert">{error}</p>}
      </form>
    </details>
  );
}
