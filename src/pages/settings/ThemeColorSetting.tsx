import { Check } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import './SettingsThemePicker.css';

type ChoiceProps = { value: string; onChange: (value: string) => void };

// The samples use the same palette selectors as the window. The system sample
// shows both possible appearances without changing the user's current theme.
export function ThemeSample({ mode, pack }: { mode?: 'light' | 'dark'; pack?: string }) {
  return (
    <svg className="settings-theme-sample" viewBox="0 0 204 96" aria-hidden="true"
      data-theme-preview={mode ? '' : undefined} data-theme={mode} data-theme-color={pack} fill="var(--text-primary)">
      {mode && <rect width="204" height="96" fill="var(--settings-paper)" />}
      <path d="M0 0h46v96H0z" fill={mode ? "var(--settings-sample-rail)" : "var(--ws-rail)"} />
      <circle cx="12" cy="13" r="3.5" fill="var(--primary)" />
      <rect x="19" y="11" width="18" height="4" rx="2" opacity=".7" />
      <rect x="6" y="24" width="34" height="10" rx="3" fill="var(--primary)" opacity=".18" />
      <path d="M12 29h20" stroke="var(--primary)" strokeWidth="3" strokeLinecap="round" />
      <path d="M12 42h18m-18 12h22m-22 12h15m-15 17h19" stroke="currentColor" strokeWidth="3" strokeLinecap="round" opacity=".24" />
      <rect x="57" y="11" width="34" height="5" rx="2.5" />
      <rect x="169" y="10" width="24" height="7" rx="3.5" fill="var(--primary)" />
      <rect x="57" y="25" width="136" height="42" rx="5" fill="var(--settings-sample-panel)" />
      <path d="M67 39h28m-28 8h19" stroke="var(--settings-sample-ink)" strokeWidth="3" strokeLinecap="round" opacity=".9" />
      <path d="M67 56h14" stroke="var(--accent)" strokeWidth="3" strokeLinecap="round" />
      {[128, 165].map((x, i) => (
        <g key={x} fill="none" strokeWidth="3.6" strokeLinecap="round" transform={`translate(${x} 45)`}>
          <path d="M-9 8A12 12 0 1 1 9 8" stroke="var(--settings-sample-ink)" opacity=".22" />
          <path d="M-9 8A12 12 0 1 1 9 8" stroke={i ? 'var(--primary)' : 'var(--accent)'} strokeDasharray={i ? '40 60' : '48 60'} />
        </g>
      ))}
      <path d="M60 78h37m13 0h29m13 0h31m-123 8h24m26 0h16m26 0h23" stroke="currentColor" strokeWidth="3.5" strokeLinecap="round" opacity=".22" />
    </svg>
  );
}

export function ThemeSetting({ value, onChange, pack }: ChoiceProps & { pack: string }) {
  const { t } = useTranslation();
  const modes = [
    ['light', t('settings.general.themeLight')],
    ['dark', t('settings.general.themeDark')],
    ['system', t('settings.general.themeSystem')],
  ] as const;
  return (
    <div className="settings-theme-modes" role="radiogroup" aria-label={t('settings.general.theme')}
      data-workspace-field="settings.general.theme">
      {modes.map(([mode, label]) => (
        <label key={mode} className="settings-theme-choice">
          <input type="radio" name="settings-theme" value={mode} checked={value === mode}
            onChange={() => onChange(mode)} />
          <span className="settings-theme-window">
            {mode !== 'dark' && <ThemeSample mode="light" pack={pack} />}
            {mode !== 'light' && <ThemeSample mode="dark" pack={pack} />}
          </span>
          <span className="settings-theme-caption">
            {value === mode && <Check size={14} strokeWidth={2.5} aria-hidden />}{label}
          </span>
        </label>
      ))}
    </div>
  );
}

const packs = [
  ['default', 'Default'], ['nord', 'Nord'], ['tokyo-night', 'TokyoNight'],
  ['catppuccin', 'Catppuccin'], ['gruvbox', 'Gruvbox'],
  ['everforest', 'Everforest'], ['oled', 'Oled'],
] as const;

export function ThemeColorSetting({ value, onChange }: ChoiceProps) {
  const { t } = useTranslation();
  const options = packs.map(([key, name]) => ({ key, label: t(`settings.general.themeColor${name}`) }));
  return (
    <div className="settings-row settings-theme-colors">
      <div className="row-label">
        <div className="row-title" data-workspace-field="settings.general.themeColor">{t('settings.general.themeColor')}</div>
        <div className="row-desc">{options.find(option => option.key === value)?.label ?? value}</div>
      </div>
      <div className="row-control" role="radiogroup" aria-label={t('settings.general.themeColor')}>
        {options.map(({ key, label }) => (
          <label className="settings-theme-swatch" key={key} title={label}>
            <input type="radio" name="settings-theme-color" value={key} aria-label={label}
              checked={value === key} onChange={() => onChange(key)} />
            <span data-theme-preview="" data-theme-color={key} aria-hidden />
          </label>
        ))}
      </div>
    </div>
  );
}
