import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { SingleSelectDropdown } from '../SingleSelectDropdown';

type Speed = 'standard' | 'fast' | 'ultrafast';

export function CodexPoolMemberSpeed({ value, disabled, onSave }: {
  value?: Speed;
  disabled?: boolean;
  onSave: (value: Speed | null) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState(false);
  const label = t('codex.apiService.routing.memberSpeed');
  const speeds = ['standard', 'fast', 'ultrafast'] as const;

  async function save(next: string) {
    setSaving(true);
    setError(false);
    try {
      await onSave(speeds.find((speed) => speed === next) ?? null);
    } catch {
      setError(true);
    } finally {
      setSaving(false);
    }
  }

  return <div className="codex-pool-member-speed">
    <span title={t('codex.apiService.routing.memberSpeedHint')}>{label}</span>
    <SingleSelectDropdown variant="compact" ariaLabel={label} value={value ?? ''} disabled={disabled || saving}
      options={[{ value: '', label: t('codex.apiService.routing.memberSpeedInherit') },
        ...speeds.map((speed) => ({ value: speed, label: t(`codex.speed.${speed}`) }))]}
      onChange={(next) => void save(next)} />
    {error && <div role="alert">{t('codex.apiService.routing.memberSpeedSaveFailed')}</div>}
  </div>;
}
