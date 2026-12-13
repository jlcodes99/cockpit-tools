import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexAutomaticSessionRepair } from '../../types/codex';
import { SingleSelectDropdown } from '../SingleSelectDropdown';

interface Props {
  variant: 'general' | 'quick-settings';
  isMacOS: boolean;
  cliAutoRefresh?: boolean;
  sessionRepair?: CodexAutomaticSessionRepair;
  onCliAutoRefreshChange: (enabled: boolean) => void;
  onSessionRepairChange: (mode: CodexAutomaticSessionRepair) => void;
}

export function CodexSessionSettings({
  variant, isMacOS, cliAutoRefresh = false, sessionRepair = 'quick',
  onCliAutoRefreshChange, onSessionRepairChange,
}: Props) {
  const { t } = useTranslation();
  const quick = variant === 'quick-settings';
  const cliLabel = t('codex.cliDaemon.autoRefresh');
  const repairLabel = t('settings.general.codexAutomaticSessionRepair');
  const row = (label: string, hint: string, control: ReactNode) => (
    <>
      <div className={quick ? 'qs-row' : 'settings-row'}>
        <div className={quick ? 'qs-row-label' : 'row-label'}>
          <div className={quick ? undefined : 'row-title'}>{label}</div>
          {!quick && <div className="row-desc">{hint}</div>}
        </div>
        <div className={quick ? 'qs-row-control' : 'row-control'}>{control}</div>
      </div>
      {quick && <div className="qs-hint">{hint}</div>}
    </>
  );

  return (
    <>
      {isMacOS && row(cliLabel, t('codex.cliDaemon.autoRefreshHint'),
        <label className={quick ? 'qs-switch' : 'switch'}>
          <input type="checkbox" aria-label={cliLabel} checked={cliAutoRefresh}
            onChange={(event) => onCliAutoRefreshChange(event.target.checked)} />
          <span className={quick ? 'qs-switch-slider' : 'slider'} />
        </label>,
      )}
      {row(repairLabel, t('settings.general.codexAutomaticSessionRepairDesc'),
        <SingleSelectDropdown
          className={quick ? 'qs-dropdown' : 'settings-dropdown'}
          value={sessionRepair}
          ariaLabel={repairLabel}
          options={[
            { value: 'off', label: t('common.disabled') },
            { value: 'index_only', label: t('settings.general.codexAutomaticSessionRepairIndexOnly') },
            { value: 'quick', label: t('settings.general.codexAutomaticSessionRepairQuick') },
          ]}
          onChange={(value) => onSessionRepairChange(value as CodexAutomaticSessionRepair)}
        />,
      )}
    </>
  );
}
