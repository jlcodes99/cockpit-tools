import { Coins } from "lucide-react";
import { getI18n } from "react-i18next";
import { normalizeTimestamp } from "../../utils/dataExtract";
import { getLocalOffsetMinutes } from "../../utils/localTimeZone";
import { CodexCardPopover } from "./CodexCardPopover";
import { CodexCardWindowStats } from "./CodexCardWindowStats";
import {
  formatCodexResetTime,
  getCodexQuotaClass,
  getCodexSkydiveUsage,
  type CodexAccount,
} from "../../types/codex";
import type { UnifiedQuotaMetric } from "../../presentation/platformAccountPresentation";
import {
  codexWindowSampleDetail,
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

const timeUnits = new Map<string, Intl.NumberFormat>();

function cardReset(resetAt: UnifiedQuotaMetric["resetAt"], text: string, t: Translate): string {
  if (typeof resetAt !== "number" || !Number.isFinite(resetAt)) return text;
  const seconds = resetAt - Math.floor(Date.now() / 1000);
  if (seconds <= 0) return t("common.shared.quota.resetDone");
  if (seconds < 60) return t("common.codexUsage.resetsSoon");
  const language = getI18n()?.resolvedLanguage || getI18n()?.language || "en";
  const minutes = Math.floor(seconds / 60);
  const parts: string[] = [];
  for (const [value, unit] of [
    [Math.floor(minutes / 1440), "day"], [Math.floor(minutes / 60) % 24, "hour"], [minutes % 60, "minute"],
  ] as const) {
    if (!value) continue;
    const key = language + unit;
    let format = timeUnits.get(key);
    if (!format) {
      format = new Intl.NumberFormat(language, { style: "unit", unit, unitDisplay: "short" });
      timeUnits.set(key, format);
    }
    parts.push(format.format(value));
    if (parts.length === 2) break;
  }
  return t("codex.card.resetIn", { duration: parts.join(" ") });
}

function CardResetTime({ item, t }: { item: UnifiedQuotaMetric; t: Translate }) {
  const resetAt = normalizeTimestamp(item.resetAt);
  // A provider's expires_at is not a quota reset.
  if (!resetAt || item.key === "new_api_quota") {
    return item.resetText ? <div className="codex-quota-mini-reset" title={item.resetText}>{item.resetText}</div> : null;
  }
  const instant = new Date(resetAt * 1000);
  if (!Number.isFinite(instant.getTime())) return null;
  const offset = getLocalOffsetMinutes(instant);
  const wallTime = new Date(instant.getTime() + offset * 60_000);
  if (!Number.isFinite(wallTime.getTime())) return null;
  const stamp = wallTime.toISOString().slice(0, 19).replace("T", " ");
  const relative = cardReset(resetAt, item.resetText ?? "", t);
  const zone = "UTC" + (offset >= 0 ? "+" : "-") +
    String(Math.floor(Math.abs(offset) / 60)).padStart(2, "0") + ":" +
    String(Math.abs(offset) % 60).padStart(2, "0");
  const heading = item.label + " · " + t("modals.quota.resetTime");
  return (
    <CodexCardPopover className="codex-quota-mini-reset codex-card-reset-time"
      heading={heading} label={heading + " · " + relative + " (" + stamp + " " + zone + ")"}
      trigger={<><span>{relative}</span><time dir="ltr" dateTime={instant.toISOString()}>({stamp})</time></>}>
      <div className="codex-card-reset-detail" dir="ltr">
        <time dateTime={instant.toISOString()}>{stamp}</time>
        <span>{zone}</span>
      </div>
    </CodexCardPopover>
  );
}

function CodexQuotaMiniRow({
  item,
  t,
  card,
}: {
  item: UnifiedQuotaMetric;
  card: boolean;
  t: Translate;
}) {
  const stats = item.windowStats;
  const showProgress = item.showProgress !== false;
  // 周额度可能限制当前可用比例，满额估值只取本窗口的原始读数。
  const estimatedFullCostUsd = estimateCodexWindowFullCostUsd(stats, item.windowRemainingPercent);
  const sampleDetail = stats ? codexWindowSampleDetail(stats, item.windowRemainingPercent, estimatedFullCostUsd, t) : "";
  if (!showProgress) {
    if (card && item.key === "monthly_credits" && item.amountText) {
      return (
        <div className="codex-quota-mini codex-card-credits" title={item.hintText}>
          <div className="codex-card-credit-value">
            <Coins size={17} />
            <span title={t("codex.card.credits")}>{t("codex.card.credits")}</span>
            <strong title={item.amountText}>{item.amountText}</strong>
          </div>
          <CardResetTime item={item} t={t} />
        </div>
      );
    }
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
        {stats && card ? (
          <CodexCardWindowStats stats={stats} sampleDetail={sampleDetail} fullCostUsd={estimatedFullCostUsd} label={item.label} t={t} />
        ) : stats ? (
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
              title={[t("codex.quota.windowAccountCostHint"), sampleDetail].join("\n")}
            >
              {formatCodexWindowAccountEstimate(stats.estimatedCostUsd)}
            </span>
            {estimatedFullCostUsd != null ? (
              <span
                className="codex-quota-mini-chip"
                title={[t("codex.quota.windowEstimatedFullCostHint"), sampleDetail].join("\n")}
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
      {card ? <CardResetTime item={item} t={t} /> : item.resetText ? (
        <div className="codex-quota-mini-reset">{item.resetText}</div>
      ) : null}
    </div>
  );
}

export function SkydiveQuotaRow({ usage, t, card }: {
  card: boolean;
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
      {card && (estimate || reset) ? (
        <div className="codex-quota-mini-reset codex-card-skydive-time" title={detail}>
          {estimate && <span title={estimate}>{estimate}</span>}
          {reset && <span title={reset}>{cardReset(resetAt, reset, t)}</span>}
        </div>
      ) : (
        <>
          {estimate && <div className="codex-quota-mini-reset">{estimate}</div>}
          {reset && <div className="codex-quota-mini-reset">{reset}</div>}
        </>
      )}
    </div>
  );
}

export function CodexQuotaMiniRows({
  items,
  localized = false,
  foldAdditional = false,
  card = false,
  classic = false,
  account,
  t,
}: {
  items: UnifiedQuotaMetric[];
  localized?: boolean;
  foldAdditional?: boolean;
  card?: boolean;
  classic?: boolean;
  account?: CodexAccount;
  t: Translate;
}) {
  const skydive = getCodexSkydiveUsage(account);
  if (!items.length && !skydive) return null;
  const modernCard = card && !classic;
  const rows = [];
  let credits = null;
  for (const item of items) {
    const row = <CodexQuotaMiniRow key={item.key} card={modernCard}
      item={localized && item.localizedLabel ? { ...item, label: item.localizedLabel } : item} t={t} />;
    if (card && item.key === "monthly_credits") credits = row;
    else rows.push(row);
  }
  if (skydive) rows.push(<SkydiveQuotaRow key="skydive" usage={skydive} card={modernCard} t={t} />);
  const fold = foldAdditional && rows.length > 3;
  return (
    <div className="codex-quota-mini-list">
      {fold ? rows.slice(0, 2) : rows}
      {fold && <details className="workspace-extra-quota">
        <summary>{t('workspaceUi.moreMetrics', { count: rows.length - 2 })}</summary>
        {rows.slice(2)}
      </details>}
      {credits}
    </div>
  );
}
