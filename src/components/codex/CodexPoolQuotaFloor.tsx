import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexLocalAccessQuotaFloors } from '../../types/codexLocalAccess';
import {
  formatQuotaFloorWindows,
  normalizeQuotaFloor,
  parseQuotaFloorDraft,
} from '../../utils/codexQuotaFloor';

interface InheritedFloor {
  source: 'pool' | 'default';
  floors: CodexLocalAccessQuotaFloors;
  poolLabel?: string;
}

interface Props {
  value?: CodexLocalAccessQuotaFloors | null;
  inherited?: InheritedFloor | null;
  mode?: 'account' | 'default';
  disabled?: boolean;
  onSave: (value: CodexLocalAccessQuotaFloors) => Promise<void>;
}

const windows = [
  ['hourlyPercent', 'codex.quota.hourly'],
  ['weeklyPercent', 'codex.quota.weekly'],
] as const;

export function CodexPoolQuotaFloor({
  value,
  inherited,
  mode = 'account',
  disabled,
  onSave,
}: Props) {
  const { t } = useTranslation();
  const isDefault = mode === 'default';
  const name = t(
    isDefault
      ? 'codex.apiService.routing.defaultAccountQuotaFloor'
      : 'codex.apiService.routing.accountQuotaFloor',
  );
  const hintId = useId();
  const details = useRef<HTMLDetailsElement>(null);
  const normalized = normalizeQuotaFloor(value);
  const hourly = normalized?.hourlyPercent ?? null;
  const weekly = normalized?.weeklyPercent ?? null;
  const [draft, setDraft] = useState({ hourlyPercent: String(hourly ?? ''), weeklyPercent: String(weekly ?? '') });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    setDraft({ hourlyPercent: String(hourly ?? ''), weeklyPercent: String(weekly ?? '') });
  }, [hourly, weekly]);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const parsed = parseQuotaFloorDraft(draft);
    if (!parsed.ok) {
      setError(t('codex.apiService.routing.accountQuotaFloorInvalid'));
      return;
    }
    if (disabled || saving) return;
    setSaving(true);
    setError('');
    try {
      await onSave(parsed.value);
      if (details.current) details.current.open = false;
    } catch {
      setError(t('codex.apiService.routing.accountQuotaFloorSaveFailed'));
    } finally {
      setSaving(false);
    }
  }

  const windowLabels = {
    hourly: t('codex.quota.hourly'),
    weekly: t('codex.quota.weekly'),
  };
  const explicitText = formatQuotaFloorWindows(normalized, windowLabels);
  const inheritedText = !explicitText && !isDefault && inherited
    ? formatQuotaFloorWindows(inherited.floors, windowLabels)
    : '';
  let summarySuffix = '';
  if (explicitText) {
    summarySuffix = ` · ${explicitText}`;
  } else if (inheritedText && inherited) {
    const prefix = inherited.source === 'pool'
      ? t('codex.apiService.routing.accountQuotaFloorPoolPrefix')
      : t('codex.apiService.routing.accountQuotaFloorDefaultPrefix');
    summarySuffix = ` · ${prefix} ${inheritedText}`;
  } else {
    summarySuffix = ` · ${t('codex.apiService.routing.accountQuotaFloorUnset')}`;
  }

  const hintKey = isDefault
    ? 'codex.apiService.routing.defaultAccountQuotaFloorHint'
    : inheritedText
      ? 'codex.apiService.routing.accountQuotaFloorHintWithDefault'
      : 'codex.apiService.routing.accountQuotaFloorHint';

  return (
    <details
      ref={details}
      className={
        isDefault
          ? 'codex-pool-quota-floor codex-pool-default-quota-floor'
          : 'codex-pool-quota-floor'
      }
    >
      <summary>{name}{summarySuffix}</summary>
      <form onSubmit={(event) => void submit(event)}>
        <p id={hintId}>{t(hintKey)}</p>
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
