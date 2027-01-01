import assert from "node:assert/strict";
import test from "node:test";
import { getCodexQuotaWindows, type CodexAccount, type CodexQuota } from "../types/codex";
import {
  buildCodexPlanFilterOptions,
  CODEX_ZERO_QUOTA_FILTER_VALUE,
  filterAndSortCodexOverviewAccounts,
  isCodexOverviewAccountZeroQuota,
} from "./codexAccountOverview";
import { buildCodexServiceMemberView, filterCodexServiceMemberView } from "./codexServiceMemberView";

function account(id: string, quota?: CodexQuota): CodexAccount {
  return {
    id, email: `${id}@example.invalid`, plan_type: "plus", auth_mode: "oauth",
    tokens: { access_token: "", id_token: "" }, created_at: 1, last_used: 1, quota,
  };
}

const hourlyOnly = { hourly_window_present: true, weekly_window_present: false };
const weeklyOnly = { hourly_window_present: false, weekly_window_present: true };
const both = { hourly_window_present: true, weekly_window_present: true };
const empty = { hourly_percentage: 0, weekly_percentage: 0 };

test("0% lists and member counts use only reported windows and apply the weekly limit", () => {
  const accounts = [
    account("hourly", { ...hourlyOnly, hourly_percentage: 0, weekly_percentage: 100 }),
    account("weekly", { ...weeklyOnly, hourly_percentage: 100, weekly_percentage: 0 }),
    account("blocked", { ...both, hourly_percentage: 75, weekly_percentage: 0 }),
    account("empty", { ...both, ...empty }),
    account("weekly-left", { ...both, hourly_percentage: 0, weekly_percentage: 75 }),
    account("hourly-left", { ...hourlyOnly, hourly_percentage: 60, weekly_percentage: 0 }),
    account("absent", { hourly_window_present: false, weekly_window_present: false, ...empty }),
    account("unknown"),
    { ...account("pending", empty), authorization_status: "pending" },
    { ...account("key", empty), auth_mode: "apikey" },
    { ...account("new-api", empty), auth_mode: "apikey", api_provider_id: "new_api" },
  ];
  const options = {
    filterTypes: [CODEX_ZERO_QUOTA_FILTER_VALUE], searchQuery: "", tagFilter: [], groupFilter: [],
    resolveDisplayName: (row: CodexAccount) => row.email, compareAccounts: () => 0,
  };
  const overview = filterAndSortCodexOverviewAccounts({ ...options, accounts, groups: [], activeGroupId: null });
  const view = buildCodexServiceMemberView({ accounts, sourceAccounts: accounts, groups: [], memberIds: [] });
  const members = filterCodexServiceMemberView(view, options);
  const button = buildCodexPlanFilterOptions(view.counts, { includeZeroQuota: true })
    .find(option => option.value === CODEX_ZERO_QUOTA_FILTER_VALUE);

  const expected = ["hourly", "weekly", "blocked", "empty"];
  assert.deepEqual(overview.map(row => row.id), expected);
  assert.deepEqual(members.map(row => row.id), expected);
  assert.equal(view.counts.ZERO_QUOTA, members.length);
  assert.equal(button?.label, `0% 额度 (${overview.length})`);
});

test("snapshots without presence flags still use their reported percentages", () => {
  assert.ok(isCodexOverviewAccountZeroQuota(account("blocked", { hourly_percentage: 75, weekly_percentage: 0 })));
  assert.ok(!isCodexOverviewAccountZeroQuota(account("available", { hourly_percentage: 0, weekly_percentage: 75 })));
  assert.ok(isCodexOverviewAccountZeroQuota(account("hourly", { hourly_percentage: 0 } as CodexQuota)));
  assert.ok(isCodexOverviewAccountZeroQuota(account("weekly", { weekly_percentage: 0 } as CodexQuota)));
});

test("a snapshot with no quota windows does not create a 5h allowance from a placeholder", () => {
  assert.deepEqual(getCodexQuotaWindows({
    hourly_window_present: false, weekly_window_present: false, hourly_percentage: 100, weekly_percentage: 100,
  }), []);
});

test("a positive fractional balance is not exhausted even when it rounds to 0%", () => {
  assert.ok(!isCodexOverviewAccountZeroQuota(account("hourly", {
    ...hourlyOnly, hourly_percentage: 0.1, weekly_percentage: 100,
  })));
  assert.ok(!isCodexOverviewAccountZeroQuota(account("weekly", {
    ...both, hourly_percentage: 0, weekly_percentage: 0.1,
  })));
});

test("missing or invalid readings do not prove exhaustion, even beside a zero", () => {
  for (const value of [undefined, null, NaN, Infinity, -1, 101, "0"]) {
    for (const [field, single] of [["hourly_percentage", hourlyOnly], ["weekly_percentage", weeklyOnly]] as const) {
      for (const flags of [single, both, {}]) {
        const quota = { ...flags, ...empty, [field]: value };
        assert.equal(isCodexOverviewAccountZeroQuota(account("invalid", quota)), false, `${field}=${value}`);
      }
    }
  }
});
