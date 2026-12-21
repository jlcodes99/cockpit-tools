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

function renderTrial(remainingPercent?: number, enabled = true): string {
  const account = {
    id: "synthetic-account",
    email: "account@example.com",
    plan_type: "plus",
    quota: {
      hourly_window_present: true,
      hourly_percentage: 1,
      weekly_window_present: true,
      weekly_percentage: 2,
      raw_data: {
        cockpit_skydive: {
          enabled,
          holiday_promo: true,
          usage: remainingPercent === undefined ? undefined : {
            remaining_percent: remainingPercent,
            is_trial: true,
            will_reset: true,
            reset_at: 2000000000,
          },
        },
      },
    },
  } as CodexAccount;
  return renderToStaticMarkup(createElement(CodexQuotaMiniRows, {
    account, items: [], t: translate,
  }));
}

test("Skydive trial displays the independent balance, including zero", (context) => {
  context.mock.method(Date, "now", () => Date.parse("2026-12-24T00:00:00Z"));
  for (const remaining of [100, 75, 0]) {
    const markup = renderTrial(remaining);
    const minutes = (60 * remaining / 100).toLocaleString(undefined, { maximumFractionDigits: 1 });
    assert.ok(markup.includes(`>${remaining}%</span>`));
    assert.ok(markup.includes(`≈${minutes} / 60 min left`));
    assert.ok(markup.includes(`width:${remaining}%`));
  }
  assert.ok(renderTrial(75, false).includes(">75%</span>"));
  assert.ok(renderTrial().includes("remaining unknown"));
});

test("an expired promotion does not display a cached trial balance", (context) => {
  context.mock.method(Date, "now", () => Date.parse("2027-01-03T00:00:00Z"));
  assert.ok(!renderTrial(100).includes("60 min left"));
});
