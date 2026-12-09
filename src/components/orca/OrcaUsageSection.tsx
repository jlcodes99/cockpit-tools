import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { getOrcaUsageSummary, peekOrcaUsageCache } from '../../services/orcaService';
import type { T3CodeUsageRangeDays } from '../../types/t3codeUsage';
import type { SingleSelectOption } from '../SingleSelectDropdown';
import { T3codeUsageSection, type T3codeUsageCustomSource } from '../t3code/T3codeUsageSection';

interface OrcaUsageSectionProps {
  orcaRunning: boolean;
  onStartOrca: () => Promise<void>;
}

const DEFAULT_ORCA_INSTANCE_OPTIONS: SingleSelectOption[] = [];
const NOOP_SELECT = () => {};
const peekOrcaCacheForInstance = (_instanceId: string, days: T3CodeUsageRangeDays) =>
  peekOrcaUsageCache(days);

export function OrcaUsageSection({ orcaRunning, onStartOrca }: OrcaUsageSectionProps) {
  const { t } = useTranslation();

  const customSource = useMemo<T3codeUsageCustomSource>(
    () => ({
      peekCache: peekOrcaCacheForInstance,
      getSummary: getOrcaUsageSummary,
      scopeOnlyLabel: t('orca.usageStats.scopeOrcaOnly'),
      loadingTitle: t('orca.usageStats.loadingTitle'),
      emptyTitle: t('t3code.usageStats.emptyTitle'),
      emptyDesc: t('orca.usageStats.emptyDesc'),
      notRunningTitle: t('orca.usageStats.notRunningTitle'),
      notRunningDesc: t('orca.usageStats.notRunningDesc'),
      startLabel: t('orca.usageStats.startOrca'),
      offlineCachedNotice: (time: string) =>
        t('orca.usageStats.offlineCachedNotice', { time }),
    }),
    [t],
  );

  return (
    <T3codeUsageSection
      targetId="__default__"
      instanceOptions={DEFAULT_ORCA_INSTANCE_OPTIONS}
      onSelectTarget={NOOP_SELECT}
      t3Running={orcaRunning}
      onStartT3={onStartOrca}
      customSource={customSource}
    />
  );
}
