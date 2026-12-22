import { createSelectionGuard } from "./selection.mjs";

const nativeHost = "tools.cockpit.edge";
const hosted = new URL("https://chatgpt.com/codex/desktop-auth");
const auth = "https://auth.openai.com";
const same = (a, b) => typeof a === "string" && typeof b === "string" &&
  a.trim().replace(/[A-Z]/g, c => c.toLowerCase()) === b.trim().replace(/[A-Z]/g, c => c.toLowerCase());
const safe = (url, origin) => url.protocol === "https:" && url.origin === origin && !url.username && !url.password;

// BEGIN NATIVE PORT
// The host process owns one connection. No reusable token goes to a document.
function openHost() {
  const port = chrome.runtime.connectNative(nativeHost);
  let waiting, closed = false;
  function close() {
    if (closed) return;
    closed = true;
    waiting?.(null);
    port.disconnect();
  }
  port.onDisconnect.addListener(() => {
    void chrome.runtime.lastError;
    closed = true;
    waiting?.(null);
  });
  port.onMessage.addListener(message => {
    if (!waiting) return close();
    waiting(message);
  });
  return {
    close,
    request(message) {
      if (closed || waiting) return Promise.resolve(null);
      return new Promise(resolve => {
        const timer = setTimeout(close, 5000);
        waiting = response => {
          clearTimeout(timer);
          waiting = null;
          resolve(response);
        };
        try { port.postMessage(message); } catch { close(); }
      });
    },
  };
}
// END NATIVE PORT

let active;
function stop(flow) {
  if (!flow || flow !== active) return;
  active = null;
  clearTimeout(flow.timeout);
  flow.guard.clear();
  flow.host?.close();
  flow.email = null;
}

async function fingerprint(url) {
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(url));
  return Array.from(new Uint8Array(bytes), b => b.toString(16).padStart(2, "0")).join("");
}

// Only a new top-level desktop authorization can start a selection. A direct
// visit to a login form, including one in another tab, has no such grant.
chrome.webRequest.onBeforeRequest.addListener(details => {
  if (details.tabId < 0 || details.frameId !== 0 || details.method !== "GET") return;
  const url = new URL(details.url);
  if (!safe(url, hosted.origin) || url.pathname !== hosted.pathname ||
      url.searchParams.getAll("authorize_url").length !== 1) return;
  stop(active);
  const flow = {
    tabId: details.tabId, guard: createSelectionGuard(), digest: fingerprint(url.href),
    started: Date.now(), last: null, pending: null, generation: 0,
  };
  active = flow;
  flow.timeout = setTimeout(() => stop(flow), 120000);
}, { urls: [hosted.protocol + "//" + hosted.hostname + hosted.pathname + "*"], types: ["main_frame"] });

// A real main-frame request retires the old document. History API changes can
// also fire tabs.onUpdated, but they keep the very same isolated world alive.
chrome.webRequest.onBeforeRequest.addListener(details => {
  const flow = active;
  if (!flow || details.tabId !== flow.tabId || details.frameId !== 0) return;
  if (!safe(new URL(details.url), auth)) return;
  flow.document = null;
  flow.pageState = null;
  flow.generation++;
  if (flow.pending) stop(flow);
}, { urls: [new URL(auth).protocol + "//" + new URL(auth).hostname + "/*"], types: ["main_frame"] });

function revokeTab(id) {
  if (id === active?.tabId) stop(active);
}
chrome.tabs.onRemoved.addListener(revokeTab);
chrome.tabs.onDetached.addListener(revokeTab);
chrome.tabs.onReplaced.addListener((_new, old) => revokeTab(old));
chrome.tabs.onActivated.addListener(({tabId}) => {
  if (active && tabId !== active.tabId) stop(active);
});
chrome.windows.onFocusChanged.addListener(id => {
  if (active?.windowId !== undefined && id !== active.windowId) stop(active);
});
chrome.tabs.onUpdated.addListener((id, change, tab) => {
  const flow = active;
  if (!flow || id !== flow.tabId) return;
  if (!change.url && change.status !== "complete") return;
  try {
    const url = new URL(change.url || tab.url);
    if (safe(url, auth)) return;
    if (!flow.host && safe(url, hosted.origin) && url.pathname === hosted.pathname) return;
  } catch { /* no access to the new origin */ }
  stop(flow);
});

async function context(flow, sender, generation) {
  const tab = await chrome.tabs.get(flow.tabId);
  const win = await chrome.windows.get(tab.windowId);
  const age = Date.now() - flow.started;
  if (flow !== active || generation !== flow.generation || age < 0 || age >= 120000 ||
      !tab.active || !win.focused || !safe(new URL(tab.url), auth) ||
      !safe(new URL(sender.url), auth) || sender.tab.windowId !== tab.windowId ||
      sender.tab.incognito !== tab.incognito || win.incognito !== tab.incognito ||
      (flow.windowId !== undefined && (tab.windowId !== flow.windowId || tab.incognito !== flow.incognito))) {
    throw new Error("inactive");
  }
  return { tabId: tab.id, windowId: tab.windowId, incognito: tab.incognito, frameId: 0,
    documentId: sender.documentId, active: true, focused: true, url: tab.url };
}

async function handle(flow, sender, message) {
  if (message?.action === "stop") {
    if (sender.documentId === flow.document) stop(flow);
    return;
  }
  const generation = flow.generation;
  const page = await context(flow, sender, generation);
  if (message?.action === "watch") {
    if (!flow.host) {
      flow.windowId = page.windowId;
      flow.incognito = page.incognito;
      const host = flow.host = openHost();
      const digest = await flow.digest;
      if (flow !== active) return;
      const reply = await host.request({ action: "begin_click_session", digest, incognito: page.incognito });
      await context(flow, sender, generation);
      if (!reply?.ok || reply.protocol !== 2 || typeof reply.email !== "string" || !reply.email ||
          flow !== active || !flow.guard.select(page, crypto.randomUUID())) return stop(flow);
      flow.email = reply.email;
    } else if (!flow.email || !flow.guard.navigate(page)) return stop(flow);
    flow.document = page.documentId;
    flow.pageState = null;
    return { watch: true, last: flow.last };
  }
  if (!flow.email || flow.document !== page.documentId) return;
  if (message.action === "resume_challenge") {
    if (flow.last !== "password" || flow.pending || flow.reopened ||
        !/^\/mfa-challenge\/[a-f0-9]{32}\/?$/i.test(new URL(page.url).pathname)) return;
    flow.reopened = true;
    return { ok: true };
  }
  if (message.action === "filled") {
    const pending = flow.pending;
    if (!pending || pending.step !== message.step ||
        !flow.guard.finish(page, pending, true)) return stop(flow);
    flow.pending = null;
    flow.last = message.step;
    flow.pageState = "next";
    if (flow.last === "totp") stop(flow);
    return { ok: true };
  }
  if (message.action !== "fill_click" || flow.pending) return;
  // A login hint can advance straight to the password screen. In that case
  // require a visible account identity, never the link hint on its own.
  const {step, email} = message;
  if (email !== null && !same(email, flow.email)) return stop(flow);
  if (step === "password" && !flow.last && !email) return { wait: true };
  if (step === "totp" && Date.now() % 30000 >= 27000) return { wait: true };
  const pending = flow.guard.begin(page, step, true);
  if (!pending) return stop(flow);
  flow.pending = pending;
  const issued = Date.now();
  const reply = await flow.host.request({ action: "get_field", step, visible_email: email });
  const current = await context(flow, sender, generation);
  if (flow.document !== current.documentId || pending !== flow.pending) return stop(flow);
  if (reply?.error === "rollover" && step === "totp" && flow.guard.retry(current, pending)) {
    flow.pending = null;
    return { wait: true };
  }
  if (reply?.ok !== true || typeof reply.value !== "string" || !reply.value ||
      (step === "totp" && (Math.floor(issued / 30000) !== Math.floor(Date.now() / 30000) ||
        Date.now() % 30000 >= 27000))) return stop(flow);
  // The response channel belongs exclusively to the requesting isolated world.
  return { step, value: reply.value, email: flow.email, issued };
}

// Only the extension's own popup may request a coarse status for the tab
// it is displaying. Never look up a selection by its email or expose an
// activity indicator for a different window, tab or private context.
function tabState(tab) {
  const flow = active;
  if (!flow || tab.id !== flow.tabId || Date.now() - flow.started >= 120000 ||
      Date.now() < flow.started) return "inactive";
  if (flow.windowId === undefined) return "waiting";
  if (tab.windowId !== flow.windowId || tab.incognito !== flow.incognito) return "inactive";
  if (!flow.document) return "waiting";
  return flow.pageState || "checking";
}

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  // Edge can retain an older worker when switching unpacked builds with the
  // same ID and version. Report the host this module would actually open.
  if (message?.action === "autofill_status") {
    if (sender.id === chrome.runtime.id && sender.url === chrome.runtime.getURL("setup.html")) {
      const status = { script: self.location.href, version: chrome.runtime.getManifest().version, nativeHost };
      if (message.tab) status.page = tabState(message.tab);
      respond(status);
    }
    return false;
  }
  const flow = active;
  if (!flow || sender.id !== chrome.runtime.id || sender.tab?.id !== flow.tabId ||
      sender.frameId !== 0 || !sender.documentId || sender.origin !== auth ||
      sender.documentLifecycle !== "active") return false;
  if (message?.action === "page_state") {
    if (sender.documentId === flow.document && sender.tab.windowId === flow.windowId &&
        sender.tab.incognito === flow.incognito &&
        ["offered", "unrecognized", "blocked", "next", "refresh"].includes(message.state)) {
      flow.pageState = message.state;
    }
    return false;
  }
  handle(flow, sender, message).then(reply => respond(reply || null)).catch(() => {
    stop(flow);
    respond(null);
  });
  return true;
});
