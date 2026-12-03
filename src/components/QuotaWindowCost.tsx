import { formatCodexWindowAccountEstimate } from '../utils/codexWindowStats';

export function QuotaWindowCost({ amount, t }: {
  amount?: number;
  t: (key: string, fallback: string) => string;
}) {
  if (amount === undefined || !Number.isFinite(amount)) return null;

  const label = t('common.quotaWindowCost.label', 'Used');
  const hint = t('common.quotaWindowCost.estimated', 'Estimated USD value of recorded usage attributed to this account in the current quota window.');
  const value = formatCodexWindowAccountEstimate(amount);
  return <span className="quota-window-chip" title={`${label} ${value} · ${hint}`}>{value}</span>;
}
