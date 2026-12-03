import type { UnifiedQuotaMetric } from "../../presentation/platformAccountPresentation";
import { QuotaWindowCost } from "../QuotaWindowCost";
import {
  estimateCodexWindowFullCostUsd,
  formatCodexWindowCostAmount,
  formatCodexWindowRequestCount,
  formatCodexWindowTokenCount,
} from "../../utils/codexWindowStats";

type Translate = {
  (key: string, defaultValue?: string): string;
  (key: string, options?: Record<string, unknown>): string;
};

function CodexQuotaMiniRow({
  item,
  t,
}: {
  item: UnifiedQuotaMetric;
  t: Translate;
}) {
  const stats = item.windowStats;
  const showProgress = item.showProgress !== false;
  // 额度百分比是「剩余可用比例」，折算时用 100 - 剩余 得到已消耗比例。
  const estimatedFullCostUsd = estimateCodexWindowFullCostUsd(
    stats,
    item.percentage,
  );
  const reset = item.resetText
    ? <div className="codex-quota-mini-reset">{item.resetText}</div>
    : null;
  if (!showProgress) {
    return (
      <div className="codex-quota-mini" title={item.hintText}>
        <div className="codex-quota-mini-head">
          <div className="codex-quota-mini-label" title={item.hintText || item.label}>
            {item.valueText}
          </div>
          <QuotaWindowCost amount={stats?.estimatedCostUsd} t={t} />
        </div>
        {reset}
      </div>
    );
  }
  return (
    <div className="codex-quota-mini" title={item.hintText}>
      <div className="codex-quota-mini-head">
        <span className="codex-quota-mini-label" title={item.hintText || item.label}>
          {item.label}
        </span>
        {stats ? (
          <div
            className="codex-quota-mini-right"
            title={t(
              "common.quotaWindowCost.estimated",
              "Estimated USD value of recorded usage attributed to this account in the current quota window.",
            )}
          >
            <span className="quota-window-chip">
              {formatCodexWindowRequestCount(stats.requestCount)} req
            </span>
            <span className="quota-window-chip">
              {formatCodexWindowTokenCount(stats.totalTokens)}
            </span>
            <QuotaWindowCost amount={stats.estimatedCostUsd} t={t} />
            {estimatedFullCostUsd != null ? (
              <span
                className="quota-window-chip"
                title={t(
                  "codex.quota.windowEstimatedFullCostHint",
                  "按已用额度比例估算的窗口满额用量价值",
                )}
              >
                ≈${formatCodexWindowCostAmount(estimatedFullCostUsd)}
              </span>
            ) : null}
            {stats.userCostUsd != null ? (
              <span
                className="quota-window-chip"
                title={t("codex.quota.windowUserCostHint", "用户计费")}
              >
                U ${formatCodexWindowCostAmount(stats.userCostUsd)}
              </span>
            ) : null}
          </div>
        ) : null}
      </div>
      <div className="codex-quota-mini-meter">
        <div className="codex-quota-mini-track" aria-hidden="true">
          <div
            className={`codex-quota-mini-bar ${item.quotaClass}`}
            style={{
              width: `${Math.max(0, Math.min(100, item.progressPercent ?? item.percentage))}%`,
            }}
          />
        </div>
        <span className={`codex-quota-mini-pct ${item.quotaClass}`}>
          {item.valueText}
        </span>
      </div>
      {reset}
    </div>
  );
}

export function CodexQuotaMiniRows({
  items,
  t,
}: {
  items: UnifiedQuotaMetric[];
  t: Translate;
}) {
  return (
    <div className="codex-quota-mini-list">
      {items.map((item) => (
        <CodexQuotaMiniRow key={item.key} item={item} t={t} />
      ))}
    </div>
  );
}
