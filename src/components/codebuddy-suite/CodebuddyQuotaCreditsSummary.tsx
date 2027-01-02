import { useMemo, useState, type ReactNode } from 'react';
import {
  ChevronDown,
  ChevronRight,
  Gift,
  MoreHorizontal,
  Package,
  Zap,
  type LucideIcon,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { OfficialQuotaResource } from '../../types/codebuddy-suite';

interface CreditGroup {
  key: string;
  label: string;
  visible?: boolean;
  remain: number;
  total: number | null;
  used: number | null;
  usedPercent: number | null;
  remainPercent: number | null;
  items?: OfficialQuotaResource[];
  expireAt?: number | null;
  refreshAt?: number | null;
}

const CATEGORY_ICONS: Record<string, LucideIcon> = {
  base: Package,
  activity: Gift,
  extra: Zap,
  other: MoreHorizontal,
  planBase: Package,
  planBonus: Gift,
  benefit: Gift,
  addon: Zap,
};

/**
 * CodeBuddy CN 和独立 CLI 账号的额度概览。CLI 仅提供汇总和已识别的分组，不能用分组倒推总额。
 *
 * 与 WorkBuddy 积分卡片保持一致的呈现：总剩余额度、按资源包分组的
 * 用量/剩余进度条，以及可展开的额度明细。复用 `workbuddy-credit-*` 样式，
 * 明细沿用配额查询组件已有的 `.quota-category-details` 滚动容器，
 * 避免资源包较多时把账号卡片撑得过长。
 */
export function CodebuddyQuotaCreditsSummary({
  groups,
  balance,
  balanceTag,
  onUsage,
  expanded = false,
  table = false,
}: {
  groups: CreditGroup[];
  onUsage?: () => void;
  expanded?: boolean;
  balance?: number;
  balanceTag?: ReactNode;
  table?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const [detailsOpen, setDetailsOpen] = useState(expanded);
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const { number, date } = useMemo(
    () => ({
      number: new Intl.NumberFormat(locale),
      date: new Intl.DateTimeFormat(locale, {
        dateStyle: 'medium',
        timeStyle: 'short',
      }),
    }),
    [locale],
  );

  const visibleGroups = groups.filter((group) => group.visible !== false);
  if (visibleGroups.length === 0 && balance == null) return null;

  const left = balance ?? visibleGroups.reduce(
    (sum, group) => sum + Math.max(0, group.remain),
    0,
  );
  const items = visibleGroups.flatMap((group) =>
    group.items?.map((item) => ({ group, item })) ?? [],
  );
  const hasDetails = items.length > 0 || visibleGroups.some(group =>
    table || group.expireAt != null || group.refreshAt != null,
  );

  return (
    <div className="workbuddy-credits-summary workbuddy-credits-compact">
      <div className="workbuddy-credit-balance">
        <div className="workbuddy-credit-balance-value">
          <span>{t('workbuddy.credits.total')}</span>
          {balanceTag ? (
            <div className="workbuddy-credit-balance-amount">
              <strong>{number.format(left)}</strong>
              {balanceTag}
            </div>
          ) : <strong>{number.format(left)}</strong>}
        </div>
        {onUsage && <button type="button" className="btn btn-sm workbuddy-credit-link" onClick={onUsage} aria-haspopup="dialog">
          {t('workbuddy.credits.details')}<ChevronRight size={13} aria-hidden="true" />
        </button>}
        {hasDetails && !onUsage && !expanded && <button
          type="button"
          className="btn btn-sm workbuddy-credit-link"
          aria-expanded={detailsOpen}
          onClick={() => setDetailsOpen((open) => !open)}
        >
          {t('workbuddy.credits.details')}
          {detailsOpen ? (
            <ChevronDown size={13} aria-hidden="true" />
          ) : (
            <ChevronRight size={13} aria-hidden="true" />
          )}
        </button>}
      </div>

      {(!table || detailsOpen) && visibleGroups.map((group) => {
        const Icon = CATEGORY_ICONS[group.key] ?? MoreHorizontal;
        const remainPercent = group.remainPercent ?? (group.usedPercent != null ? Math.max(0, 100 - group.usedPercent) : null);
        const groupTime = group.expireAt ?? group.refreshAt;
        return (
          <div
            key={group.key}
            className="workbuddy-credit-entry"
            data-kind={group.key}
          >
            <div className="workbuddy-credit-line workbuddy-credit-group">
              <strong>
                <Icon size={14} aria-hidden="true" />
                <span title={group.label}>{group.label}</span>
              </strong>
              <span>{number.format(Math.max(0, group.remain))}</span>
            </div>
            {group.usedPercent != null && remainPercent != null && group.total != null && group.used != null && (
              <>
                <div className="workbuddy-credit-line workbuddy-credit-muted">
                  <span>
                    {t('workbuddy.credits.usedOf', {
                      used: number.format(group.used),
                      total: number.format(group.total),
                    })}
                  </span>
                  <span>
                    {t('workbuddy.credits.remainingPercent', {
                      percent: number.format(Math.floor(remainPercent)),
                    })}
                  </span>
                </div>
                <div className="workbuddy-credit-track" aria-hidden="true">
                  <span
                    style={{
                      width: `${Math.min(100, Math.max(0, group.usedPercent))}%`,
                    }}
                  />
                </div>
              </>
            )}
            {detailsOpen && groupTime != null && (
              <div className="workbuddy-credit-muted workbuddy-credit-time">
                {t(group.expireAt != null ? 'workbuddy.credits.nearestExpiry' : 'workbuddy.credits.nextRefresh',
                  { time: date.format(groupTime) })}
              </div>
            )}
          </div>
        );
      })}

      {detailsOpen && items.length > 0 && (
        <div className="quota-category-details">
          {items.map(({ group, item }, index) => (
              <div
                key={`${group.key}-${index}`}
                className="quota-category-detail-item"
              >
                <div className="quota-detail-header">
                  <span
                    className="quota-detail-name"
                    title={item.packageName ?? undefined}
                  >
                    {item.packageName || group.label}
                  </span>
                  <span className="quota-detail-value">
                    {item.unlimited
                      ? t('common.shared.quota.unlimited', '无限额度')
                      : `${number.format(item.remain)} / ${number.format(item.total)}`}
                  </span>
                </div>
                {item.expireAt != null ? (
                  <div className="quota-detail-meta">
                    {t('common.shared.quota.expiresAt', '到期时间：{{time}}', {
                      time: date.format(new Date(item.expireAt)),
                    })}
                  </div>
                ) : item.refreshAt != null ? (
                  <div className="quota-detail-meta">
                    {t('common.shared.quota.resetAt', '重置：{{time}}', {
                      time: date.format(new Date(item.refreshAt)),
                    })}
                  </div>
                ) : null}
              </div>
            ))}
        </div>
      )}
    </div>
  );
}
