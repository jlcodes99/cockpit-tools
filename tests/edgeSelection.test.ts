import assert from "node:assert/strict";
import test from "node:test";
import { createSelectionGuard, bindSelectionLifetime } from "../extensions/edge/selection.mjs";

const page = {
  url: "https://auth.openai.com/", tabId: 25, windowId: 4, documentId: "d1",
  frameId: 0, incognito: true, active: true, focused: true,
};

for (const incognito of [true, false]) {
  test("one selection follows confirmed steps, including same-document transitions, private=" + incognito, () => {
    const guard = createSelectionGuard();
    const first = { ...page, incognito };
    const next = { ...first, documentId: "d2" };
    assert.equal(guard.select(first, "selection-a"), true);
    const email = guard.begin(first, "email");
    assert.ok(email);
    assert.equal(guard.finish(first, email), true);
    assert.equal(guard.begin(first, "email"), null);
    assert.equal(guard.navigate(next), true);
    assert.equal(guard.begin(first, "password", true), null);
    assert.equal(guard.begin(next, "password"), null);
    const password = guard.begin(next, "password", true);
    assert.ok(password);
    assert.equal(guard.begin(next, "password", true), null);
    assert.equal(guard.finish(next, password, true), true);
    const otp = guard.begin(next, "totp", true);
    assert.ok(otp);
    assert.equal(guard.finish(next, otp, true), true);
    assert.equal(guard.begin(next, "totp", true), null);
    assert.equal(guard.navigate(next), false);
  });
}

test("a late result cannot cross accounts, navigations or a revoked selection", () => {
  const guard = createSelectionGuard();
  guard.select(page, "a");
  const old = guard.begin(page, "password", true);
  guard.select(page, "b");
  const fresh = guard.begin(page, "password", true);
  assert.equal(guard.finish(page, old, true), false);
  assert.equal(guard.finish(page, fresh, true), true);
  const otp = guard.begin(page, "totp", true);
  const other = { ...page, documentId: "new" };
  guard.navigate(other);
  assert.equal(guard.finish(other, otp, true), false);
  const current = guard.begin(other, "totp", true);
  guard.clear();
  assert.equal(guard.finish(other, current, true), false);
});

test("wrong account, unrelated fields, expired selection and backwards clock fail closed", () => {
  let now = 1000;
  const guard = createSelectionGuard(() => now);
  guard.select(page, "a");
  assert.equal(guard.begin(page, "recovery-code", true), null);
  assert.equal(guard.begin(page, "password", false), null);
  assert.equal(guard.begin(page, "password", true), null);
  for (const delta of [-1, 120000]) {
    guard.select(page, "a");
    const pending = guard.begin(page, "password", true);
    now += delta;
    assert.equal(guard.finish(page, pending, true), false);
  }
  guard.select(page, "a");
  const pending = guard.begin(page, "password", true);
  assert.equal(guard.finish(page, pending, false), false);
  assert.equal(guard.begin(page, "totp", true), null);
});

test("untrusted origins, subframes and changes of focus or browser context cancel a pending action", () => {
  const changes = [
    { tabId: 26 }, { windowId: 5 }, { incognito: false }, { active: false },
    { focused: false }, { frameId: 1 }, { documentId: "" },
    ...["http://auth.openai.com", "https://auth.openai.com.example.org", "https://example.org",
      "https://user@auth.openai.com", "https://auth.openai.com:8443", "about:blank",
      "blob:https://auth.openai.com/id"].map(url => ({ url })),
  ];
  for (const change of changes) {
    const guard = createSelectionGuard();
    assert.equal(guard.select(page, "selection"), true);
    const request = guard.begin(page, "password", true);
    const changed = { ...page, ...change };
    assert.equal(guard.finish(changed, request, true), false);
    assert.equal(guard.finish(page, request, true), false);
    if (!("windowId" in change || "tabId" in change || "incognito" in change)) {
      assert.equal(guard.select(changed, "selection"), false);
    }
  }
});

test("browser events revoke pending selections even if the original tab becomes active again", () => {
  type Listener = (...args: unknown[]) => void;
  const events: Record<string, Listener> = {};
  const event = (name: string) => ({ addListener: (handler: Listener) => { events[name] = handler; } });
  const guard = createSelectionGuard();
  bindSelectionLifetime({
    tabs: { onActivated: event("active"), onRemoved: event("removed"),
      onDetached: event("moved"), onReplaced: event("replaced") },
    windows: { onFocusChanged: event("focus") },
  }, guard);
  for (const interrupt of [
    () => events.active({ tabId: 9, windowId: 4 }),
    () => events.removed(25), () => events.moved(25),
    () => events.replaced(44, 25), () => events.focus(-1),
  ]) {
    guard.select(page, "selection");
    const request = guard.begin(page, "password", true);
    interrupt();
    events.active(page);
    events.focus(page.windowId);
    assert.equal(guard.finish(page, request, true), false);
  }
  guard.select(page, "selection");
  const original = guard.begin(page, "password", true);
  events.removed(999);
  events.active(page);
  events.focus(page.windowId);
  assert.equal(guard.finish(page, original, true), true);
});
