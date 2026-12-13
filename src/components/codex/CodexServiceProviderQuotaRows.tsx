import type { TFunction } from 'i18next';
import type { CodexAccount } from '../../types/codex';
import { useCodexRelayBalanceDisabled } from '../../hooks/useCodexRelayBalanceDisabled';
import { canShowCodexProviderBalance } from '../../utils/codexDeepSeekAccess';
import { formatCodexProviderQuota, summarizeCodexProviderPoolQuotas } from '../../utils/codexProviderPoolQuota';

export function CodexServiceProviderQuotaRows({ accounts, t, maskAccountText }: {
  accounts: readonly CodexAccount[];
  t: TFunction;
  maskAccountText: (value: string) => string;
}) {
  const hideRelayBalance = useCodexRelayBalanceDisabled();
  const rows = summarizeCodexProviderPoolQuotas(accounts, Math.floor(Date.now() / 1000));
  if (!rows.length) return null;
  // An unnamed provider uses the account's display name in the quota summary.
  const namedProviders = new Set<string>();
  for (const account of accounts) {
    const name = account.api_provider_name?.trim();
    if (name && !name.includes('@')) namedProviders.add(account.id);
  }
  return rows
    .filter((row) => canShowCodexProviderBalance(hideRelayBalance, row.baseUrl, row.mode))
    .map((row) => (
      <span
        key={`provider-quota:${row.id}`}
        title={row.observedAt == null ? undefined : t('common.shared.quota.lastSuccessfulQuery', {
          time: new Date(row.observedAt * 1000).toLocaleString(),
        })}
      >
        {namedProviders.has(row.id) ? row.name : maskAccountText(row.name)} · {formatCodexProviderQuota(row, t)}
      </span>
    ));
}
