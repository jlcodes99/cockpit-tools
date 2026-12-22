import {
  getCodexPlanFilterKey,
  getCodexQuotaClass,
  isCodexAgentIdentityAccount,
  isCodexApiKeyAccount,
  isCodexPendingOAuthAccount,
  isCodexWebSessionAccount,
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

function SkydiveQuotaRow({ account, t }: { account: CodexAccount; t: Translate }) {
  const quota = account.quota;
  const raw = quota?.raw_data as { cockpit_skydive?: {
    enabled?: boolean;
    holiday_promo?: boolean | null;
    checked_at?: number;
    usage?: {
      remaining_percent: number;
      is_trial: boolean;
      reset_at?: number | null;
      will_reset?: boolean | null;
      allowed?: boolean | null;
      limit_reached?: boolean | null;
    };
  } } | undefined;
  const status = raw?.cockpit_skydive;
  const enabled = account.quota_error ? undefined : status?.enabled;
  const usage = account.quota_error ? undefined : status?.usage;
  const promoActive = Date.now() < Date.parse("2027-01-02T18:00:00Z");
  const promo = promoActive && (usage?.is_trial === true || status?.holiday_promo === true);
  const plan = (account.plan_type ?? "").trim().toLowerCase().replace(/-/g, "_");
  const shared = enabled === true && !promo
    && (getCodexPlanFilterKey(account) === "PRO" || plan === "business_premium");
  const windows = [
    quota?.hourly_window_present ? quota.hourly_percentage : undefined,
    quota?.weekly_window_present ? quota.weekly_percentage : undefined,
  ].filter((value): value is number => typeof value === "number" && Number.isFinite(value));
  const sourcePercent = usage?.remaining_percent;
  const sourceApplies = promo ? usage?.is_trial === true : shared && usage?.is_trial === false;
  const hasSourcePercent = sourceApplies && typeof sourcePercent === "number"
    && Number.isFinite(sourcePercent) && sourcePercent >= 0 && sourcePercent <= 100;
  const percent = hasSourcePercent ? sourcePercent
    : shared && windows.length ? Math.min(...windows) : undefined;
  const trialMinutes = promo && usage?.is_trial === true && percent !== undefined
    ? (60 * percent / 100).toLocaleString(undefined, { maximumFractionDigits: 1 })
    : undefined;
  const access = enabled === true
    ? t("codex.skydive.enabled", "Enabled")
    : enabled === false
      ? t("codex.skydive.disabled", "Unavailable")
      : t("codex.skydive.unknown", "Status unknown");
  const limit = trialMinutes !== undefined
    ? t("codex.skydive.trialRemaining", { defaultValue: "≈{{minutes}} / 60 min left", minutes: trialMinutes })
    : enabled !== true ? undefined : promo
      ? t("codex.skydive.promoLimit", "60 min/week · remaining unknown")
      : shared
        ? t("codex.skydive.shared", "Shared with Codex and ChatGPT Work")
        : t("codex.skydive.limitUnknown", "Limit unknown");
  const reset = hasSourcePercent && usage?.reset_at && usage.will_reset !== false
    ? t("codex.skydive.resetAt", { defaultValue: "Reset {{date}}", date: new Date(usage.reset_at * 1000).toLocaleString() })
    : undefined;
  const checked = status?.checked_at
    ? new Date(status.checked_at * 1000).toLocaleString()
    : undefined;
  const detail = [access, limit, reset, checked].filter(Boolean).join(" · ");
  const quotaClass = percent === undefined ? "neutral" : getCodexQuotaClass(percent);
  return (
    <div className="codex-quota-mini" title={detail}>
      <div className="codex-quota-mini-head">
        <span className="codex-quota-mini-label">Skydive</span>
      </div>
      <div className="codex-quota-mini-meter">
        <div className="codex-quota-mini-track" aria-hidden="true">
          {percent !== undefined && (
            <div className={`codex-quota-mini-bar ${quotaClass}`}
              style={{ width: `${Math.max(0, Math.min(100, percent))}%` }} />
          )}
        </div>
        <span className={`codex-quota-mini-pct ${quotaClass}`}>
          {percent === undefined ? access : `${percent.toLocaleString(undefined, { maximumFractionDigits: 1 })}%`}
        </span>
      </div>
      {limit && <div className="codex-quota-mini-reset">{limit}</div>}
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
  return (
    <div className="codex-quota-mini-list">
      {items.map((item) => (
        <CodexQuotaMiniRow key={item.key} item={item} t={t} />
      ))}
      {account && !isCodexApiKeyAccount(account) && !isCodexAgentIdentityAccount(account)
        && !isCodexWebSessionAccount(account) && !isCodexPendingOAuthAccount(account)
        && <SkydiveQuotaRow account={account} t={t} />}
    </div>
  );
}
