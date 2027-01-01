import assert from "node:assert/strict";
import test, { type TestContext } from "node:test";
import { loadHookModule, settlePromises } from "../../../tests/helpers/reactHookHarness";
import * as chart from "./codexQuotaHistoryChart";

function localMidnight(day: number) {
  return new Date(2026, 11, day).getTime();
}

function renderHistory(t: TestContext, now = localMidnight(7) - 2_000, service?: {
  poolIds: string[];
  pausedAccountIds?: string[];
}) {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now });
  const window = Object.assign(new EventTarget(), { setTimeout, clearTimeout });
  const document = Object.assign(new EventTarget(), { visibilityState: "visible" });
  const queries: { from: number; to: number }[] = [];
  const requestedIds: string[] = [];
  const listeners = new Map<string, (event: { payload: string[] }) => void>();
  const calendar = {};
  let refreshes = 0;
  const page = loadHookModule(new URL("./CodexQuotaHistoryPage.tsx", import.meta.url), {
    "../../hooks/useDurableUiSetting": { useDurableUiSetting: () => "2" },
    "@tauri-apps/api/core": {
      invoke: async (command: string, range: { accountId: string; from: number; to: number }) => {
        if (command === "codex_quota_history_settings") return { defaultAccountId: null };
        assert.equal(command, "get_codex_quota_history");
        requestedIds.push(range.accountId);
        queries.push({ from: range.from, to: range.to });
        return { points: [] };
      },
    },
    "react-i18next": { useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }) },
    "../SingleSelectDropdown": {},
    "./CodexPoolForecastPanel": { CodexPoolForecast: "test-pool" },
    "./CodexQuotaHistoryDetails": {},
    "./CodexQuotaHistorySettings": {},
    "./CodexAccountPlanBadge": {},
    "../../hooks/useLocalCalendarRollover": calendar,
    "../../stores/useCodexAccountStore": {
      useCodexAccountStore: (select: (store: { refreshQuota: () => Promise<void> }) => unknown) =>
        select({ refreshQuota: async () => { refreshes++; } }),
    },
    "../../types/codex": { isCodexApiKeyAccount: () => false },
    "../../utils/tauriEventListener": {
      subscribeTauriEvent: (name: string, callback: (event: { payload: string[] }) => void) => {
        listeners.set(name, callback);
        return () => { listeners.delete(name); };
      },
    },
    "./codexQuotaHistoryChart": chart,
  }, { Date });
  Object.assign(calendar, loadHookModule(
    new URL("../../hooks/useLocalCalendarRollover.ts", import.meta.url),
    { react: page.hooks }, { window, document, Date },
  ).exports);
  page.render(() => page.exports.CodexQuotaHistoryPage({
    accounts: (service ? ["fixture", "other", "outside"] : ["fixture"]).map(id => ({ id, created_at: 1 })),
    ...service,
    resolveDisplayName: () => "Fixture",
  }));
  t.after(page.unmount);

  function findButton(node: any, label: string): any {
    if (Array.isArray(node)) return node.map((child) => findButton(child, label)).find(Boolean);
    if (node?.type === "button" && (node.props["aria-label"] === label || node.props.children === label)) return node;
    return node?.props?.children && findButton(node.props.children, label);
  }

  return {
    queries, requestedIds, window, document,
    forecastIds: () => {
      const forecast = page.flush().props.children.find((item: any) => item?.type === "test-pool");
      return forecast?.props.accounts.map((account: {id: string}) => account.id);
    },
    latestQuery: () => queries[queries.length - 1],
    async advance(ms: number) {
      t.mock.timers.tick(ms);
      await settlePromises();
      page.flush();
    },
    emit(name: string, payload: string[] = []) {
      const handle = listeners.get(name);
      assert.ok(handle);
      handle({ payload });
    },
    press(label: string) {
      const button = findButton(page.flush(), label);
      assert.ok(button);
      button.props.onClick();
      page.flush();
    },
    refreshCount: () => refreshes,
  };
}

test("paused members leave the forecast immediately while their personal history stays available", async t => {
  const service = { poolIds: ["fixture", "other"], pausedAccountIds: ["fixture"] };
  const page = renderHistory(t, localMidnight(7), service);
  page.press("codex.quotaHistory.pool");
  assert.deepEqual(page.forecastIds(), ["other"]);
  await page.advance(100);
  assert.deepEqual(page.requestedIds, ["fixture"]);
  service.pausedAccountIds = [];
  assert.deepEqual(page.forecastIds(), ["fixture", "other"]);
  service.pausedAccountIds = ["other", "fixture"];
  assert.deepEqual(page.forecastIds(), []);
});

test("the open daily quota history fetches the new day at local midnight", async (t) => {
  const page = renderHistory(t);
  await page.advance(100);
  assert.deepEqual(page.queries, [{ from: localMidnight(6), to: localMidnight(7) }]);

  await page.advance(1_900);
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), { from: localMidnight(7), to: localMidnight(8) });

  page.emit("codex:quota-history-recorded", ["fixture"]);
  await page.advance(250);
  assert.equal(page.queries.length, 3);
  assert.deepEqual(page.queries[2], { from: localMidnight(7), to: localMidnight(8) });
});

test("a browsed date stays selected across midnight, foregrounding, and refresh", async (t) => {
  const page = renderHistory(t);
  await page.advance(100);
  page.press("pagination.prev");
  await page.advance(100);
  const browsedRange = { from: localMidnight(5), to: localMidnight(6) };
  assert.deepEqual(page.latestQuery(), browsedRange);

  await page.advance(1_800);
  page.window.dispatchEvent(new Event("focus"));
  page.document.dispatchEvent(new Event("visibilitychange"));
  page.emit("codex:quota-history-recorded", ["fixture"]);
  await page.advance(250);
  assert.equal(page.queries.length, 2);

  page.emit("codex:quota-history-cleaned");
  await page.advance(250);
  assert.equal(page.queries.length, 3);
  assert.deepEqual(page.latestQuery(), browsedRange);

  page.press("common.refresh");
  await page.advance(100);
  assert.equal(page.queries.length, 4);
  assert.deepEqual(page.latestQuery(), browsedRange);
  assert.equal(page.refreshCount(), 0);

  page.press("pagination.next");
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), { from: localMidnight(6), to: localMidnight(7) });
  page.press("pagination.next");
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), { from: localMidnight(7), to: localMidnight(8) });
});

test("adjacent quota history ranges meet where daylight saving skips midnight", async (t) => {
  const previousTimeZone = process.env.TZ;
  process.env.TZ = "America/Santiago";
  t.after(() => {
    if (previousTimeZone === undefined) delete process.env.TZ;
    else process.env.TZ = previousTimeZone;
  });
  const midnight = Date.parse("2026-09-05T04:00:00Z");
  const skippedMidnight = Date.parse("2026-09-06T04:00:00Z");
  const followingMidnight = Date.parse("2026-09-07T03:00:00Z");
  const end = Date.parse("2026-09-08T03:00:00Z");
  const transitionDay = { from: skippedMidnight, to: followingMidnight };
  const page = renderHistory(t, followingMidnight + 1_000);
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), { from: followingMidnight, to: end });

  page.press("pagination.prev");
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), transitionDay);
  page.press("pagination.prev");
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), { from: midnight, to: skippedMidnight });
  page.press("pagination.next");
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), transitionDay);
  page.press("pagination.next");
  await page.advance(100);
  assert.deepEqual(page.latestQuery(), { from: followingMidnight, to: end });

  assert.deepEqual(chart.quotaHistoryCustomRange("2026-09-06", "2026-09-06"), transitionDay);
});
