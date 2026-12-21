"use strict";

// This isolated, top-level script has no page-facing message or event API.
(() => {
  const fields = cockpitLoginFields();
  const send = message => chrome.runtime.sendMessage(message).catch(() => null);
  const started = Date.now();
  let stopped = false;
  let last = null;
  let watching = false;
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
    const host = document.createElement("div");
    const root = host.attachShadow({ mode: "closed" });
    const action = document.createElement("button");
    action.type = "button";
    action.textContent = /^zh/i.test(navigator.language) ? "Cockpit · 重新打开验证页" : "Cockpit · Reopen verification page";
    action.style.cssText = "all:revert;position:fixed;top:18px;left:50%;transform:translateX(-50%);z-index:2147483647;background:#155acb;color:white;padding:12px 20px;border:0;border-radius:12px;box-shadow:0 4px 16px #0003;font:600 15px/1.5 system-ui;cursor:pointer";
    action.addEventListener("click", async event => {
      if (!event.isTrusted || !navigator.userActivation.isActive || action.disabled ||
          current !== transition || location.href !== current.url || !stalled()) return;
      action.disabled = true;
      const reply = await send({ action: "resume_challenge" });
      if (current !== transition || location.href !== current.url || !stalled()) return clearRecovery();
      if (!reply?.ok) return end(false);
      // Navigate with GET to the verified current route, never replay the
      // password form or take a destination from the page or message.
      clearRecovery();
      passwordDocument = false;
      location.replace(current.url);
    });
    root.append(action);
    document.documentElement.append(host);
    recovery = host;
  }
  function end(revoke) {
    if (stopped) return;
    stopped = true;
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
      clearRecovery();
      return schedule();
    }
    busy = true;
    try {
      if (!watching) {
        const reply = await send({ action: "watch" });
        if (stopped || !reply?.watch) return end(false);
        if (identityEdited) return end(true);
        watching = true;
        last = reply.last;
      }
      const found = fields.inspect();
      if (!found) return checkTransition();
      clearRecovery();
      if (found.step === last) return;
      const url = location.href;
      const reply = await send({ action: "field", ...found });
      if (stopped || reply?.wait) return;
      if (reply?.step !== found.step || url !== location.href ||
          (found.step === "totp" && Math.floor(reply.issued / 30000) !== Math.floor(Date.now() / 30000)) ||
          !fields.fill(found.step, reply.value, reply.email, !!found.email)) return end(true);
      last = found.step;
      const ack = await send({ action: "filled", step: last });
      if (!ack?.ok || last === "totp") end(false);
      else if (last === "password") passwordDocument = true;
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
  window.addEventListener("pagehide", () => end(false), { once: true });
  void tick();
})();
