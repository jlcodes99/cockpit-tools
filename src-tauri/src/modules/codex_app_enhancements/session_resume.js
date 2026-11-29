(async (mode, settings, threadId) => {
  const bridge = window.electronBridge;
  if (location.protocol !== "app:" || location.hostname !== "-" ||
      location.pathname !== "/index.html" || document.visibilityState !== "visible" ||
      typeof bridge?.sendMessageFromView !== "function" ||
      !document.querySelector("[data-sidebar-destination], [data-codex-composer-root]")) {
    return { status: "pending" };
  }

  async function latestTurn(threadId) {
    const params = { threadId, limit: 1, sortDirection: "desc" };
    const page = await request("thread/turns/list", params);
    if (Array.isArray(page?.result?.data)) {
      return { turn: page.result.data[0]?.id ?? null };
    }
    if (page?.error?.code !== -32601) return null;
    const read = await request("thread/read", { threadId, includeTurns: true });
    if (read?.result?.thread?.id !== threadId || !Array.isArray(read.result.thread.turns)) return null;
    return { turn: read.result.thread.turns.at(-1)?.id ?? null };
  }

  function blockedStatus(thread) {
    const status = thread.status;
    if (status?.activeFlags?.some((flag) => flag === "waitingOnApproval" || flag === "waitingOnUserInput")) {
      return "approval";
    }
    if (status?.type === "notLoaded") return "notReady";
    return status?.type === "idle" ? null : "busy";
  }

  function request(method, params) {
    return new Promise((resolve) => {
      const id = "cockpit-resume:" + crypto.randomUUID();
      const finish = (reply) => {
        clearTimeout(timer);
        window.removeEventListener("message", receive);
        resolve(reply);
      };
      const receive = ({ data }) => {
        if (data?.type === "mcp-response" && data.hostId === "local" && data.message?.id === id) {
          finish(data.message);
        }
      };
      const timer = setTimeout(() => finish(null), 3500);
      window.addEventListener("message", receive);
      Promise.resolve().then(() => bridge.sendMessageFromView({
        type: "mcp-request", hostId: "local", request: { id, method, params },
        source: "cockpit_resume", priority: "interactive", timeoutMs: 3200, coalesce: false,
      })).catch(() => finish(null));
    });
  }

  const validId = (id) => typeof id === "string" &&
    /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id);
  if (mode === "prepare" && !threadId) {
    if (settings.target === "previousDesktopSession") return { status: "missingThread" };
    if (settings.target === "specific") {
      threadId = settings.threadId;
    } else {
      const page = await request("thread/list", {
        archived: false, currentAccountOnly: false, limit: 1,
        sortKey: settings.target === "lastCreated" ? "created_at" : "updated_at",
        sourceKinds: ["cli", "vscode", "exec", "appServer", "unknown"],
      });
      if (!Array.isArray(page?.result?.data)) return { status: "pending" };
      if (!page.result.data.length) return { status: "missingThread" };
      threadId = page.result.data[0]?.id;
    }
  }
  if (!validId(threadId)) return { status: "missingThread" };
  if (mode === "snapshot") {
    const anchor = await latestTurn(threadId);
    return anchor ? { status: "captured", ...anchor } : { status: "notReady" };
  }

  const read = await request("thread/read", { threadId, includeTurns: false });
  if (!read) return { status: "pending" };
  let thread = read.result?.thread;
  if (thread?.id !== threadId) return { status: "unavailableThread" };

  if (mode === "prepare") {
    if (thread.status?.type === "notLoaded") {
      const resumed = await request("thread/resume", { threadId, excludeTurns: true });
      if (!resumed) return { status: "pending" };
      if (resumed.result?.thread?.id !== threadId) return { status: "unavailableThread" };
      thread = resumed.result.thread;
    }
    const blocked = blockedStatus(thread);
    if (blocked) return { status: blocked };
    const anchor = await latestTurn(threadId);
    if (!anchor) return { status: "notReady" };
    if ("expectedTurn" in settings && settings.expectedTurn !== anchor.turn) return { status: "changed" };
    return { status: "ready", threadId, ...anchor };
  }

  if (mode !== "send" || typeof settings.prompt !== "string" || !settings.prompt.trim()) {
    return { status: "invalid" };
  }
  const blocked = blockedStatus(thread);
  if (blocked) return { status: blocked };

  const observed = new Set();
  let expectedTurn;
  let confirm;
  const observe = ({ data }) => {
    if (data?.type !== "mcp-notification" || data.hostId !== "local" ||
        data.method !== "turn/started" || data.params?.threadId !== threadId) return;
    const id = data.params.turn?.id;
    if (typeof id !== "string") return;
    if (expectedTurn === id) confirm?.(true);
    if (!expectedTurn) observed.add(id);
  };
  window.addEventListener("message", observe);
  try {
    const anchor = await latestTurn(threadId);
    if (!anchor) return { status: "notReady" };
    if (settings.expectedTurn !== anchor.turn || [...observed].some((id) => id !== anchor.turn)) {
      return { status: "changed" };
    }
    window.dispatchEvent(new MessageEvent("message", {
      data: { type: "navigate-to-route", path: `/local/${threadId}` },
    }));
    // The app-server may accept a turn even when its response is lost.
    const sent = await request("turn/start", {
      threadId, input: [{ type: "text", text: settings.prompt, text_elements: [] }],
      turnTrigger: "cockpit_resume",
    });
    expectedTurn = sent?.result?.turn?.id;
    if (typeof expectedTurn !== "string" || !expectedTurn) {
      return { status: sent?.error ? "rejected" : "uncertain" };
    }
    const started = observed.has(expectedTurn) || await new Promise((resolve) => {
      const timer = setTimeout(() => resolve(false), 2500);
      confirm = (value) => { clearTimeout(timer); resolve(value); };
    });
    return { status: started ? "started" : "submitted" };
  } finally {
    window.removeEventListener("message", observe);
  }
})
