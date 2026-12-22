import { useTranslation } from 'react-i18next';

type Limits = [number, number];

export function CodexSwitchThresholds({ value, disabled, onChange }: {
  value?: Limits;
  disabled: boolean;
  onChange: (value?: Limits) => void;
}) {
  const { t } = useTranslation();
  return <div className="codex-switch-override">
    <div className="codex-switch-buttons">
      <strong>{t('codex.switchOrder.limits')}</strong>
      <button className={`btn btn-sm ${!value ? 'btn-primary' : 'btn-secondary'}`} type="button"
        disabled={disabled} aria-pressed={!value} onClick={() => onChange(undefined)}>
        {t('codex.switchOrder.global')}
      </button>
      <button className={`btn btn-sm ${value ? 'btn-primary' : 'btn-secondary'}`} type="button"
        disabled={disabled} aria-pressed={!!value} onClick={() => onChange(value ?? [20, 20])}>
        {t('quickSettings.customInput')}
      </button>
    </div>
    {value && <>
      <div className="codex-switch-inputs">
        {(['shortCycle', 'weekly'] as const).map((key, i) => (
          <label key={key}>{t('codex.thresholds.' + key)} (%)
            <input className="codex-account-note-input" type="number" min={0} max={100}
              disabled={disabled} value={value[i]} onFocus={event => event.currentTarget.select()}
              onChange={event => {
                const next: Limits = [...value];
                next[i] = Math.max(0, Math.min(100, Math.trunc(Number(event.currentTarget.value))));
                onChange(next);
              }} />
          </label>
        ))}
      </div>
      <p>{t('codex.switchOrder.limitHint')}</p>
    </>}
  </div>;
}
