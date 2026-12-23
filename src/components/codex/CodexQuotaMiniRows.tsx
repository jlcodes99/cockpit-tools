import {
  formatCodexResetTime,
  getCodexQuotaClass,
  getCodexSkydiveUsage,
  type CodexAccount,
} from "../../types/codex";
import type { UnifiedQuotaMetric } from "../../presentation/platformAccountPresentation";
import {
  estimateCodexWindowFullCostUsd,
  formatCodexWindowAccountEstimate,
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
  if (!showProgress) {
    return (
      <div className="codex-quota-mini" title={item.hintText}>
        <div className="codex-quota-mini-label" title={item.hintText || item.label}>
          {item.valueText}
        </div>
        {item.resetText ? (
          <div className="codex-quota-mini-reset">{item.resetText}</div>
        ) : null}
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
              "codex.quota.windowStatsHint",
              "本额度窗口内经由 API 服务的请求数、Token 和估算用量价值",
            )}
          >
            <span className="codex-quota-mini-chip">
              {formatCodexWindowRequestCount(stats.requestCount)} req
            </span>
            <span className="codex-quota-mini-chip">
              {formatCodexWindowTokenCount(stats.totalTokens)}
            </span>
            <span
              className="codex-quota-mini-chip"
              title={t(
                "codex.quota.windowAccountCostHint",
                "按模型 API 单价估算用量价值。订阅剩余额度以账号返回的百分比为准。",
              )}
            >
              {formatCodexWindowAccountEstimate(stats.estimatedCostUsd)}
            </span>
            {estimatedFullCostUsd != null ? (
              <span
                className="codex-quota-mini-chip"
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
                className="codex-quota-mini-chip"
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
      {item.resetText ? (
        <div className="codex-quota-mini-reset">{item.resetText}</div>
      ) : null}
    </div>
  );
}

function SkydiveQuotaRow({ usage, t }: {
  usage: NonNullable<ReturnType<typeof getCodexSkydiveUsage>>;
  t: Translate;
}) {
  const { percent, trial, resetAt, checkedAt } = usage;
  const precision = { maximumFractionDigits: 2 };
  const rounded = percent.toLocaleString(undefined, precision);
  const remaining = percent < 100 && rounded === (100).toLocaleString()
    ? `<${rounded}`
    : rounded;
  const badge = trial ? t("codex.skydive.trial", "Trial") : undefined;
  const estimate = trial ? t("codex.skydive.trialRemaining", {
    defaultValue: "≈{{minutes}} / 60 min left",
    minutes: (60 * percent / 100).toLocaleString(undefined, precision),
  }) : undefined;
  const reset = formatCodexResetTime(resetAt, t);
  const checked = checkedAt ? new Date(checkedAt * 1000).toLocaleString() : undefined;
  const detail = [badge, estimate, reset, checked].filter(Boolean).join(" · ");
  const quotaClass = getCodexQuotaClass(percent);
  return (
    <div className="codex-quota-mini" title={detail}>
      <div className="codex-quota-mini-head codex-skydive-head">
        <span className="codex-quota-mini-label" title="Skydive">Skydive</span>
        {badge && <span className="codex-skydive-trial" title={badge}>{badge}</span>}
      </div>
      <div className="codex-quota-mini-meter">
        <div className="codex-quota-mini-track" aria-hidden="true">
          <div className={`codex-quota-mini-bar ${quotaClass}`} style={{ width: `${percent}%` }} />
        </div>
        <span className={`codex-quota-mini-pct ${quotaClass}`}>
          {remaining}%
        </span>
      </div>
      {estimate && <div className="codex-quota-mini-reset">{estimate}</div>}
      {reset && <div className="codex-quota-mini-reset">{reset}</div>}
    </div>
  );
}

export function CodexQuotaMiniRows({
  items,
  account,
  t,
}: {
  items: UnifiedQuotaMetric[];
  account?: CodexAccount;
  t: Translate;
}) {
  const skydive = getCodexSkydiveUsage(account);
  if (!items.length && !skydive) return null;
  return (
    <div className="codex-quota-mini-list">
      {items.map((item) => (
        <CodexQuotaMiniRow key={item.key} item={item} t={t} />
      ))}
      {skydive && <SkydiveQuotaRow usage={skydive} t={t} />}
    </div>
  );
}
