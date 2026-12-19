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
  function end(revoke) {
    if (stopped) return;
    stopped = true;
    clearTimeout(timer);
    if (revoke) void send({ action: "stop" });
  }
  function schedule() {
    if (!stopped) timer = setTimeout(tick, 200);
  }
  async function tick() {
    if (stopped || busy) return;
    if (Date.now() - started >= 120000) return end(false);
    if (document.visibilityState !== "visible" || !document.hasFocus()) return schedule();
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
      if (!found || found.step === last) return;
      const url = location.href;
      const reply = await send({ action: "field", ...found });
      if (stopped || reply?.wait) return;
      if (reply?.step !== found.step || url !== location.href ||
          (found.step === "totp" && Math.floor(reply.issued / 30000) !== Math.floor(Date.now() / 30000)) ||
          !fields.fill(found.step, reply.value, reply.email, !!found.email)) return end(true);
      last = found.step;
      const ack = await send({ action: "filled", step: last });
      if (!ack?.ok || last === "totp") end(false);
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
