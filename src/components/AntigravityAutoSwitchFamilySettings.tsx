import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

export interface AntigravityAutoSwitchFamilyConfig {
  auto_switch_claude_enabled?: boolean;
  auto_switch_claude_threshold?: number | null;
  auto_switch_antigravity_enabled?: boolean;
  auto_switch_antigravity_threshold?: number | null;
}

interface Props {
  config: AntigravityAutoSwitchFamilyConfig;
  onChange: (updates: AntigravityAutoSwitchFamilyConfig) => void;
  variant: 'general' | 'quick-settings';
}

export function AntigravityAutoSwitchFamilySettings({ config, onChange, variant }: Props) {
  const { t } = useTranslation();
  const [claudeThreshold, setClaudeThreshold] = useState('');
  const [antigravityThreshold, setAntigravityThreshold] = useState('');
  useEffect(() => setClaudeThreshold(config.auto_switch_claude_threshold?.toString() ?? ''), [config.auto_switch_claude_threshold]);
  useEffect(() => setAntigravityThreshold(config.auto_switch_antigravity_threshold?.toString() ?? ''), [config.auto_switch_antigravity_threshold]);
  const quick = variant === 'quick-settings';
  const thresholdLabel = t('quickSettings.autoSwitch.familyThreshold', '独立阈值（%）');
  return <>
    {([
      ['claude', t('quickSettings.autoSwitch.claudeFamily', '监控 Claude 模型额度'), claudeThreshold, setClaudeThreshold],
      ['antigravity', t('quickSettings.autoSwitch.antigravityFamily', '监控 Antigravity 模型额度（Gemini / Carbon）'), antigravityThreshold, setAntigravityThreshold],
    ] as const).map(([family, label, value, setValue]) => {
      const enabledKey = `auto_switch_${family}_enabled` as const;
      const thresholdKey = `auto_switch_${family}_threshold` as const;
      const enabled = config[enabledKey] ?? true;
      const apply = () => {
        const threshold = value.trim() === '' ? null : Math.min(100, Math.max(0, Number(value)));
        setValue(threshold?.toString() ?? '');
        if (threshold !== (config[thresholdKey] ?? null)) onChange({ [thresholdKey]: threshold });
      };
      return <div className={quick ? 'qs-row' : 'settings-row'} key={family}>
        <div className={quick ? 'qs-row-label' : 'row-label'}>
          <div className={quick ? undefined : 'row-title'}>{label}</div>
        </div>
        <div className={quick ? 'qs-row-control' : 'row-control'} style={{ display: 'flex', gap: 12 }}>
          <label className={quick ? 'qs-switch' : 'switch'}>
            <input type="checkbox" checked={enabled} aria-label={label}
              onChange={(event) => onChange({ [enabledKey]: event.target.checked })} />
            <span className={quick ? 'qs-switch-slider' : 'slider'} />
          </label>
          <input type="number" min={0} max={100} step={1} disabled={!enabled} value={value}
            className={quick ? 'qs-select qs-select--input-mode' : 'settings-select settings-select--input-mode'}
            style={{ width: 135 }} aria-label={`${label} — ${thresholdLabel}`}
            title={thresholdLabel}
            placeholder={t('quickSettings.autoSwitch.familyThresholdInherit', '沿用原阈值')}
            onChange={(event) => setValue(event.target.value.replace(/[^\d]/g, ''))}
            onBlur={apply} onKeyDown={(event) => {
              if (event.key === 'Enter') { event.preventDefault(); apply(); }
            }} />
        </div>
      </div>;
    })}
    <div className={quick ? 'qs-hint' : 'row-desc'}>
      {t('quickSettings.autoSwitch.familyThresholdHint', '留空沿用上方统一阈值及 5h / 周阈值；填写后，该类所有配额窗口使用独立阈值。关闭的模型类别不参与触发、候选筛选和排序，Credits 仍单独检测。')}
    </div>
  </>;
}
