"use strict";

// This isolated, top-level script has no page-facing message or event API.
(() => {
  const fields = cockpitLoginFields();
  const send = message => chrome.runtime.sendMessage(message).catch(() => null);
  const started = Date.now();
  let stopped = false;
  let last = null;
  let watching = false;
  let reported;
  // Only send an enum when it changes. The popup never receives a DOM
  // snapshot, URL, account identifier, or field value.
  function report(state) {
    if (state === reported) return;
    reported = state;
    void send({ action: "page_state", state });
  }
  let identityEdited = false;
  let busy = false;
  let timer;
  // A same-document route change can leave the disabled password form on
  // screen indefinitely. A new document gets a new script, so it cannot
  // offer the same recovery again just because the worker remembers a step.
  let passwordDocument = false;
  let transition, recovery;
  function clearRecovery() {
    recovery?.remove();
    recovery = transition = null;
  }
  function stalled() {
    if (!passwordDocument || last !== "password" || stopped || identityEdited ||
        document.visibilityState !== "visible" || !document.hasFocus() ||
        !/^\/mfa-challenge\/[a-f0-9]{32}\/?$/i.test(location.pathname) || location.hash ||
        !/authenticator|authentication app|身份验证器|身分驗證器|認証アプリ|인증 앱/i.test(document.title)) return false;
    const passwords = document.querySelectorAll('input[type="password"]');
    if (passwords.length !== 1) return false;
    const field = passwords[0];
    if (!field.getClientRects().length || !field.checkVisibility?.() ||
        !(field.matches(":disabled, [aria-disabled=true]") ||
          field.form?.querySelector('button:disabled, [aria-busy="true"], [role="progressbar"]'))) return false;
    return !Array.from(document.querySelectorAll('input, textarea, [contenteditable=true]')).some(input =>
      input !== field && !input.matches(':disabled, [readonly], [type="hidden"], [aria-disabled=true]') &&
      input.getClientRects().length && input.checkVisibility?.());
  }
  function checkTransition() {
    if (!stalled()) return clearRecovery();
    if (transition?.url !== location.href) {
      clearRecovery();
      transition = { url: location.href, since: Date.now() };
    }
    if (recovery || Date.now() - transition.since < 12000) return;
    const current = transition;
    recovery = button(zh ? "重新打开验证页" : "Reopen verification page", async () => {
      if (current !== transition || location.href !== current.url || !stalled()) return;
      const reply = await send({ action: "resume_challenge" });
      if (current !== transition || location.href !== current.url || !stalled()) return clearRecovery();
      if (!reply?.ok) return end(false);
      // Navigate with GET to the verified current route, never replay the
      // password form or take a destination from the page or message.
      clearRecovery();
      passwordDocument = false;
      location.replace(current.url);
    });
  }
  const zh = /^zh/i.test(navigator.language);
  const labels = zh
    ? { email: "填入邮箱", password: "填入密码", totp: "填入动态码" }
    : { email: "Fill email", password: "Fill password", totp: "Fill verification code" };

  function button(label, activate) {
    const host = document.createElement("div");
    const root = host.attachShadow({ mode: "closed" });
    const action = document.createElement("button");
    // Keep the host visible if the page styles or hides unclassified divs.
    host.style.cssText = "all:initial!important;display:block!important;position:fixed!important;top:0!important;left:0!important;z-index:2147483647!important";
    action.type = "button";
    action.textContent = "Cockpit · " + label;
    action.style.cssText = "all:revert;position:fixed;top:18px;left:50%;transform:translateX(-50%);z-index:2147483647;background:#155acb;color:white;padding:12px 20px;border:0;border-radius:12px;box-shadow:0 4px 16px #0003;font:600 15px/1.5 system-ui;cursor:pointer";
    action.addEventListener("click", async event => {
      if (!event.isTrusted || !navigator.userActivation.isActive || event.detail > 1 ||
          action.disabled || stopped || busy || !host.isConnected) return;
      if (Date.now() - started >= 120000) return end(false);
      action.disabled = true;
      busy = true;
      clearTimeout(timer);
      try { await activate(); }
      catch { end(true); }
      finally { busy = false; schedule(); }
    });
    root.append(action);
    document.documentElement.append(host);
    return host;
  }

  let offer;
  function dismiss() {
    offer?.host.remove();
    offer = null;
  }
  function matches(item, found) {
    return item && item.host.isConnected && item.url === location.href &&
      item.step === found?.step && item.email === found.email &&
      item.fields.length === found.fields.length &&
      item.fields.every((input, i) => input === found.fields[i]);
  }
  function available(found) {
    if (!found) return false;
    if (found.step === "email") return !last && !found.fields[0].value;
    if (found.step === "password") return last === "email" || (!last && !!found.email);
    return found.step === "totp" && last === "password" && Date.now() % 30000 < 27000;
  }
  async function fillOne(item) {
    const current = fields.snapshot();
    if (item !== offer || !matches(item, current) || !available(current)) return dismiss();
    const { step, email } = item;
    const clickTime = Date.now();
    const reply = await send({ action: "fill_click", step, email });
    if (stopped) return;
    if (reply?.wait) return dismiss();
    const now = Date.now();
    if (item !== offer || reply?.step !== step || now < clickTime || now - clickTime > 2000 ||
        !matches(item, fields.snapshot()) ||
        (step === "totp" && Math.floor(reply.issued / 30000) !== Math.floor(now / 30000)) ||
        !fields.fill(step, reply.value, reply.email, !!email)) return end(true);
    dismiss();
    last = step;
    reported = undefined;
    const ack = await send({ action: "filled", step });
    if (!ack?.ok || step === "totp") end(false);
    else if (step === "password") passwordDocument = true;
  }
  function end(revoke) {
    if (stopped) return;
    stopped = true;
    dismiss();
    clearRecovery();
    clearTimeout(timer);
    if (revoke) void send({ action: "stop" });
  }
  function schedule() {
    if (!stopped) timer = setTimeout(tick, 200);
  }
  async function tick() {
    if (stopped || busy) return;
    if (Date.now() - started >= 120000) return end(false);
    if (document.visibilityState !== "visible" || !document.hasFocus()) {
      dismiss();
      clearRecovery();
      return schedule();
    }
    busy = true;
    try {
      // The initial OAuth redirect can briefly be a real document. Claiming
      // the native port there races its replacement by the sign-in document.
      // Recheck locally for a same-document transition, without a second grant.
      if (!watching && /^\/oauth\/authorize\/?$/i.test(location.pathname)) return;
      if (!watching) {
        const reply = await send({ action: "watch" });
        if (stopped || !reply?.watch) return end(false);
        if (identityEdited) return end(true);
        watching = true;
        last = reply.last;
      }
      const found = fields.snapshot();
      if (!available(found)) {
        dismiss();
        report(found?.step === "totp" && last === "password" ? "refresh" :
          last ? "next" : found ? "blocked" : "unrecognized");
        return checkTransition();
      }
      clearRecovery();
      if (matches(offer, found)) return;
      dismiss();
      const item = { ...found, url: location.href };
      item.host = button(labels[item.step], () => fillOne(item));
      offer = item;
      report("offered");
    } catch { end(true); }
    finally { busy = false; schedule(); }
  }
  // Editing the identity requires a fresh selection.
  document.addEventListener("input", event => {
    if (!event.isTrusted || !(event.target instanceof HTMLInputElement) || !fields.isAddress(event.target)) return;
    // The worker binds the document only after "watch" succeeds. An earlier
    // stop would be ignored, so remember edits made while it is connecting.
    identityEdited = true;
    if (watching) end(true);
  }, true);
  window.addEventListener("blur", () => { dismiss(); clearRecovery(); });
  window.addEventListener("pagehide", () => end(false), { once: true });
  void tick();
})();
