import assert from "node:assert/strict";
import test from "node:test";
import { createInstance } from "i18next";
import zh from "../locales/zh-CN.json";
import type { CodexAccount } from "../types/codex";
import { poolStatus } from "../components/codex/CodexServiceAccountDetails";
import { summarizeAccountPoolHealth } from "../components/codex/codexLocalAccessModalModel";
import {
  getCleanupEligibleRevokedPoolAccounts,
  getCodexPoolAccountRevokedKind,
} from "./codexPoolRevokedStatus";

function makeAccount(overrides: Partial<CodexAccount> = {}): CodexAccount {
  return {
    id: "oauth-a",
    email: "member@example.test",
    auth_mode: "oauth",
    tokens: {
      id_token: "id-token",
      access_token: "expired-token",
      refresh_token: "refresh-token",
    },
    created_at: 1,
    last_used: 1,
    ...overrides,
  };
}

function zhT() {
  const i18n = createInstance();
  void i18n.init({
    lng: "zh-CN",
    initAsync: false,
    resources: { "zh-CN": { translation: zh } },
  });
  return i18n.t;
}

test("classifies terminal revoked and deactivated local OAuth accounts while ignoring transient errors", () => {
  assert.equal(getCodexPoolAccountRevokedKind(makeAccount()), null);

  assert.equal(
    getCodexPoolAccountRevokedKind(
      makeAccount({
        requires_reauth: true,
        reauth_reason: "refresh_token_invalidated",
      }),
    ),
    "revoked",
  );

  assert.equal(
    getCodexPoolAccountRevokedKind(
      makeAccount({
        quota_error: {
          code: "token_revoked",
          message: "API 返回错误 401 Unauthorized [error_code:token_revoked]",
          timestamp: 100,
        },
      }),
    ),
    "revoked",
  );

  assert.equal(
    getCodexPoolAccountRevokedKind(
      makeAccount({
        quota_error: {
          code: "account_deactivated",
          message: "API 返回错误 401 Unauthorized [error_code:account_deactivated]",
          timestamp: 100,
        },
      }),
    ),
    "deactivated",
  );

  // Transient 429 / 5xx / generic timeout / refresh_token_reused must NOT be marked revoked.
  for (const nonTerminal of [
    makeAccount({
      quota_error: {
        code: "rate_limit_exceeded",
        message: "API 返回错误 429 Too Many Requests",
        timestamp: 100,
      },
    }),
    makeAccount({
      quota_error: {
        message: "API 返回错误 503 Service Unavailable: timeout",
        timestamp: 100,
      },
    }),
    makeAccount({
      requires_reauth: true,
      reauth_reason: "error_code=refresh_token_reused",
    }),
  ]) {
    assert.equal(getCodexPoolAccountRevokedKind(nonTerminal), null);
  }

  // Non-OAuth, ACP, and official-bound accounts are excluded.
  assert.equal(
    getCodexPoolAccountRevokedKind(
      makeAccount({ auth_mode: "apikey", requires_reauth: true }),
    ),
    null,
  );
  assert.equal(
    getCodexPoolAccountRevokedKind(
      makeAccount({ id: "antigravity-oauth:1", requires_reauth: true }),
    ),
    null,
  );
  assert.equal(
    getCodexPoolAccountRevokedKind(makeAccount({ requires_reauth: true }), {
      officialBound: true,
    }),
    null,
  );
});

test("poolStatus and pool health summary prioritize revoked/deactivated over available or unknown", () => {
  const t = zhT();
  const revoked = makeAccount({
    id: "oauth-revoked",
    requires_reauth: true,
    reauth_reason: "refresh_token_invalidated",
  });
  const deactivated = makeAccount({
    id: "oauth-banned",
    quota_error: {
      code: "account_deactivated",
      message: "API 返回错误 401 [error_code:account_deactivated]",
      timestamp: 100,
    },
  });

  // Even without runtime health (e.g. right after gateway restart) or stale available health,
  // revoked/deactivated accounts must render red error badges instead of available/unknown.
  const staleAvailable = {
    accountId: "oauth-revoked",
    email: revoked.email,
    available: true,
    consecutiveFailures: 0,
    lastSuccessAt: null,
    lastFailureAt: null,
    lastFailureStatus: null,
    lastFailureCategory: null,
    lastFailureMessage: null,
    imageGenerationStatus: "unknown" as const,
    imageGenerationCheckedAt: null,
    schedulerAvailable: true,
    schedulerReason: null,
    schedulerNextRetryAt: null,
    cooldowns: [],
  };

  assert.deepEqual(poolStatus(t, false, undefined, revoked), {
    tone: "error",
    text: zh.codex.apiService.accountHealth.reauthSkipped,
  });
  assert.deepEqual(poolStatus(t, false, staleAvailable, revoked), {
    tone: "error",
    text: zh.codex.apiService.accountHealth.reauthSkipped,
  });
  assert.deepEqual(poolStatus(t, false, undefined, deactivated), {
    tone: "error",
    text: zh.codex.apiService.accountHealth.deactivatedSkipped,
  });
  // Paused remains highest priority.
  assert.deepEqual(poolStatus(t, true, staleAvailable, revoked), {
    tone: "paused",
    text: zh.codex.localAccess.accountPoolHealth.paused,
  });

  const summary = summarizeAccountPoolHealth(
    [revoked, deactivated, makeAccount({ id: "oauth-ok" })],
    ["oauth-revoked", "oauth-banned", "oauth-ok"],
    {
      accountHealth: [staleAvailable],
      accountPoolHealth: [],
      collection: { pausedAccountIds: [], officialAccountBindings: {} },
    },
  );
  assert.equal(summary.total, 3);
  assert.equal(summary.available, 1);
  assert.equal(summary.abnormal, 2);
  assert.equal(summary.authError, 2);
});

test("getCleanupEligibleRevokedPoolAccounts deduplicates and excludes non-OAuth or official-bound members", () => {
  const accounts: CodexAccount[] = [
    makeAccount({
      id: "oauth-revoked",
      requires_reauth: true,
      reauth_reason: "refresh_token_invalidated",
    }),
    makeAccount({
      id: "oauth-banned",
      quota_error: {
        code: "account_deactivated",
        message: "API 返回错误 401 [error_code:account_deactivated]",
        timestamp: 100,
      },
    }),
    makeAccount({
      id: "oauth-bound",
      requires_reauth: true,
      reauth_reason: "refresh_token_invalidated",
    }),
    makeAccount({
      id: "oauth-healthy",
    }),
    makeAccount({
      id: "apikey-1",
      auth_mode: "apikey",
      requires_reauth: true,
    }),
  ];

  const eligible = getCleanupEligibleRevokedPoolAccounts(
    accounts,
    [
      "oauth-revoked",
      "oauth-banned",
      "oauth-revoked",
      "oauth-bound",
      "oauth-healthy",
      "apikey-1",
      "missing-id",
    ],
    { "oauth-bound": "reg-1" },
  );

  assert.deepEqual(
    eligible.map((item) => [item.account.id, item.kind]),
    [
      ["oauth-revoked", "revoked"],
      ["oauth-banned", "deactivated"],
    ],
  );
});
