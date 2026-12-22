import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const source = readFileSync(new URL("../extensions/edge/login-fields.js", import.meta.url), "utf8");
const origin = "https://auth.openai.com";
const email = "fixture+local@example.invalid";
const other = "another@example.invalid";
const digits = "001234";

// Exercise the shared script without a browser, network, clipboard or account store.
// A write has to go through the input prototype and every dispatched event is recorded.
function page(path: string, text = "") {
  const forbidden = () => assert.fail("A fill must never click or submit");
  const form = {
    action: origin + path, hasAttribute: (name: string) => name === "action",
    submit: forbidden, requestSubmit: forbidden, click: forbidden,
  };
  const inputs: Input[] = [];
  class Input {
    private content = "";
    get value() { return this.content; }
    set value(value: string) { this.content = value; }
    events: string[] = [];
    type = "text";
    id = "";
    name = "";
    autocomplete = "";
    inputMode = "";
    maxLength = -1;
    label = "";
    form = form;
    isConnected = true;
    hidden = false;
    disabled = false;
    readOnly = false;
    parentElement = { tagName: "DIV" };
    covered = false;
    style = { opacity: "1", visibility: "visible", pointerEvents: "auto" };
    left = inputs.length * 50;
    constructor(attrs: Partial<Input>) { Object.assign(this, attrs); inputs.push(this); }
    closest() { return this.hidden ? this : null; }
    matches() { return this.disabled || this.readOnly; }
    getAttribute(name: string) { return name === "aria-label" ? this.label : null; }
    getBoundingClientRect() {
      return { left: this.left, top: 10, bottom: 40, right: this.left + 40, width: 40, height: 30 };
    }
    click = forbidden;
    onInput = () => {};
    dispatchEvent(event: Event) {
      assert.equal(event.bubbles, true);
      assert.ok(["input", "change"].includes(event.type));
      this.events.push(event.type);
      if (event.type === "input") this.onInput();
      return true;
    }
  }
  const state = { now: 60_000, focused: true, framed: false };
  const window = { get top(): object { return state.framed ? {} : this; } };
  const document = {
    body: { innerText: text }, visibilityState: "visible", hasFocus: () => state.focused,
    querySelectorAll: (selector: string) => selector === "input" ? inputs : [],
    elementFromPoint: (x: number) => {
      const hit = inputs.find(i => !i.covered && x >= i.left && x < i.left + 40);
      return hit?.style.pointerEvents === "none" ? hit.parentElement : hit;
    },
  };
  const location = new URL(path, origin);
  const api = vm.runInNewContext(`(${source})()`, {
    URL, window, location, document, Event, HTMLInputElement: Input,
    innerHeight: 600, innerWidth: 800, getComputedStyle: (input: Input) => input.style,
    Date: { now: () => state.now },
  });
  const splitCode = () => Array.from({ length: 6 }, () => new Input({ maxLength: 1, inputMode: "numeric" }));
  return { api, state, location, document, form, inputs, Input, splitCode };
}

test("a designated email is filled once, without overwriting user input or submitting", () => {
  const { api, Input } = page("/log-in");
  const field = new Input({ autocomplete: "username" });
  assert.equal(api.inspect().step, "email");
  assert.equal(api.fill("email", other, email), false);
  assert.equal(api.fill("password", "fixture", email), false);
  assert.equal(api.fill("email", email, email), true);
  assert.equal(field.value, email);
  assert.equal(api.fill("email", email, email), true);
  assert.deepEqual(field.events, ["input", "change"]);
  field.value = other;
  assert.equal(api.fill("email", email, email), false);
  assert.equal(field.value, other);
});

test("hinted password page waits for an inert-looking but visible account display", () => {
  for (const mode of ["readOnly", "disabled"] as const) {
    const { Input, api } = page("/log-in/password", "输入密码\n电子邮件地址\n编辑\n密码\n继续");
    const password = new Input({ type: "password", autocomplete: "current-password" });
    assert.equal(api.inspect().email, null);
    assert.equal(api.fill("password", "fixture", email, true), false);
    const identity = new Input({ name: "username", value: email, [mode]: true });
    identity.style.pointerEvents = "none";
    assert.deepEqual({ ...api.inspect() }, { step: "password", email });
    assert.equal(api.fill("password", "fixture", other, true), false);
    assert.equal(api.fill("password", "fixture", email, true), true);
    assert.equal(password.value, "fixture");
    assert.deepEqual(identity.events, []);
  }
});

test("hidden or obscured display-only addresses and non-interactive passwords cannot authorize a write", () => {
  for (const kind of ["hidden", "covered", "body", "password", "editable", "different"]) {
    const { Input, api } = page("/log-in/password");
    const identity = new Input({ type: "email", value: kind === "different" ? other : email,
      readOnly: kind !== "editable", covered: kind === "covered", hidden: kind === "hidden" });
    identity.style.pointerEvents = "none";
    if (kind === "body") identity.parentElement.tagName = "BODY";
    const password = new Input({ type: "password" });
    if (kind === "password") password.style.pointerEvents = "none";
    assert.equal(api.fill("password", "fixture", email, true), false, kind);
    assert.deepEqual(password.events, []);
  }
});

test("a password stays out of inspection results and cannot overwrite a populated field", () => {
  const { api, Input } = page("/log-in/password", email.toUpperCase());
  const field = new Input({ type: "password" });
  assert.deepEqual({ ...api.inspect() }, { step: "password", email: email.toUpperCase() });
  for (const value of ["", "line\nbreak", "null\0byte", "return\r"]) {
    assert.equal(api.fill("password", value, email), false);
  }
  assert.equal(api.fill("password", "fixture", email), true);
  assert.equal(api.inspect(), null);
  assert.equal(api.fill("password", "replacement", email), false);
  assert.equal(field.value, "fixture");
  assert.deepEqual(field.events, ["input", "change"]);
});

test("an origin, document, focus or account change between inspection and fill blocks a write", () => {
  type Fixture = ReturnType<typeof page>;
  const changes: ((p: Fixture) => void)[] = [
    p => { p.state.framed = true; }, p => { p.state.focused = false; },
    p => { p.document.visibilityState = "hidden"; },
    p => { p.document.body.innerText = other; },
    p => { p.document.body.innerText = email + " " + other; },
    p => { p.form.action = "https://example.invalid/submit"; },
    ...["http://auth.openai.com/log-in", "https://auth.openai.com:8443/log-in",
      "https://auth.openai.com.example.invalid/log-in", "https://user@auth.openai.com/log-in",
      origin + "/create-account", origin + "/reset-password", origin + "/log-in/new-password"]
      .map(href => (p: Fixture) => { p.location.href = href; }),
  ];
  for (const change of changes) {
    const p = page("/log-in/password", email);
    const field = new p.Input({ type: "password" });
    assert.equal(p.api.inspect().step, "password");
    change(p);
    assert.equal(p.api.fill("password", "fixture", email), false);
    assert.equal(field.value, "");
    assert.deepEqual(field.events, []);
  }
});

test("hidden, covered, disabled, new, ambiguous and offscreen password fields are excluded", () => {
  for (const attrs of [
    { hidden: true }, { covered: true }, { disabled: true }, { isConnected: false }, { left: 900 },
    { autocomplete: "new-password" }, { name: "confirmPassword" }, { id: "reset-password" },
    { style: { opacity: "0", visibility: "visible", pointerEvents: "auto" } },
  ]) {
    const { api, Input } = page("/log-in", email);
    const field = new Input({ type: "password", ...attrs });
    assert.equal(api.inspect(), null);
    assert.equal(api.fill("password", "fixture", email), false);
    assert.equal(field.value, "");
  }
  for (const type of ["password", "email"]) {
    const { api, Input } = page("/log-in", email);
    new Input({ type });
    new Input({ type });
    assert.equal(api.inspect(), null);
  }
});

test("a one-time-code hint alone cannot authorize email, SMS or recovery challenges", () => {
  for (const text of [
    "Enter a verification code", "Check your email", "Enter your backup code",
    "我们已发送短信，请输入验证码", "查看收件箱", "输入恢复码",
    "SMS code. Use an authenticator instead", "Email code. Use an authenticator instead",
    "Code sent to your email. Switch to authenticator",
  ]) {
    const { api, Input } = page("/mfa-challenge", text);
    const field = new Input({ autocomplete: "one-time-code" });
    assert.equal(api.inspect(), null, text);
    assert.equal(api.fill("totp", digits, email), false, text);
    assert.equal(field.value, "");
  }
});

test("a challenge ID requires a visible authenticator prompt, not just a numeric box", () => {
  const route = "/mfa-challenge/" + "a123".repeat(8);
  for (const suffix of ["", "/", "?from=login"]) {
    const p = page(route + suffix, "查看你的身份验证器应用");
    const field = new p.Input({ autocomplete: "one-time-code" });
    assert.equal(p.api.inspect()?.step, "totp");
    assert.equal(p.api.fill("totp", digits, email), true);
    assert.equal(field.value, digits);
  }
  const split = page(route, "Authenticator app");
  const boxes = split.splitCode();
  assert.equal(split.api.fill("totp", digits, email), true);
  assert.equal(boxes.map(box => box.value).join(""), digits);
  for (const text of ["", "输入验证码", "邮箱验证码，改用身份验证器", "手机验证码", "SMS code. Use authenticator instead"]) {
    const p = page(route, text);
    const input = new p.Input({ name: "totp", autocomplete: "one-time-code" });
    assert.equal(p.api.inspect(), null);
    assert.equal(p.api.fill("totp", digits, email), false);
    assert.deepEqual(input.events, []);
  }
  for (const path of [route + "/reset", route.slice(0, -1), route + "a", route.replace("a", "z")]) {
    const p = page(path, "Authenticator app");
    new p.Input({ autocomplete: "one-time-code" });
    assert.equal(p.api.inspect(), null);
  }
});

test("a single authenticator field rejects mismatches, malformed values and the last three seconds", () => {
  const { api, Input, state } = page("/mfa-challenge", email);
  const field = new Input({ autocomplete: "one-time-code", label: "身份验证器" });
  assert.equal(api.inspect().step, "totp");
  assert.equal(api.fill("totp", digits, other), false);
  for (const value of ["12345", "1234567", "123 45", "nototp"]) {
    assert.equal(api.fill("totp", value, email), false);
  }
  for (state.now of [87_000, 89_999]) assert.equal(api.fill("totp", digits, email), false);
  assert.equal(field.value, "");
  state.now = 90_000;
  assert.equal(api.fill("totp", digits, email), true);
  assert.equal(field.value, digits);
  assert.deepEqual(field.events, ["input", "change"]);
});

test("six boxes must be empty, visible and share one form, with leading zeros preserved", () => {
  for (const kind of ["partial", "separate", "covered", "short", "valid"]) {
    const { api, splitCode, inputs } = page("/mfa-challenge", "Authenticator app");
    const boxes = splitCode();
    if (kind === "partial") boxes[3].value = "7";
    if (kind === "separate") boxes[3].form = { ...boxes[3].form };
    if (kind === "covered") boxes[3].covered = true;
    if (kind === "short") inputs.pop();
    assert.equal(api.fill("totp", digits, email), kind === "valid");
    if (kind === "valid") {
      assert.equal(boxes.map(box => box.value).join(""), digits);
      for (const box of boxes) assert.deepEqual(box.events, ["input", "change"]);
    } else {
      for (const box of boxes) assert.deepEqual(box.events, []);
    }
  }
});

test("focus, account, navigation and expiry changes inside input events stop subsequent boxes", () => {
  const interrupt: ((p: ReturnType<typeof page>) => void)[] = [
    p => { p.state.focused = false; },
    p => { p.document.visibilityState = "hidden"; },
    p => { p.document.body.innerText = other; },
    p => { p.location.pathname = "/log-in"; },
    p => { p.state.now = 87_000; },
  ];
  for (const change of interrupt) {
    const p = page("/mfa-challenge", "Authenticator app");
    const boxes = p.splitCode();
    boxes[0].onInput = () => change(p);
    assert.equal(p.api.fill("totp", digits, email), false);
    for (const box of boxes.slice(1)) assert.equal(box.value, "");
  }
});

test("a split code stops on a changed account, challenge, field set or time period", () => {
  for (const change of ["identity", "removed", "channel", "next-period", "replaced", "erased"]) {
    const p = page("/mfa-challenge", "Authenticator app");
    const identity = new p.Input({ name: "email-address", value: email });
    const boxes = p.splitCode();
    boxes[0].onInput = () => {
      if (change === "identity") identity.value = other;
      if (change === "removed") identity.hidden = true;
      if (change === "channel") p.document.body.innerText = "SMS code";
      if (change === "next-period") p.state.now += 30_000;
      if (change === "replaced") p.inputs.splice(2, 1);
      if (change === "erased") boxes[0].value = "";
    };
    assert.equal(p.api.fill("totp", digits, email, true), false, change);
    for (const box of boxes.slice(1)) assert.deepEqual(box.events, [], change);
  }
});

test("an account edit revokes the selection even while the initial check is pending", async () => {
  const content = readFileSync(new URL("../extensions/edge/content.js", import.meta.url), "utf8");
  for (const pending of [true, false]) {
    const p = page("/log-in");
    const identity = new p.Input({ name: "email-address" });
    const calls: string[] = [];
    let edit!: (event: { target: object; isTrusted: boolean }) => void;
    let ready!: (value: { watch: boolean }) => void;
    const watch = new Promise(resolve => { ready = resolve; });
    const document = { ...p.document, documentElement: { append() {} },
      createElement: () => ({ style: {}, isConnected: true, attachShadow: () => ({ append() {} }),
        addEventListener() {}, remove() {} }),
      addEventListener: (name: string, listener: typeof edit) => {
      if (name === "input") edit = listener;
    } };
    vm.runInNewContext(content, {
      cockpitLoginFields: () => p.api, document, HTMLInputElement: p.Input, location: p.location, navigator: { language: "en" },
      window: { addEventListener() {} }, setTimeout: () => 1, clearTimeout() {},
      chrome: { runtime: { sendMessage: async ({ action }: { action: string }) => {
        if (action === "page_state") return null;
        calls.push(action);
        if (action === "watch") return watch;
        if (action === "fill_click") return { wait: true };
        return null;
      } } },
    });
    edit({ target: identity, isTrusted: false });
    if (!pending) {
      ready({ watch: true });
      await new Promise(resolve => setImmediate(resolve));
    }
    edit({ target: identity, isTrusted: true });
    if (pending) ready({ watch: true });
    await new Promise(resolve => setImmediate(resolve));
    assert.deepEqual(calls, ["watch", "stop"]);
    assert.equal(identity.value, "");
  }
});

async function clickPage(path = "/log-in") {
  const p = page(path);
  const input = new p.Input({ type: "email" });
  const activation = { isActive: true };
  const calls: string[] = [];
  type Click = (event: { isTrusted: boolean; detail?: number }) => Promise<void>;
  let click!: Click, tick!: () => Promise<void>;
  let button: { textContent?: string } | null = null;
  const states: string[] = [];
  const hooks = { onRequest() {} };
  const document = {
    ...p.document, addEventListener() {}, documentElement: { append() {} },
    createElement: () => ({
      style: {}, isConnected: true,
      attachShadow: () => ({ append(child: object) { button = child; } }),
      remove() { this.isConnected = false; button = null; },
      addEventListener(_type: string, handler: Click) { click = handler; },
    }),
  };
  vm.runInNewContext(readFileSync(new URL("../extensions/edge/content.js", import.meta.url), "utf8"), {
    cockpitLoginFields: () => p.api, document, HTMLInputElement: p.Input, location: p.location,
    navigator: { language: "en", userActivation: activation }, Date: { now: () => p.state.now },
    window: { addEventListener() {} }, clearTimeout() {}, setTimeout(fn: typeof tick) { tick = fn; },
    chrome: { runtime: { sendMessage: async (message: Record<string, string>) => {
      if (message.action === "page_state") {
        assert.deepEqual(Object.keys(message).sort(), ["action", "state"]);
        states.push(message.state);
        return null;
      }
      calls.push(message.action);
      if (message.action === "watch") return { watch: true, last: null };
      if (message.action === "fill_click") {
        assert.deepEqual(Object.keys(message).sort(), ["action", "email", "step"]);
        hooks.onRequest();
        const step = message.step;
        return { step, email, issued: p.state.now, value: step === "email" ? email : step === "totp" ? digits : "fixture" };
      }
      return { ok: true };
    } } },
  });
  await new Promise(resolve => setImmediate(resolve));
  return { ...p, input, calls, states, hooks, activation, tick: () => tick(), click: () => click,
    label: () => button?.textContent };
}

test("an intermediate OAuth document waits for the actual sign-in page before claiming the session", async () => {
  const p = await clickPage("/oauth/authorize?state=fixture");
  await p.tick();
  assert.deepEqual(p.calls, []);
  assert.equal(p.label(), undefined);
  p.location.pathname = "/log-in-or-create-account";
  await p.tick();
  assert.deepEqual(p.calls, ["watch"]);
  assert.deepEqual(p.states, ["offered"]);
  assert.equal(p.input.value, "");
  await p.click()({ isTrusted: true });
  assert.equal(p.input.value, email);
});

test("the popup receives deduplicated state changes without any input contents", async () => {
  const p = await clickPage("/log-in-or-create-account");
  p.input.covered = true;
  await p.tick();
  await p.tick();
  p.input.covered = false;
  p.input.value = other;
  await p.tick();
  p.input.value = "";
  await p.tick();
  await p.tick();
  assert.deepEqual(p.states, ["offered", "unrecognized", "blocked", "offered"]);
  assert.deepEqual(p.calls, ["watch"]);
});

test("the combined login and signup entry offers email only after a trusted click", async () => {
  for (const path of ["/log-in-or-create-account", "/log-in-or-create-account/?locale=zh-CN"]) {
    const p = await clickPage(path);
    p.document.body.innerText = "登录或注册 电子邮件地址 继续 使用 Google 账号继续";
    await p.tick();
    assert.equal(p.label(), "Cockpit · Fill email");
    await p.click()({ isTrusted: false });
    assert.equal(p.input.value, "");
    assert.deepEqual(p.calls, ["watch"]);
    await p.click()({ isTrusted: true });
    assert.equal(p.input.value, email);
    assert.deepEqual(p.calls, ["watch", "fill_click", "filled"]);
    assert.equal(p.label(), undefined);
  }
});

test("the combined entry cannot authorize other paths, ambiguous fields, passwords or codes", () => {
  const entry = "/log-in-or-create-account";
  for (const path of ["/create-account", entry + "/password", entry + "-other", "https://example.invalid" + entry]) {
    const p = page(path);
    new p.Input({ type: "email" });
    assert.equal(p.api.inspect(), null, path);
  }
  const p = page(entry, "Authenticator app");
  const first = new p.Input({ name: "username" });
  const second = new p.Input({ type: "email" });
  assert.equal(p.api.inspect(), null);
  first.hidden = second.hidden = true;
  const password = new p.Input({ type: "password" });
  assert.equal(p.api.inspect(), null);
  password.hidden = true;
  new p.Input({ name: "totp", autocomplete: "one-time-code" });
  assert.equal(p.api.inspect(), null);
});

test("each field waits for its own trusted click, including after rollover", async () => {
  const p = await clickPage();
  const first = p.click();
  await p.tick();
  await first({ isTrusted: false });
  await first({ isTrusted: true, detail: 2 });
  p.activation.isActive = false;
  await first({ isTrusted: true });
  assert.equal(p.label(), "Cockpit · Fill email");
  assert.equal(p.input.value, "");
  assert.deepEqual(p.calls, ["watch"]);
  p.activation.isActive = true;
  await Promise.all([first({ isTrusted: true }), first({ isTrusted: true })]);
  assert.equal(p.input.value, email);
  assert.equal(p.label(), undefined);
  p.input.readOnly = true;
  p.location.pathname = "/log-in/password";
  const password = new p.Input({ type: "password" });
  await p.tick();
  await first({ isTrusted: true });
  assert.equal(password.value, "");
  assert.equal(p.label(), "Cockpit · Fill password");
  await p.click()({ isTrusted: true });
  assert.equal(password.value, "fixture");
  password.hidden = true;
  p.location.pathname = "/mfa-challenge";
  p.document.body.innerText = "Authenticator app";
  const boxes = p.splitCode();
  p.state.now = 88000;
  await p.tick();
  assert.equal(p.label(), undefined);
  p.state.now = 90000;
  await p.tick();
  assert.equal(p.label(), "Cockpit · Fill verification code");
  assert.ok(boxes.every(box => box.value === ""));
  await p.click()({ isTrusted: true });
  assert.equal(boxes.map(box => box.value).join(""), digits);
  assert.deepEqual(p.calls, ["watch", "fill_click", "filled", "fill_click", "filled", "fill_click", "filled"]);
});

test("a click cannot transfer to a replacement input, a different route or a late response", async () => {
  for (const mode of ["before", "during", "route", "late", "blur"]) {
    const p = await clickPage();
    const replace = () => { p.input.hidden = true; new p.Input({ type: "email" }); };
    if (mode === "before") replace();
    p.hooks.onRequest = () => {
      if (mode === "during") replace();
      if (mode === "route") p.location.pathname = "/login";
      if (mode === "late") p.state.now += 2100;
      if (mode === "blur") p.state.focused = false;
    };
    await p.click()({ isTrusted: true });
    assert.ok(p.inputs.every(input => input.value === ""), mode);
    assert.deepEqual(p.calls, mode === "before" ? ["watch"] : ["watch", "fill_click", "stop"], mode);
  }
});
