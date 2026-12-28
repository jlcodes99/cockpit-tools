import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { CircleAlert } from 'lucide-react';
import { useAccountStore } from '../../../stores/useAccountStore';
import { useCodexAccountStore } from '../../../stores/useCodexAccountStore';
import { useClaudeAccountStore } from '../../../stores/useClaudeAccountStore';
import { useDurableUiSetting } from '../../../hooks/useDurableUiSetting';
import { useAntigravityRuntimeTarget } from '../../../hooks/useAntigravityRuntimeTarget';
import { isCodexApiKeyAccount } from '../../../types/codex';
import type { PlatformId } from '../../../types/platform';
import {
  buildCodexAccountPresentation, buildClaudeAccountPresentation, buildAntigravityAccountPresentation,
  type UnifiedQuotaMetric,
} from '../../../presentation/platformAccountPresentation';
import { confirmedCurrent } from '../workspaceAccountModel';
import { workspaceGaugePercent } from '../workspaceOverviewModel';

// Only report confirmed, already loaded readings. Never initiate a quota read from navigation.
function Reading({
  items,
  prefix,
  isCritical,
}: {
  items: UnifiedQuotaMetric[];
  prefix?: string;
  isCritical?: (percent: number) => boolean;
}) {
  const metric = items.find((item) => {
    const percent = workspaceGaugePercent(item);
    return percent !== null && (isCritical ? isCritical(percent) : item.quotaClass === 'critical');
  });
  if (!metric) return null;
  const title = [metric.localizedLabel || metric.label, metric.valueText, metric.resetText].filter(Boolean).join(' · ');
  return <span className="workspace-rail-alert" title={title} aria-label={title}>
    <CircleAlert size={13} /><span className="workspace-truncate">{prefix && prefix + ' '}{metric.valueText}</span>
  </span>;
}

function CodexReading() {
  const { t } = useTranslation();
  const current = useCodexAccountStore(state => state.currentAccount);
  const all = useCodexAccountStore(state => state.accounts);
  const account = useMemo(() => confirmedCurrent(all, current?.id, current), [all, current]);
  if (!account || account.requires_reauth || account.quota_error || isCodexApiKeyAccount(account)) return null;
  return <Reading items={buildCodexAccountPresentation(account, t).quotaItems.filter(m => m.key === 'primary' || m.key === 'secondary')} />;
}

function ClaudeReading() {
  const { t } = useTranslation();
  const remaining = useDurableUiSetting('agtools.claude.quota_display_remaining.v1') === '1';
  const current = useClaudeAccountStore(state => state.currentAccountId);
  const all = useClaudeAccountStore(state => state.accounts);
  const account = useMemo(() => confirmedCurrent(all, current), [all, current]);
  if (!account || account.quota_error) return null;
  return <Reading items={buildClaudeAccountPresentation(account, t).quotaItems} prefix={remaining ? undefined : t('common.apiBudget.consumed')} />;
}

function AntigravityReading() {
  const { t } = useTranslation();
  const target = useAntigravityRuntimeTarget();
  const current = useAccountStore(state => state.currentAccountsByTarget[target]);
  const all = useAccountStore(state => state.accounts);
  const account = useMemo(() => confirmedCurrent(all, current?.id, current), [all, current]);
  if (!account || account.quota?.quota_data_stale) return null;
  return <Reading items={buildAntigravityAccountPresentation(account, [], t).quotaItems} isCritical={percent => percent <= 10} />;
}

export default function RailQuota({ platform }: { platform: PlatformId }) {
  if (platform === 'codex') return <CodexReading />;
  if (platform === 'claude_manager') return <ClaudeReading />;
  if (platform === 'antigravity') return <AntigravityReading />;
  return null;
}
