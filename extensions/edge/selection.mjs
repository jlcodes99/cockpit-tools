// In-memory only. The selection is an opaque, short-lived UI reference.
// Never persist account data or share a selection between browser contexts.
const LIFETIME_MS = 120_000;

function supportedPage(page) {
  if (!page || page.frameId !== 0 || !Number.isSafeInteger(page.tabId) || page.tabId < 0 ||
      !Number.isSafeInteger(page.windowId) || page.windowId < 0 || typeof page.incognito !== "boolean" ||
      !page.documentId || page.active !== true || page.focused !== true) return false;
  try {
    const url = new URL(page.url);
    return url.origin === "https://auth.openai.com" && url.protocol === "https:" &&
      !url.username && !url.password;
  } catch {
    return false;
  }
}

export function createSelectionGuard(now = Date.now) {
  let current = null;
  function clear() { current = null; }

  function sameContext(page) {
    if (!current) return false;
    const at = now();
    if (!supportedPage(page) || page.tabId !== current.tabId ||
        page.windowId !== current.windowId || page.incognito !== current.incognito ||
        at < current.started || at - current.started >= LIFETIME_MS) {
      clear();
      return false;
    }
    return true;
  }

  function select(page, selectionId) {
    clear();
    if (!supportedPage(page) || typeof selectionId !== "string" || !selectionId) return false;
    current = {
      tabId: page.tabId, windowId: page.windowId, incognito: page.incognito,
      documentId: page.documentId, selectionId, started: now(), lastStep: -1, pending: null,
    };
    return true;
  }

  // Only trusted top-level navigation observations can update the document binding.
  function navigate(page) {
    if (!sameContext(page)) return false;
    current.documentId = page.documentId;
    current.pending = null;
    return true;
  }

  function begin(page, step, matchesAccount) {
    if (!sameContext(page) || page.documentId !== current.documentId) return null;
    if (matchesAccount === false) {
      clear();
      return null;
    }
    const index = ["email", "password", "totp"].indexOf(step);
    if (index < 0 || current.pending || index <= current.lastStep ||
        (step === "totp" && current.lastStep !== 1)) return null;
    if (index > 0 && matchesAccount !== true) return null;
    const request = Object.freeze({ selectionId: current.selectionId, step });
    current.pending = { request, index };
    return request;
  }

  function retry(page, request) {
    if (!sameContext(page) || page.documentId !== current.documentId ||
        current.pending?.request !== request || request.step !== "totp") return false;
    current.pending = null;
    return true;
  }

  function finish(page, request, matchesAccount) {
    if (!sameContext(page) || page.documentId !== current.documentId ||
        !current.pending || current.pending.request !== request) return false;
    if (matchesAccount === false || (request.step !== "email" && matchesAccount !== true)) {
      clear();
      return false;
    }
    current.lastStep = current.pending.index;
    current.pending = null;
    if (request.step === "totp") clear();
    return true;
  }

  function invalidateTab(tabId) {
    if (current?.tabId === tabId) clear();
  }
  function activateTab({ tabId, windowId }) {
    if (current && (current.tabId !== tabId || current.windowId !== windowId)) clear();
  }
  function focusWindow(windowId) {
    if (current && current.windowId !== windowId) clear();
  }
  return { select, navigate, begin, finish, retry, clear, invalidateTab, activateTab, focusWindow };
}

// These events do not need read access to tab URLs or history.
export function bindSelectionLifetime(api, guard) {
  api.tabs.onActivated.addListener(guard.activateTab);
  api.tabs.onRemoved.addListener(guard.invalidateTab);
  api.tabs.onDetached.addListener(guard.invalidateTab);
  api.tabs.onReplaced.addListener((_added, removed) => guard.invalidateTab(removed));
  api.windows.onFocusChanged.addListener(guard.focusWindow);
}
