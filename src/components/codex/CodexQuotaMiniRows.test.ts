import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { CodexQuotaMiniRows } from "./CodexQuotaMiniRows";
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
