import assert from "node:assert/strict";
import { createHash, webcrypto } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";
import { createSelectionGuard } from "../extensions/edge/selection.mjs";

const script = (name: string) => readFileSync(new URL("../extensions/edge/" + name, import.meta.url), "utf8");
const root = "chrome-extension://fixture/";
const manifest = JSON.parse(script("manifest.json"));
const auth = "https://auth.openai.com";
const launch = "https://chatgpt.com/codex/desktop-auth?authorize_url=fixture";
const email = "example+one@example.invalid";
const digest = createHash("sha256").update(launch).digest("hex");
type Step = "email" | "password" | "totp";
type Message = { action: string; step?: Step; email?: string | null };
type Reply = { watch?: boolean; last?: Step; ok?: boolean; wait?: boolean; value?: string } | null;
type Native = Message & { digest?: string; incognito?: boolean; visible_email?: string | null };
type Callback = (...args: unknown[]) => unknown;

// Load the actual service worker and port adapter. Each fixture has its own
// extension context, virtual clock, and event listeners. No browser or network.
function fixture(incognito = false) {
  const events: Record<string, Callback> = {};
  const before: Array<{ run: Callback; urls: string[] }> = [];
  const event = (key: string) => ({ addListener(fn: Callback) { events[key] = fn; } });
  const tab = { id: 8, windowId: 2, incognito, active: true, url: auth + "/log-in" };
  const win = { focused: true, incognito };
  const sender = {
    id: "fixture", tab, frameId: 0, documentId: "first", documentLifecycle: "active",
    origin: auth, url: tab.url,
  };
  const state = {
    now: 60000, opened: 0, closed: 0, rollover: false, pause: false,
    calls: [] as Native[], timers: new Map<number, () => void>(),
  };
  let notifyPaused!: () => void;
  const paused = new Promise<void>(resolve => { notifyPaused = resolve; });
  const values = { email, password: "fixture password", totp: "123456" };
  function connectNative(name: string) {
    assert.equal(name, "tools.cockpit.edge");
    state.opened++;
    return {
      onMessage: event("reply"), onDisconnect: event("disconnect"),
      disconnect() { state.closed++; },
      postMessage(request: Native) {
        state.calls.push(structuredClone(request));
        if (state.pause) return notifyPaused();
        if (request.action === "begin_click_session") {
          events.reply({ ok: request.digest === digest && request.incognito === incognito, protocol: 2, email });
        } else if (request.step === "totp" && state.rollover) {
          state.rollover = false;
          events.reply({ ok: false, error: "rollover" });
        } else if (request.action === "get_field" && request.step) {
          events.reply({ ok: true, value: values[request.step] });
        } else {
          events.reply({ ok: false });
        }
      },
    };
  }
  const chrome = {
    runtime: { id: sender.id, onMessage: event("message"), connectNative,
      getURL: (file: string) => root + file, getManifest: () => manifest },
    webRequest: { onBeforeRequest: {
      addListener(run: Callback, filter: { types: string[]; urls: string[] }) {
        assert.equal(filter.types.join(), "main_frame");
        before.push({ run, urls: filter.urls });
      },
    } },
    tabs: {
      get: async () => ({ ...tab }), onRemoved: event("removed"), onDetached: event("detached"),
      onActivated: event("active"), onReplaced: event("replaced"), onUpdated: event("updated"),
    },
    windows: { get: async () => ({ ...win }), onFocusChanged: event("focus") },
  };
  const now = () => state.now;
  vm.runInNewContext(script("auth-worker.mjs").replace(/^import .*;$/m, ""), {
    self: { location: { href: root + manifest.background.service_worker } },
    chrome, crypto: webcrypto, URL, TextEncoder, Date: { now }, createSelectionGuard: () => createSelectionGuard(now),
    setTimeout: (fn: () => void, ms: number) => { state.timers.set(ms, fn); return ms; },
    clearTimeout: (ms: number) => state.timers.delete(ms),
  });
  function start(change: Record<string, unknown> = {}) {
    const details = { method: "GET", frameId: 0, tabId: tab.id, url: launch, ...change };
    for (const { run, urls } of before) {
      if (urls.some(pattern => details.url.startsWith(pattern.replace(/\*$/, "")))) run(details);
    }
  }
  function send(message: Message, change: Record<string, unknown> = {}) {
    return new Promise<Reply>(resolve => {
      if (!events.message(message, { ...sender, ...change }, resolve)) resolve(null);
    });
  }
  async function watch() {
    start();
    assert.equal((await send({ action: "watch" }))?.watch, true);
    assert.deepEqual(state.calls, [{ action: "begin_click_session", digest, incognito }]);
  }
  const field = (step: Step, identity: string | null = null) => send({ action: "fill_click", step, email: identity });
  const ack = (step: Step) => send({ action: "filled", step });
  return { state, sender, events, tab, win, values, start, send, watch, field, ack, paused };
}

test("only setup can check the loaded worker and its native host, without opening a login port", async () => {
  const f = fixture();
  const request = { action: "autofill_status" };
  const options = { id: "fixture", url: root + "setup.html" };
  const replies: unknown[] = [];
  const receive = (reply: unknown) => replies.push(structuredClone(reply));
  for (const invalid of [{ ...options, id: "other" }, f.sender, { ...options, url: options.url + "?other" }]) {
    f.events.message(request, invalid, receive);
  }
  assert.deepEqual(replies, []);
  f.events.message(request, options, receive);
  assert.deepEqual(replies, [{
    script: root + manifest.background.service_worker, version: manifest.version, nativeHost: "tools.cockpit.edge",
  }]);
  assert.equal(f.state.opened, 0);
  await f.watch();
  assert.equal(await f.send(request), null);
  assert.equal((await f.field("email"))?.value, email);
  assert.equal(f.state.opened, 1);
});

test("popup diagnostics are bound to one live tab and never read another credential", async () => {
  for (const incognito of [false, true]) {
    const f = fixture(incognito);
    const status = async (changes = {}) => {
      const tab = { id: f.tab.id, windowId: f.tab.windowId, incognito, ...changes };
      const request = { action: "autofill_status", tab };
      const reply = await f.send(request, { url: root + "setup.html" });
      assert.ok(reply);
      assert.deepEqual(Object.keys(reply).sort(), ["nativeHost", "page", "script", "version"]);
      return (reply as { page?: string }).page;
    };
    assert.equal(await status(), "inactive");
    f.start();
    assert.equal(await status(), "waiting");
    await f.send({ action: "watch" });
    assert.equal(await status(), "checking");
    for (const state of ["offered", "unrecognized", "blocked", "next", "refresh"]) {
      const report = { action: "page_state", state };
      await f.send(report);
      assert.equal(await status(), state);
    }
    for (const change of [{ id: 42 }, { windowId: 77 }, { incognito: !incognito }]) {
      assert.equal(await status(change), "inactive");
    }
    const invalid = { action: "page_state", state: email };
    await f.send(invalid);
    const stale = { action: "page_state", state: "offered" };
    await f.send(stale, { documentId: "retired" });
    assert.equal(await status(), "refresh");
    f.start({ url: auth + "/log-in/password" });
    assert.equal(await status(), "waiting");
    f.state.now += 120000;
    assert.equal(await status(), "inactive");
    assert.equal(f.state.calls.length, 1);
  }
});

test("a direct visit, a subframe or a lookalike desktop link never opens a native port", async () => {
  const f = fixture();
  for (const change of [
    { method: "POST" }, { frameId: 1 }, { tabId: -1 }, { url: auth + "/log-in" },
    { url: launch.replace("https:", "http:") }, { url: launch.replace("chatgpt.com", "chatgpt.com.invalid") },
    { url: launch.replace("chatgpt.com", "name@chatgpt.com") }, { url: launch + "&authorize_url=again" },
    { url: launch.replace("desktop-auth?", "desktop-auth/other?") },
  ]) {
    f.start(change);
    assert.equal(await f.send({ action: "watch" }), null);
  }
  f.start();
  for (const override of [
    { id: "other" }, { frameId: 1 }, { documentLifecycle: "cached" }, { documentId: "" },
    { tab: { ...f.tab, id: 77 } }, { origin: "https://example.invalid" },
  ]) assert.equal(await f.send({ action: "watch" }, override), null);
  assert.equal(f.state.opened, 0);
  f.start({ url: launch + "&modified=1" });
  assert.equal(await f.send({ action: "watch" }), null);
  assert.equal(f.state.closed, 1);
  assert.equal(f.state.calls.length, 1);
});

for (const incognito of [false, true]) {
  test("one port follows a same-document route and a fresh document, private=" + incognito, async () => {
    const f = fixture(incognito);
    await f.watch();
    assert.equal((await f.field("email"))?.value, email);
    assert.equal(await f.field("password", email), null);
    assert.equal((await f.ack("email"))?.ok, true);
    // pushState changes tabs.get().url before the sender URL catches up.
    f.tab.url = auth + "/log-in/password";
    f.events.updated(f.tab.id, { url: f.tab.url }, f.tab);
    assert.equal((await f.field("password", email))?.value, f.values.password);
    assert.equal((await f.ack("password"))?.ok, true);
    f.tab.url = auth + "/mfa-challenge";
    f.start({ url: f.tab.url });
    f.events.updated(f.tab.id, { status: "loading", url: f.tab.url }, f.tab);
    assert.equal(await f.field("totp", email), null);
    f.sender.documentId = "second";
    f.sender.url = f.tab.url;
    assert.equal((await f.send({ action: "watch" }))?.last, "password");
    await f.send({ action: "stop" }, { documentId: "first" });
    assert.equal(await f.send({ action: "fill_click", step: "totp", email }, { documentId: "first" }), null);
    f.state.now = 87000;
    assert.equal((await f.field("totp"))?.wait, true);
    assert.equal(f.state.calls.length, 3);
    f.state.now = 90000;
    f.state.rollover = true;
    assert.equal((await f.field("totp"))?.wait, true);
    assert.equal((await f.field("totp"))?.value, f.values.totp);
    assert.equal((await f.ack("totp"))?.ok, true);
    assert.equal(await f.field("totp"), null);
    assert.equal(f.state.opened, 1);
    assert.equal(f.state.closed, 1);
    assert.equal(f.state.timers.size, 0);
    assert.deepEqual(f.state.calls.slice(1).map(call => call.step), ["email", "password", "totp", "totp"]);
  });

  test("a browser context change invalidates the original selection, private=" + incognito, async () => {
    const f = fixture(incognito);
    await f.watch();
    f.tab.incognito = f.win.incognito = !incognito;
    assert.equal(await f.field("email"), null);
    f.tab.incognito = f.win.incognito = incognito;
    assert.equal(await f.field("email"), null);
    assert.equal(f.state.calls.length, 1);
    assert.equal(f.state.closed, 1);
  });
}

test("password-first waits for visible identity and never accepts a changed account or a repeated field", async () => {
  const f = fixture();
  await f.watch();
  assert.equal((await f.field("password"))?.wait, true);
  assert.equal(f.state.calls.length, 1);
  assert.equal((await f.field("password", email))?.value, f.values.password);
  assert.deepEqual(f.state.calls[1], { action: "get_field", step: "password", visible_email: email });
  assert.equal((await f.ack("password"))?.ok, true);
  assert.equal(await f.field("password", email), null);
  assert.equal(f.state.calls.length, 2);
  for (const [step, identity] of [["password", "other@example.invalid"], ["totp", email]] as const) {
    const g = fixture();
    await g.watch();
    assert.equal(await g.field(step, identity), null);
    assert.equal(await g.field("password", email), null);
    assert.equal(g.state.calls.length, 1);
  }
});

test("navigation, expiry, focus, cancellation and tab lifecycle revoke even after returning", async () => {
  const revoke: Array<(f: ReturnType<typeof fixture>) => void> = [
    f => f.events.updated(f.tab.id, { url: "https://example.invalid/" }, f.tab),
    f => f.events.updated(f.tab.id, { status: "complete" }, {}),
    f => f.events.active({ tabId: 99 }), f => f.events.focus(-1),
    f => f.events.removed(f.tab.id), f => f.events.detached(f.tab.id),
    f => f.events.replaced(42, f.tab.id), f => f.state.timers.get(120000)!(),
    f => { f.state.now += 120000; }, f => { f.state.now--; },
    f => { f.tab.active = false; }, f => { f.win.focused = false; },
    f => { f.tab.url = "https://example.invalid"; }, f => { void f.send({ action: "stop" }); },
  ];
  for (const interrupt of revoke) {
    const f = fixture();
    await f.watch();
    interrupt(f);
    assert.equal(await f.field("email"), null);
    f.win.focused = f.tab.active = true;
    f.tab.url = auth + "/log-in";
    assert.equal(await f.field("email"), null);
    assert.equal(f.state.closed, 1);
    assert.equal(f.state.calls.length, 1);
  }
});

test("a late native response cannot cross navigation, loss of focus, timeout or a new launch", async () => {
  for (const reason of ["navigate", "focus", "timeout", "relaunch", "disconnect"]) {
    const f = fixture();
    await f.watch();
    f.state.pause = true;
    const pending = f.field("password", email);
    await f.paused;
    assert.equal(f.state.calls.length, 2);
    if (reason === "navigate") f.start({ url: auth + "/log-in/password" });
    if (reason === "focus") f.events.focus(-1);
    if (reason === "timeout") f.state.timers.get(5000)!();
    if (reason === "relaunch") f.start();
    if (reason === "disconnect") f.events.disconnect();
    f.events.reply({ ok: true, value: f.values.password });
    assert.equal(await pending, null);
    assert.equal(await f.field("password", email), null);
  }
});

test("a slow initial authorization cannot reattach the document retired by navigation", async () => {
  const f = fixture();
  f.start();
  f.state.pause = true;
  const watch = f.send({ action: "watch" });
  await f.paused;
  assert.equal(f.state.calls[0]?.action, "begin_click_session");
  f.start({ url: auth + "/log-in/password" });
  f.events.reply({ ok: true, protocol: 2, email });
  assert.equal(await watch, null);
  f.state.pause = false;
  assert.equal(await f.field("password", email), null);
  assert.equal(f.state.calls.length, 1);
});

test("a code delayed into the final seconds or a later time period is discarded", async () => {
  for (const now of [87000, 90000]) {
    const f = fixture();
    await f.watch();
    assert.equal((await f.field("password", email))?.value, f.values.password);
    assert.equal((await f.ack("password"))?.ok, true);
    f.state.pause = true;
    const code = f.field("totp");
    await f.paused;
    f.state.now = now;
    f.events.reply({ ok: true, value: f.values.totp });
    assert.equal(await code, null);
    assert.equal(f.state.closed, 1);
  }
});

test("the content script has no page messaging, native, storage or submission interface", () => {
  const content = script("content.js");
  assert.equal(manifest.externally_connectable, undefined);
  assert.equal(manifest.content_scripts[0].world, "ISOLATED");
  assert.doesNotMatch(content, /postMessage|onMessage|connectNative|sendNativeMessage|\.storage\b|localStorage|sessionStorage/);
  assert.doesNotMatch(content, /addEventListener\(["']message|\.click\(|\.submit\(|\.requestSubmit\(/);
});

for (const incognito of [false, true]) {
  test("a stalled challenge can be reopened once after password acknowledgement, private=" + incognito, async () => {
    const f = fixture(incognito);
    await f.watch();
    const retry = () => f.send({ action: "resume_challenge" });
    const challenge = auth + "/mfa-challenge/" + "a".repeat(32);
    f.tab.url = challenge;
    assert.equal(await retry(), null);
    f.tab.url = auth + "/log-in/password";
    assert.ok(await f.field("password", email));
    f.tab.url = challenge;
    assert.equal(await retry(), null);
    assert.ok(await f.ack("password"));
    for (const path of ["/log-in/password", "/mfa-challenge/short", "/mfa-challenge/" + "x".repeat(32)]) {
      f.tab.url = auth + path;
      assert.equal(await retry(), null);
    }
    f.tab.url = challenge;
    assert.equal(await f.send({ action: "resume_challenge" }, { documentId: "retired" }), null);
    assert.deepEqual({ ...await retry() }, { ok: true });
    assert.equal(await retry(), null);
    assert.equal(f.state.calls.length, 2);
    f.start({ url: challenge });
    f.sender.documentId = "fresh";
    f.sender.url = challenge;
    assert.equal((await f.send({ action: "watch" }))?.last, "password");
    assert.equal(await retry(), null);
    assert.equal((await f.field("totp"))?.value, f.values.totp);
    assert.ok(await f.ack("totp"));
  });
}
test("a stale password form offers one gesture-only recovery and never replays a submission", async () => {
  for (const mode of ["stuck", "new-document", "normal", "sms", "hidden", "route-change", "late-field", "lost-focus", "expired"]) {
    let now = 0, shown = false, otp = false, focused = true;
    let tick!: () => Promise<void>;
    let click!: (e: { isTrusted: boolean }) => Promise<void>;
    const requests: string[] = [], navigations: string[] = [];
    const route = auth + "/mfa-challenge/" + "a".repeat(32);
    const location = Object.assign(new URL(auth + "/log-in/password"), {
      replace: (url: string) => navigations.push(url),
    });
    const input = (disabled: boolean) => ({
      getClientRects: () => [1], checkVisibility: () => true, matches: () => disabled,
    });
    const password = input(true);
    const document = {
      visibilityState: "visible", hasFocus: () => focused, title: "查看你的身份验证器应用",
      addEventListener() {},
      documentElement: { append: () => { shown = true; } },
      querySelectorAll: (selector: string) => selector.includes("textarea") && otp ? [password, input(false)] : [password],
      createElement: () => ({
        isConnected: true, style: {}, attachShadow: () => ({ append() {} }), remove: () => { shown = false; },
        addEventListener: (_type: string, listener: typeof click) => { click = listener; },
      }),
    };
    const navigator = { language: "zh", userActivation: { isActive: true } };
    vm.runInNewContext(script("content.js"), {
      Date: { now: () => now }, location, document, navigator, window: { addEventListener() {} },
      setTimeout: (fn: typeof tick) => { tick = fn; }, clearTimeout() {},
      cockpitLoginFields: () => ({
        snapshot: () => location.href === route ? null : { step: "password", email, fields: [password] },
        fill: () => true,
      }),
      chrome: { runtime: { sendMessage: async ({ action }: Message) => {
        if (action === "page_state") return null;
        requests.push(action);
        if (action === "watch") return { watch: true, last: mode === "new-document" ? "password" : null };
        if (action === "fill_click") return { step: "password" };
        if (action === "resume_challenge" && mode === "late-field") otp = true;
        return { ok: true };
      } } },
    });
    await new Promise(resolve => setImmediate(resolve));
    assert.deepEqual(requests, ["watch"]);
    if (mode !== "new-document") {
      assert.ok(shown);
      await click({ isTrusted: true });
      assert.deepEqual(requests, ["watch", "fill_click", "filled"]);
    }
    location.href = route;
    if (mode === "sms") document.title = "Check your phone";
    if (mode === "hidden") document.visibilityState = "hidden";
    await tick();
    now = 11999;
    await tick();
    assert.equal(shown, false);
    if (mode === "normal") otp = true;
    now = 12001;
    await tick();
    if (["normal", "sms", "hidden", "new-document"].includes(mode)) {
      assert.equal(shown, false, mode);
      continue;
    }
    assert.equal(shown, true, mode);
    await click({ isTrusted: false });
    navigator.userActivation.isActive = false;
    await click({ isTrusted: true });
    assert.ok(!requests.includes("resume_challenge"));
    navigator.userActivation.isActive = true;
    if (mode === "route-change") location.pathname = "/log-in";
    if (mode === "lost-focus") focused = false;
    if (mode === "expired") { now = 120000; await tick(); }
    await click({ isTrusted: true });
    await click({ isTrusted: true });
    assert.deepEqual(navigations, mode === "stuck" ? [route] : [], mode);
    assert.equal(requests.filter(s => s === "fill_click").length, 1);
  }
});

test("legacy automatic field requests cannot use a click-only session", async () => {
  const f = fixture();
  await f.watch();
  assert.equal(await f.send({ action: "field", step: "email", email: null }), null);
  assert.equal(f.state.calls.length, 1);
  assert.equal((await f.field("email"))?.value, email);
});
