import assert from "node:assert/strict";
import test from "node:test";
import { CODEX_ACCOUNT_DISPLAY_CACHE, type CodexAccount } from "../types/codex";
import { toCodexAccountDisplayCache } from "./codexProxyCache";
import { filterSavedCodexLogins, isSavedCodexLogin, resolveSavedCodexLogin, resolveSavedCodexLogins, savedCodexLoginChoices } from "./codexSavedLogin";

const pending = {
  id: "pending", email: "demo+tag@example.invalid", authorization_status: "pending",
  account_password: "fixture-password", two_factor_secret: "fixture-key",
  account_note: "private-message", tokens: { access_token: "", id_token: "" },
} as CodexAccount;
const active = {
  ...pending, id: "active", authorization_status: undefined,
  email: "other@example.invalid", tokens: { access_token: "fixture-access", id_token: "fixture-id" },
};

test("saved email and group searches do not index secrets, notes or tokens", () => {
  const choices = savedCodexLoginChoices([pending, active], [
    { id: "one", name: "Work", accountIds: ["pending", "active"] },
    { id: "two", name: "项目", accountIds: ["active"] },
  ]);
  assert.deepEqual(choices, [
    { id: "pending", email: pending.email, groups: ["Work"] },
    { id: "active", email: active.email, groups: ["Work", "项目"] },
  ]);
  for (const query of ["fixture", "private-message", "pending"]) {
    assert.deepEqual(filterSavedCodexLogins(choices, query), []);
  }
  assert.equal(filterSavedCodexLogins(choices, " WORK ").length, 2);
  assert.deepEqual(filterSavedCodexLogins(choices, "项目"), [choices[1]]);
  assert.deepEqual(filterSavedCodexLogins(choices, " DEMo+taG@ "), [choices[0]]);
  assert.equal(filterSavedCodexLogins(choices, " "), choices);
});

test("a persisted display snapshot contains no login details and cannot become a live choice", () => {
  const details = {
    ...active, mail_url: "https://example.invalid/fixture-mail", phone_number: "fixture-phone",
    egress_proxy_url: "http://fixture-proxy.invalid", openai_api_key: "fixture-api",
    tokens: { ...active.tokens, refresh_token: "fixture-refresh" },
  };
  const serialized = JSON.stringify(toCodexAccountDisplayCache(details));
  assert.doesNotMatch(serialized, /fixture-|private-message|account_password|two_factor_secret|account_note|mail_url|phone_number|egress_proxy_url|openai_api_key/);
  const restored = JSON.parse(serialized);
  assert.equal(restored.email, active.email);
  assert.deepEqual(savedCodexLoginChoices([restored], []), []);
  assert.equal(resolveSavedCodexLogin([restored], active), null);
  assert.equal(resolveSavedCodexLogin([active], restored), active);
});

test("display cache, API, personal token, web session and other providers are never login choices", () => {
  for (const change of [
    { email: "unavailable" }, { email: " " }, { id: "" }, { auth_mode: "apikey" },
    { email: "user@domain.invalid\0extra" }, { email: "email@example.invalid----password" },
    { email: "user@domain..invalid" }, { email: "user@.domain.invalid" },
    { email: "user@domain.invalid." }, { email: "user@domain\u0085.invalid" },
    { id: "not/a/local/id" }, { id: "test\\id" }, { id: "bad:id" },
    { id: " test" }, { id: "test\taccount" },
    { [CODEX_ACCOUNT_DISPLAY_CACHE]: true }, { agent_identity: { agent_runtime_id: "fixture" } },
    { api_provider_id: "cockpit_chatgpt_plan" }, { token_source_mode: "chatgpt_web_session" },
    { tokens: { access_token: "at-fixture" } }, { upstream_grok_account_id: "other" },
    { id: "codex_grok_fixture" }, { account_password: "", two_factor_secret: "" },
  ]) {
    assert.equal(isSavedCodexLogin({ ...active, ...change } as CodexAccount), false);
  }
  assert.equal(isSavedCodexLogin({ ...pending, account_password: "", two_factor_secret: "" }), true);
});

test("refresh resolves by ID and email together, including when two workspaces share an address", () => {
  const same = { ...active, email: pending.email };
  const choice = { id: pending.id, email: pending.email.toUpperCase() };
  assert.equal(resolveSavedCodexLogin([same, pending], choice), pending);
  assert.equal(resolveSavedCodexLogin([same], choice), null);
  assert.equal(resolveSavedCodexLogin([{ ...pending, email: active.email }], choice), null);
  assert.equal(resolveSavedCodexLogin([{ ...pending, auth_mode: "apikey" } as CodexAccount], choice), null);
  const fresh = { ...pending, account_password: "updated" };
  assert.equal(resolveSavedCodexLogin([fresh], choice), fresh);
});

test("selection follows native mailbox equality even when a fuzzy search returns both addresses", () => {
  const first = { ...pending, email: "Équipe@example.invalid" };
  const second = { ...active, email: "équipe@example.invalid" };
  const choices = savedCodexLoginChoices([first, second], []);
  assert.equal(filterSavedCodexLogins(choices, "équipe").length, 2);
  assert.ok(choices.every(choice => choice.ordinal === undefined));
  assert.equal(resolveSavedCodexLogin([first], { id: first.id, email: second.email }), null);
  assert.equal(resolveSavedCodexLogin([first], { id: first.id, email: "ÉQUIPE@example.invalid" }), first);
});

test("batch selection preserves row order and refuses changed, missing or ambiguous IDs", () => {
  const rows = Array.from({ length: 1500 }, (_, n) => ({
    ...pending, email: `user+${n}@example.invalid`, id: `row-${n}`,
  }));
  const selected = rows.map(({ id, email }) => ({ id, email: email.toUpperCase() }));
  const changed = [...rows].reverse();
  changed.push({ ...rows[2], email: "replacement@example.invalid" });
  changed.splice(changed.indexOf(rows[0]), 1);
  changed[changed.indexOf(rows[1])] = { ...rows[1], email: "changed@example.invalid" };
  const resolved = resolveSavedCodexLogins(changed, selected);
  assert.deepEqual(resolved.slice(0, 3), [null, null, null]);
  assert.equal(resolved.length, rows.length);
  assert.ok(resolved.slice(3).every((row, n) => row === rows[n + 3]));
});

test("ambiguous local IDs cannot be selected or resolved even when only one row is eligible", () => {
  const choice = { id: pending.id, email: pending.email };
  for (const collision of [pending, { ...active, id: pending.id },
    { ...pending, auth_mode: "apikey" } as CodexAccount]) {
    const accounts = [collision, pending, active];
    assert.deepEqual(savedCodexLoginChoices(accounts, []), [{ id: active.id, email: active.email, groups: [] }]);
    assert.equal(resolveSavedCodexLogin(accounts, choice), null);
  }
});
