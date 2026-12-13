(async (mode, settings, threadId, withRpc) => {
  if (location.protocol !== "app:" || location.hostname !== "-" ||
      location.pathname !== "/index.html" || document.visibilityState !== "visible" ||
      !document.querySelector("[data-sidebar-destination], [data-codex-composer-root]")) {
    return { status: "pending", stage: "window" };
  }

  let attempted = false;
  async function execute(request, native) {
    async function latestTurn(threadId) {
      const params = { threadId, limit: 1, sortDirection: "desc", itemsView: "notLoaded" };
      const page = await request("thread/turns/list", params);
      if (Array.isArray(page?.result?.data)) {
        if (!page.result.data.length) return { turn: null };
        const turn = page.result.data[0]?.id;
        return typeof turn === "string" && turn ? { turn } : null;
      }
      if (![-32601, -32602].includes(page?.error?.code)) return null;
      const read = await request("thread/read", { threadId, includeTurns: true });
      if (read?.result?.thread?.id !== threadId || !Array.isArray(read.result.thread.turns)) return null;
      const turns = read.result.thread.turns;
      if (!turns.length) return { turn: null };
      const turn = turns.at(-1)?.id;
      return typeof turn === "string" && turn ? { turn } : null;
    }

    function blockedStatus(thread) {
      const status = thread.status;
      if (status?.activeFlags?.some((flag) => flag === "waitingOnApproval" || flag === "waitingOnUserInput")) {
        return "approval";
      }
      if (status?.type === "notLoaded") return "notReady";
      return status?.type === "idle" ? null : "busy";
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
        if (!Array.isArray(page?.result?.data)) return { status: "pending", stage: "list" };
        if (!page.result.data.length) return { status: "missingThread" };
        threadId = page.result.data[0]?.id;
      }
    }
    if (!validId(threadId)) return { status: "missingThread" };
    if (mode === "snapshot") {
      const anchor = await latestTurn(threadId);
      return anchor ? { status: "captured", ...anchor } : { status: "notReady", stage: "turn" };
    }

    const read = await request("thread/read", { threadId, includeTurns: false });
    if (!read) return { status: "pending", stage: "read" };
    let thread = read.result?.thread;
    if (thread?.id !== threadId) return { status: "unavailableThread" };

    if (mode === "prepare") {
      if (thread.status?.type === "notLoaded") {
        const resumed = await request("thread/resume", { threadId, excludeTurns: true });
        if (!resumed) return { status: "pending", stage: "resume" };
        if (resumed.result?.thread?.id !== threadId) return { status: "unavailableThread" };
        thread = resumed.result.thread;
      }
      const blocked = blockedStatus(thread);
      if (blocked) return { status: blocked, stage: "resume" };
      const anchor = await latestTurn(threadId);
      if (!anchor) return { status: "notReady", stage: "turn" };
      if ("expectedTurn" in settings && settings.expectedTurn !== anchor.turn) return { status: "changed" };
      return { status: "ready", threadId, ...anchor };
    }

    if (mode !== "send" || typeof settings.prompt !== "string" || !settings.prompt.trim()) {
      return { status: "invalid" };
    }
    const blocked = blockedStatus(thread);
    if (blocked) return { status: blocked, stage: "resume" };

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
      if (!anchor) return { status: "notReady", stage: "turn" };
      if (settings.expectedTurn !== anchor.turn || [...observed].some((id) => id !== anchor.turn)) {
        return { status: "changed" };
      }
      window.dispatchEvent(new MessageEvent("message", {
        data: { type: "navigate-to-route", path: `/local/${threadId}` },
      }));
      // The app-server may accept a turn even when its response is lost.
      attempted = true;
      const sent = await request("turn/start", {
        threadId, input: [{ type: "text", text: settings.prompt, text_elements: [] }],
        turnTrigger: "cockpit_resume",
      });
      expectedTurn = sent?.result?.turn?.id;
      if (typeof expectedTurn !== "string" || !expectedTurn) {
        return { status: sent?.error ? "rejected" : "uncertain" };
      }
      // Manager RPC does not deliver turn/started through window.message.
      // Verify the returned ID without resubmitting the prompt.
      if (native) {
        const latest = await latestTurn(threadId);
        return { status: latest?.turn === expectedTurn ? "started" : "submitted" };
      }
      const started = observed.has(expectedTurn) || await new Promise((resolve) => {
        const timer = setTimeout(() => resolve(false), 2500);
        confirm = (value) => { clearTimeout(timer); resolve(value); };
      });
      return { status: started ? "started" : "submitted" };
    } finally {
      window.removeEventListener("message", observe);
    }
  }
  return await withRpc("cockpit_resume", execute) ??
    (attempted ? { status: "uncertain" } : { status: "pending", stage: "connection" });
})
