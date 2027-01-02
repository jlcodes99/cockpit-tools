import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { CodexQuotaMiniRows } from "./CodexQuotaMiniRows";
import { buildCodexAccountPresentation } from "../../presentation/platformAccountPresentation";
import type { CodexAccount } from "../../types/codex";

function translate(key: string, options?: string | Record<string, unknown>): string {
  if (typeof options === "string") return options;
  return String(options?.defaultValue ?? key)
    .replace("{{minutes}}", String(options?.minutes ?? ""))
    .replace("{{date}}", String(options?.date ?? ""));
}

function renderSkydive(
  usage?: Record<string, unknown>,
  plan = "pro",
  legacyStatus: Record<string, unknown> = {},
): string {
  const account = {
    id: "synthetic-account",
    email: "account@example.com",
    plan_type: plan,
    quota: {
      weekly_window_present: true,
      weekly_percentage: 80,
      raw_data: { cockpit_skydive: { ...legacyStatus, usage } },
    },
  } as CodexAccount;
  return renderToStaticMarkup(createElement(CodexQuotaMiniRows, {
    account, items: [], t: translate,
  }));
}

test("Skydive uses the source percentage regardless of plan or old rollout flags", (t) => {
  t.mock.method(Date, "now", () => new Date(2026, 11, 22, 18, 23).getTime());
  const usage = { remaining_percent: 59, reset_at: new Date(2026, 11, 22, 23, 21).getTime() / 1000 };
  for (const markup of [
    renderSkydive(usage),
    renderSkydive(usage, "plus", { enabled: false, holiday_promo: true }),
    renderSkydive(usage, "self_serve_business_usage_based"),
  ]) {
    assert.ok(markup.includes(">59%</span>"));
    assert.ok(markup.includes("width:59%"));
    assert.ok(markup.includes(">4h 58m (12/22 23:21)</div>"));
    assert.doesNotMatch(markup, /Trial|60 min|unknown|80%/i);
  }
});

test("Skydive never rounds a partially used quota back to full after refresh", () => {
  assert.match(renderSkydive({ remaining_percent: 100 }), />100%<\/span>/);
  assert.match(renderSkydive({ remaining_percent: 99.98 }), />99[.,]98%<\/span>/);
  assert.match(renderSkydive({ remaining_percent: 99.999 }), />&lt;100%<\/span>/);
  const trial = renderSkydive({ remaining_percent: 99.98, is_trial: true });
  assert.doesNotMatch(trial, />100%<|≈60 \/ 60/);
});

test("Free shows a 30-day Skydive window without inferring a trial or shared access", (t) => {
  t.mock.method(Date, "now", () => new Date(2026, 11, 22, 18, 4, 56).getTime());
  const markup = renderSkydive({
    remaining_percent: 100,
    reset_at: new Date(2027, 0, 21, 18, 4, 56).getTime() / 1000,
  }, "free");
  assert.ok(markup.includes(">100%</span>"));
  assert.ok(markup.includes(">30d (01/21 18:04)</div>"));
  assert.doesNotMatch(markup, /Trial|Shared|60 min|Enabled/i);
});

test("only an explicit trial has a badge beside Skydive and an estimated balance", () => {
  for (const remaining of [100, 75, 0]) {
    const markup = renderSkydive({ remaining_percent: remaining, is_trial: true }, "team");
    assert.match(markup, /Skydive<\/span><span[^>]*>Trial<\/span>/);
    assert.ok(markup.includes(`>${remaining}%</span>`));
    assert.ok(markup.includes(`≈${60 * remaining / 100} / 60 min left`));
    assert.ok(markup.includes(`width:${remaining}%`));
  }
  const regular = renderSkydive({
    remaining_percent: 0, is_trial: false, will_reset: false, reset_at: 2000000000,
  }, "team", { enabled: true, holiday_promo: true });
  assert.ok(regular.includes(">0%</span>"));
  assert.doesNotMatch(regular, /Trial|60 min|Reset/);
});

test("missing or invalid Skydive usage never falls back to the Codex window", () => {
  assert.equal(renderSkydive(undefined, "pro", { enabled: true }), "");
  for (const value of [undefined, null, -1, 101, NaN, Infinity, "59"]) {
    assert.equal(renderSkydive({ remaining_percent: value }), "");
  }
});

test("Skydive respects completed and disabled resets", (t) => {
  t.mock.method(Date, "now", () => 100000);
  const usage = { remaining_percent: 75, reset_at: 100 };
  assert.match(renderSkydive(usage), />common[.]shared[.]quota[.]resetDone<\/div>/);
  assert.doesNotMatch(renderSkydive({ ...usage, will_reset: false }), /codex-quota-mini-reset/);
});

test('the card presents the four window metrics beside the title, with accessible exact totals', () => {
  const windowStats = {
    requestCount: 10, totalTokens: 288700, inputTokens: 267000, cachedInputTokens: 250000,
    outputTokens: 21700, estimatedCostUsd: 0.4507, sampleCostUsd: 0.4507, sampleAt: 1700000000000,
  };
  const render = (percentage: number, card = true, userCostUsd?: number) => renderToStaticMarkup(
    createElement(CodexQuotaMiniRows, { card, localized: true, t: translate, items: [{
      key: 'primary', label: '5h', localizedLabel: '5h left', percentage, quotaClass: 'high',
      valueText: percentage + '%', windowRemainingPercent: percentage, windowStats: { ...windowStats, userCostUsd },
    }] }),
  );
  const card = render(99);
  assert.match(card, /5h left<\/span><button[^>]*codex-card-stats/);
  assert.match(card, /<span>10 req<\/span><span>288[.]7K<\/span><span>A ≈\$0[.]45<\/span><span>≈\$45[.]07<\/span>/);
  assert.ok(card.includes('aria-label="5h left') && card.includes((288700).toLocaleString()));
  assert.doesNotMatch(card, /codex-quota-mini-chip|U \$/);
  assert.doesNotMatch(render(100), /codex.card.fullCost/);
  assert.match(render(100, true, 0), />U \$0[.]00<\/span>/);
  assert.match(render(99, false), /codex-quota-mini-chip/);
  assert.doesNotMatch(render(99, false), /codex-card-stats/);
});

const windowStats = {
  requestCount: 1, totalTokens: 100, inputTokens: 70, cachedInputTokens: 0, outputTokens: 30,
  estimatedCostUsd: 10, userCostUsd: 3, sampleCostUsd: 10, sampleAt: 1700000000000,
};

test("a display percentage and usage stats alone cannot establish a full cost", () => {
  const item = {
    key: "primary", label: "5h", valueText: "0%", percentage: 0, quotaClass: "low", windowStats,
  };
  const markup = renderToStaticMarkup(createElement(CodexQuotaMiniRows, { items: [item], t: translate }));
  assert.match(markup, />A ≈\$10\.00<\/span>/);
  assert.doesNotMatch(markup, />≈\$/);
});

for (const [view, props] of [
  ["modern card", { card: true }], ["classic card", { card: true, classic: true }], ["list", {}],
] as const) {
  function renderWindow(hourly: number | null | undefined, weekly: number | null | undefined, key = "primary") {
    const account = {
      id: "synthetic-account", email: "account@example.com", plan_type: "pro",
      quota: {
        hourly_window_present: true, hourly_percentage: hourly,
        weekly_window_present: true, weekly_percentage: weekly,
      },
    } as CodexAccount;
    const t = (key: string) => key;
    const item = buildCodexAccountPresentation(account, t).quotaItems.find(row => row.key === key);
    assert.ok(item);
    return renderToStaticMarkup(createElement(CodexQuotaMiniRows, {
      ...props, t, items: [{ ...item, windowStats }],
    }));
  }

  test(`${view} keeps the 5h full cost when the weekly limit blocks availability`, () => {
    const available = renderWindow(75, 1);
    assert.match(available, />75%<\/span>/);
    assert.match(available, /width:75%/);
    assert.doesNotMatch(available, /weeklyBlocksHourly/);
    assert.match(available, />≈\$40\.00<\/span>/);

    const blocked = renderWindow(75, 0);
    assert.match(blocked, />0%<\/span>/);
    assert.match(blocked, /width:0%/);
    assert.match(blocked, /weeklyBlocksHourly/);
    assert.match(blocked, />≈\$40\.00<\/span>/);
  });

  test(`${view} estimates each window only from its own measured consumption`, () => {
    assert.match(renderWindow(0, 0), />≈\$10\.00<\/span>/);
    assert.match(renderWindow(99, 0), />≈\$1000\.00<\/span>/);
    assert.match(renderWindow(75, 80, "secondary"), />≈\$50\.00<\/span>/);
    assert.match(renderWindow(75, 0, "secondary"), />≈\$10\.00<\/span>/);
    for (const hourly of [100, 99.4, undefined, null, NaN, Infinity, -1, 101]) {
      assert.doesNotMatch(renderWindow(75, hourly, "secondary"), />≈\$/);
      for (const weekly of [1, 0]) {
        const markup = renderWindow(hourly, weekly);
        assert.match(markup, />A ≈\$10\.00<\/span>/);
        assert.match(markup, />U \$3\.00<\/span>/);
        assert.doesNotMatch(markup, />≈\$/, `hourly=${hourly}, weekly=${weekly}`);
      }
    }
  });
}

test('card Credits follow all quota windows and stay visible outside folded extras', () => {
  const weekly = { key: 'secondary', label: 'Weekly', quotaClass: 'medium', valueText: '54%', percentage: 54 };
  const credits = { key: 'monthly_credits', label: 'Credits', valueText: 'Credits: 17,311.83',
    amountText: '17,311.83', percentage: 0, quotaClass: 'neutral', showProgress: false };
  const items = [weekly, credits];
  const card = renderToStaticMarkup(createElement(CodexQuotaMiniRows, { card: true, t: translate, items }));
  assert.match(card, /Weekly.*>17,311\.83<\/strong>/);
  assert.equal((card.match(/codex-quota-mini-track/g) || []).length, 1);
  const account = { quota: { raw_data: { cockpit_skydive: { usage: { remaining_percent: 100 } } } } } as CodexAccount;
  const renderCard = (extra: typeof weekly[]) => renderToStaticMarkup(createElement(CodexQuotaMiniRows, {
    card: true, foldAdditional: true, account, t: translate, items: [...items, ...extra],
  }));
  assert.match(renderCard([]), /Weekly.*Skydive.*codex-card-credits/);
  const classic = renderToStaticMarkup(createElement(CodexQuotaMiniRows, {
    card: true, classic: true, account, t: translate, items,
  }));
  assert.match(classic, /Weekly.*Skydive.*Credits: 17,311\.83/);
  assert.doesNotMatch(classic, /codex-card-credits/);
  const folded = renderCard([{ ...weekly, key: 'extra1' }, { ...weekly, key: 'extra2' }]);
  assert.match(folded, /Skydive.*<\/details>.*codex-card-credits/);
  assert.equal(folded.match(/codex-card-credits/g)?.length, 1);
  const table = renderToStaticMarkup(createElement(CodexQuotaMiniRows, { t: translate, items }));
  assert.ok(table.indexOf('Weekly') < table.indexOf('Credits: 17,311.83'));
  assert.deepEqual(items, [weekly, credits]);
});

test('card countdown includes a second-precise local reset instant, also across midnight and DST', (t) => {
  const previousZone = process.env.TZ;
  t.after(() => {
    if (previousZone === undefined) delete process.env.TZ;
    else process.env.TZ = previousZone;
  });
  t.mock.method(Date, 'now', () => Date.parse('2026-12-26T15:54:00Z'));
  const timestamp = Date.parse('2026-12-26T16:48:39Z');
  const output = (resetAt: number, key = 'primary') => renderToStaticMarkup(
    createElement(CodexQuotaMiniRows, {
      card: true, t: translate, items: [{
        key, label: 'Window', valueText: '99%', percentage: 99, quotaClass: 'high',
        resetAt, resetText: 'short fallback',
      }],
    }),
  );
  for (const [zone, stamp, offset] of [
    ['Asia/Shanghai', '2026-12-27 00:48:39', 'UTC+08:00'],
    ['Asia/Kolkata', '2026-12-26 22:18:39', 'UTC+05:30'],
    ['America/Los_Angeles', '2026-12-26 08:48:39', 'UTC-08:00'],
  ]) {
    process.env.TZ = zone;
    const rendered = output(timestamp / 1000);
    assert.ok(rendered.includes('(' + stamp + ' ' + offset + ')'));
    assert.ok(rendered.includes('dateTime="2026-12-26T16:48:39.000Z">(' + stamp + ')</time>'));
    assert.equal(rendered, output(timestamp));
    assert.ok(output(timestamp / 1000, 'secondary').includes(stamp));
  }
  process.env.TZ = 'America/Los_Angeles';
  assert.match(output(Date.parse('2027-03-14T09:59:59Z')), /2027-03-14 01:59:59 UTC-08:00/);
  assert.match(output(Date.parse('2027-03-14T10:00:00Z')), /2027-03-14 03:00:00 UTC-07:00/);
  assert.doesNotMatch(output(timestamp, 'new_api_quota'), /codex-card-reset-time/);
  assert.doesNotMatch(output(NaN), /Invalid Date|1970|codex-card-reset-time/);
  assert.doesNotMatch(output(Number.MAX_VALUE), /Invalid Date|1970|codex-card-reset-time/);
});

test('Skydive keeps its trial estimate and countdown without a second date or a time popup', () => {
  const account = {
    id: 'trial', quota: { raw_data: { cockpit_skydive: {
      usage: { remaining_percent: 90, is_trial: true, reset_at: 2000000000 },
    } } },
  } as CodexAccount;
  const html = renderToStaticMarkup(createElement(CodexQuotaMiniRows, {
    card: true, account, items: [], t: translate,
  }));
  assert.match(html, /codex-card-skydive-time/);
  assert.match(html, /54 \/ 60 min left/);
  assert.doesNotMatch(html, /codex-card-reset-time|<time |<button |UTC[+-]/);
});

test("live usage grows independently from the 5h estimate until a new quota sample arrives", () => {
  function render(live: number, cost: number | null, remaining: number, card: boolean) {
    return renderToStaticMarkup(createElement(CodexQuotaMiniRows, { card, t: translate, items: [{
      key: "primary", label: "5h", quotaClass: "high", valueText: remaining + "%", percentage: remaining,
      windowRemainingPercent: remaining, windowStats: { ...windowStats, estimatedCostUsd: live, sampleCostUsd: cost },
    }] }));
  }
  for (const card of [false,true]) {
    assert.match(render(10, 10, 75, card), />≈\$40\.00<\/span>/);
    const stale = render(15, 10, 75, card);
    assert.match(stale, />A ≈\$15\.00<\/span>/);
    assert.match(stale, />≈\$40\.00<\/span>/);
    assert.doesNotMatch(stale, /≈\$60\.00/);
    assert.match(render(15, 15, 60, card), />≈\$37\.50<\/span>/);
    assert.doesNotMatch(render(15, null, 75, card), />≈\$/);
  }
});
