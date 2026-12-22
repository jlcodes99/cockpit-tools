(async (mode, settings, threadId, withRpc) => {
  if (location.protocol !== "app:" || location.hostname !== "-" ||
      location.pathname !== "/index.html" || (!settings.stop && document.visibilityState !== "visible") ||
      !document.querySelector("[data-sidebar-destination], [data-codex-composer-root]")) {
    return { status: "pending", stage: "window" };
  }

  let attempted = false;
  async function execute(request, native, latestTurn) {
    const stop = settings.stop;
    if (stop && (!Number.isSafeInteger(stop.start) || !Number.isSafeInteger(stop.end) ||
        stop.start <= 0 || stop.end < stop.start)) return { status: "turnNotReady" };
    function blockedStatus(thread) {
      const status = thread.status;
      if (status?.activeFlags?.some((flag) => flag === "waitingOnApproval" || flag === "waitingOnUserInput")) {
        return "approval";
      }
      if (status?.type === "notLoaded") return "notReady";
      if (stop && status?.type === "active") return "native";
      if (stop && status?.type !== "idle") return "notReady";
      return status?.type === "idle" ? null : "busy";
    }

    function interruptionStatus(anchor) {
      if (!anchor?.turn) return "turnNotReady";
      if (anchor.turn !== settings.expectedTurn) return "changed";
      const { status, completedAt, error } = anchor.latest;
      if (["completed", "cancelled", "canceled", "failed"].includes(status)) return "skipped";
      if (status !== "interrupted" || error) return "turnNotReady";
      // A forced exit leaves an unfinished turn with no completion timestamp.
      // Explicit interruptions outside this stop window do not belong to us.
      if (completedAt === null) return null;
      if (!Number.isSafeInteger(completedAt)) return "turnNotReady";
      return completedAt >= stop.start && completedAt <= stop.end ? null : "skipped";
    }

    const validId = (id) => typeof id === "string" &&
      /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id);
    if (mode === "prepare" && !threadId) {
      if (stop || settings.target === "allRunning" || settings.target === "previousDesktopSession") {
        return { status: "missingThread" };
      }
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
    if (mode === "observe") {
      // A later turn can be started by the desktop, the user or a parent.
      // Never resume the thread or resend the prompt while checking for it.
      const page = await request("thread/turns/list", {
        threadId, limit: 1, sortDirection: "desc", itemsView: "notLoaded",
      });
      const latest = page?.result?.data?.[0];
      const changed = stop && settings.expectedTurn && typeof latest?.id === "string" &&
        latest.id && latest.id !== settings.expectedTurn &&
        Number.isSafeInteger(latest.startedAt) && latest.startedAt >= stop.end;
      return { status: changed ? "observed" : "uncertain" };
    }
    if (mode === "snapshot") {
      const anchor = await latestTurn(threadId);
      return anchor ? { status: "captured", turn: anchor.turn } : { status: "notReady", stage: "turn" };
    }

    // Let the new desktop restore its own tasks before loading any thread.
    if (stop && mode === "prepare") await new Promise(resolve => setTimeout(resolve, 3000));
    const read = await request("thread/read", { threadId, includeTurns: false });
    if (!read) return { status: "pending", stage: "read" };
    let thread = read.result?.thread;
    if (thread?.id !== threadId) return { status: "unavailableThread" };

    if (mode === "prepare") {
      if (thread.status?.type === "notLoaded") {
        if (stop) {
          const status = interruptionStatus(await latestTurn(threadId));
          if (status) return { status };
        }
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
      const status = stop && interruptionStatus(anchor);
      if (status) return { status };
      return { status: "ready", threadId, turn: anchor.turn };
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
      if (stop) {
        const status = interruptionStatus(anchor);
        if (status) return { status };
        // Do not steer an already active turn or change the foreground view.
        const last = (await request("thread/read", { threadId, includeTurns: false }))?.result?.thread;
        if (last?.id !== threadId) return { status: "notReady" };
        const blocked = blockedStatus(last);
        if (blocked) return { status: blocked };
        // A short native turn may have completed while the status read was
        // in flight. The manager does not forward turn/started to this window.
        const changed = interruptionStatus(await latestTurn(threadId));
        if (changed) return { status: changed };
        if (observed.size) return { status: "changed" };
      } else {
        window.dispatchEvent(new MessageEvent("message", {
          data: { type: "navigate-to-route", path: `/local/${threadId}` },
        }));
      }
      // The app-server may accept a turn even when its response is lost.
      attempted = true;
      const sent = await request("turn/start", {
        threadId, input: [{ type: "text", text: settings.prompt, text_elements: [] }],
        turnTrigger: "cockpit_resume",
      });
      expectedTurn = sent?.result?.turn?.id;
      if (typeof expectedTurn !== "string" || !expectedTurn) {
        // Only a request rejected before execution is safe to retry.
        if (stop && ![-32600, -32601, -32602].includes(sent?.error?.code)) return { status: "uncertain" };
        return { status: sent?.error ? "rejected" : "uncertain" };
      }
      // Manager RPC does not deliver turn/started through window.message.
      // Verify the returned ID without resubmitting the prompt.
      if (stop && expectedTurn === settings.expectedTurn) return { status: "uncertain" };
      if (native || stop) {
        // Persisted turn pages may lag the acknowledgement. Only poll reads;
        // a missing confirmation never authorizes another turn/start.
        for (const delay of stop ? [0, 150, 400, 800] : [0]) {
          if (delay) await new Promise(resolve => setTimeout(resolve, delay));
          const latest = await latestTurn(threadId);
          if (latest?.turn === expectedTurn || (stop && observed.has(expectedTurn))) return { status: "started" };
          if (latest?.turn && latest.turn !== settings.expectedTurn) break;
        }
        return { status: "submitted" };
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
  return await withRpc(mode === "observe" ? "cockpit_idle_probe" : "cockpit_resume", execute) ??
    (attempted ? { status: "uncertain" } : { status: "pending", stage: "connection" });
})
