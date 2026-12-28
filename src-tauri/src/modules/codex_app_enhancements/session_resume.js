(async function resume(mode, settings, threadId, withRpc, authorize) {
  // Keep the continuation local to this CDP session. A lost connection or a
  // rejected claim must not leave a timer that can send the message later.
  if (authorize === "cdp") {
    return new Promise((ready, reject) => {
      const result = resume(mode, settings, threadId, withRpc, () => new Promise(permit => {
        const timer = setTimeout(() => permit(false), 3500);
        ready(approved => {
          clearTimeout(timer);
          permit(approved === true);
          return result;
        });
      }));
      result.then(value => ready(JSON.stringify(value)), reject);
    });
  }
  const quota = settings.quota;
  const wakeup = settings.wakeup;
  const background = Boolean(settings.stop || quota || wakeup);
  if (location.protocol !== "app:" || location.hostname !== "-" ||
      location.pathname !== "/index.html" || (!background && document.visibilityState !== "visible") ||
      !document.querySelector("[data-sidebar-destination], [data-codex-composer-root]")) {
    return { status: "pending", stage: "window" };
  }

  let attempted = false;
  async function execute(request, native, latestTurn) {
    const stop = settings.stop;
    const switchingQuota = Boolean(stop && settings.quotaFailed);
    if (stop && (!Number.isSafeInteger(stop.start) || !Number.isSafeInteger(stop.end) ||
        stop.start <= 0 || stop.end < stop.start)) return { status: "turnNotReady" };
    function blockedStatus(thread) {
      const status = thread.status;
      if ((wakeup || quota?.handoff || stop?.quotaSince) && thread.archived) return "unavailableThread";
      if (wakeup && (thread.parentThreadId || thread.source?.subAgent)) return "unavailableThread";
      if (status?.activeFlags?.some((flag) => flag === "waitingOnApproval" || flag === "waitingOnUserInput")) {
        return "approval";
      }
      if (status?.type === "notLoaded") return "notReady";
      if (background && status?.type === "active") return "native";
      if (background && status?.type !== "idle") return "notReady";
      return status?.type === "idle" ? null : "busy";
    }

    function interruptionStatus(anchor) {
      if (!anchor?.turn) return "turnNotReady";
      if (anchor.turn !== settings.expectedTurn) return "changed";
      const { status, completedAt, error } = anchor.latest;
      // Only a quota-triggered automatic switch supplies this window. A
      // manual restart cannot revive a previously failed task.
      if (mode === "send" && switchingQuota !== Boolean(anchor.quotaFailed)) return "changed";
      if (anchor.quotaFailed && Number.isSafeInteger(stop.quotaSince) && stop.quotaSince > 0 &&
          stop.quotaSince <= stop.start && Number.isSafeInteger(completedAt) &&
          completedAt >= stop.quotaSince && completedAt <= stop.end) return null;
      if (["completed", "cancelled", "canceled", "failed"].includes(status)) return "skipped";
      if (status !== "interrupted" || error) return "turnNotReady";
      // A forced exit leaves an unfinished turn with no completion timestamp.
      // Explicit interruptions outside this stop window do not belong to us.
      if (completedAt === null) return null;
      if (!Number.isSafeInteger(completedAt)) return "turnNotReady";
      return completedAt >= stop.start && completedAt <= stop.end ? null : "skipped";
    }

    function recoveryStatus(anchor) {
      if (wakeup) {
        if (!anchor) return "turnNotReady";
        if ("expectedTurn" in settings && anchor.turn !== settings.expectedTurn) return "changed";
        return anchor.latest?.status === "inProgress" ? "busy" : null;
      }
      if (quota) {
        if (!anchor?.turn || !anchor.latest?.status) return "turnNotReady";
        if (anchor.turn !== settings.expectedTurn || anchor.turn !== quota.observed?.turn) return "changed";
        if (!anchor.quotaFailed) return "skipped";
        if (!Number.isSafeInteger(anchor.latest.completedAt)) return "turnNotReady";
        if (quota.handoff) {
          const { switchedAt, targetFingerprint } = quota.handoff;
          const age = switchedAt - anchor.latest.completedAt;
          if (!Number.isSafeInteger(switchedAt) || age < 0 || age > 86400 ||
              !targetFingerprint || targetFingerprint === quota.observed.account) return "skipped";
        }
        return anchor.latest.completedAt >= quota.enabledAt ? null : "skipped";
      }
      return stop ? interruptionStatus(anchor) : null;
    }

    async function matchesLogin() {
      const login = (await request("account/read", { refreshToken: false }))?.result;
      const owner = wakeup || quota;
      if (wakeup?.apiKey && login?.account?.type === "apiKey") return true;
      return login?.account?.type === "chatgpt" &&
        typeof login.userId === "string" && !!login.userId.trim() && login.userId === owner.expectedUserId &&
        typeof owner.expectedAccountId === "string" && !!owner.expectedAccountId.trim() &&
        login.workspaceRouting?.chatgptAccountId === owner.expectedAccountId;
    }

    async function quotaState() {
      if (!await matchesLogin()) return null;
      const requestedAt = Date.now();
      const usage = (await request("account/rateLimits/read", { excludeResetCreditDetails: true }, 9000))?.result;
      const limits = usage?.rateLimitsByLimitId?.codex ?? usage?.rateLimits;
      if (usage?.accountId !== quota.expectedAccountId || !limits || typeof limits !== "object" ||
          (limits.limitId != null && limits.limitId !== "codex") ||
          typeof usage.ordinaryUsageAllowed !== "boolean" || !await matchesLogin()) return null;
      // Persist an account/workspace fingerprint and keep credentials and email out of the snapshot.
      const identity = new TextEncoder().encode(JSON.stringify([quota.expectedUserId, usage.accountId]));
      const digest = await crypto.subtle.digest("SHA-256", identity);
      const account = Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, "0")).join("");
      return { account, requestedAt, allowed: usage.ordinaryUsageAllowed && limits.spendControlReached !== true };
    }

    async function emptyQueue() {
      const queue = (await request("thread/queue/list", { threadId, limit: 1 }))?.result;
      return Array.isArray(queue?.data) && queue.data.length === 0 && !queue.nextCursor;
    }

    async function hasReceipt(turnId) {
      const page = (await request("thread/items/list", { threadId, turnId, limit: 8, sortDirection: "asc" }))?.result;
      return Array.isArray(page?.data) && page.data.some(({ item }) =>
        item?.type === "userMessage" && item.clientId === settings.clientUserMessageId &&
        item.content?.some(part => part.type === "text" && part.text === settings.prompt));
    }

    const validId = (id) => typeof id === "string" &&
      /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id);
    if (wakeup && mode === "list") {
      if (!await matchesLogin()) return { status: "wrongAccount" };
      const page = (await request("thread/list", {
        archived: false, currentAccountOnly: true, limit: 50, sortKey: "updated_at",
        sourceKinds: ["cli", "vscode", "exec", "appServer", "unknown"],
        cursor: settings.cursor ?? null, searchTerm: settings.search || null,
      }))?.result;
      if (!Array.isArray(page?.data)) return { status: "notReady" };
      if (!await matchesLogin()) return { status: "wrongAccount" };
      const threads = page.data.filter(row => validId(row?.id) && !row.archived &&
        !row.parentThreadId && !row.source?.subAgent).slice(0, 50).map(row => ({
          id: row.id, title: String(row.name || row.preview || row.id).slice(0, 160),
        }));
      return { status: "listed", threads, nextCursor: page.nextCursor || null };
    }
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
    const bound = !(quota || wakeup) || await matchesLogin();
    if (wakeup && !bound) return { status: "wrongAccount" };
    if (!bound && mode !== "quota") return { status: "notReady" };
    const read = await request("thread/read", { threadId, includeTurns: false });
    if (!read) return { status: "pending", stage: "read" };
    let thread = read.result?.thread;
    if (thread?.id !== threadId) return { status: "unavailableThread" };

    if (mode === "quota" && quota) {
      const anchor = await latestTurn(threadId);
      if (!anchor?.turn) return { status: "notReady" };
      const active = blockedStatus(thread) === "native" && anchor.latest?.status === "inProgress";
      const failed = ["idle", "notLoaded"].includes(thread.status?.type) && anchor.quotaFailed &&
        anchor.turn === quota.observed?.turn && Number.isSafeInteger(anchor.latest.completedAt) &&
        anchor.latest.completedAt >= quota.enabledAt;
      if (active && anchor.turn === quota.observed?.turn) return { status: "tracking" };
      if (!active && !failed) return { status: "skipped" };
      if (!bound) return { status: failed ? "waiting" : "notReady" };
      const usage = await quotaState();
      if (!usage) return { status: "notReady" };
      if (active) {
        // A slow quota lookup can outlive the observed turn or a workspace switch.
        const current = await latestTurn(threadId);
        if (current?.turn !== anchor.turn || current.latest?.status !== "inProgress" ||
            !await matchesLogin()) return { status: "notReady" };
        return { status: "observed", turn: anchor.turn, account: usage.account };
      }
      if (usage.account !== quota.observed.account) return { status: "waiting" };
      if (usage.allowed) return { status: "recovered" };
      // A quota read can outlive the turn. A stale failure must not arm a
      // scheduled refresh for a new turn or a pending human request.
      if (!settings.watchResets || thread.archived || blockedStatus(thread) === "approval" || !await emptyQueue()) {
        return { status: "waiting" };
      }
      const current = await latestTurn(threadId);
      if (current?.turn !== anchor.turn || !current?.quotaFailed || !await matchesLogin()) {
        return { status: "skipped" };
      }
      return { status: "waiting", exhausted: true };
    }

    if (mode === "prepare") {
      if ((wakeup || quota?.handoff) && blockedStatus(thread) === "unavailableThread") return { status: "unavailableThread" };
      if (thread.status?.type === "notLoaded") {
        if (background) {
          const status = recoveryStatus(await latestTurn(threadId));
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
      const status = recoveryStatus(anchor);
      if (status) return { status };
      return { status: "ready", threadId, turn: anchor.turn, quotaFailed: !!anchor.quotaFailed };
    }

    if (mode !== "send" || typeof settings.prompt !== "string" || !settings.prompt.trim()) {
      return { status: "invalid" };
    }
    const blocked = blockedStatus(thread);
    if (blocked) return { status: blocked, stage: "resume" };

    const observed = new Set();
    let invalidated = false;
    let expectedTurn;
    let confirm;
    const observe = ({ data }) => {
      if (data?.type !== "mcp-notification" || data.hostId !== "local") return;
      if ((quota || wakeup || switchingQuota) && (data.method === "account/updated" || (data.params?.threadId === threadId &&
          ["thread/queue/changed", "thread/status/changed", "turn/started"].includes(data.method)))) {
        invalidated = true;
      }
      if (data.method !== "turn/started" || data.params?.threadId !== threadId) return;
      const id = data.params.turn?.id;
      if (typeof id !== "string") return;
      if (expectedTurn === id) confirm?.(true);
      if (!expectedTurn) observed.add(id);
    };
    window.addEventListener("message", observe);
    try {
      const anchor = await latestTurn(threadId);
      if (!anchor || (quota && !anchor.turn)) return { status: "notReady", stage: "turn" };
      if (settings.expectedTurn !== anchor.turn || [...observed].some((id) => id !== anchor.turn)) {
        return { status: "changed" };
      }
      let quotaThread;
      if (background) {
        const status = recoveryStatus(anchor);
        if (status) return { status };
        // Do not steer an already active turn or change the foreground view.
        const last = (await request("thread/read", { threadId, includeTurns: false }))?.result?.thread;
        if (last?.id !== threadId) return { status: "notReady" };
        const blocked = blockedStatus(last);
        if (blocked) return { status: blocked };
        if (switchingQuota) quotaThread = last;
        if (switchingQuota && last.canAcceptDirectInput === false) return { status: "notReady" };
        if ((quota || wakeup || switchingQuota) && !await emptyQueue()) return { status: "notReady", stage: "queue" };
        // A short native turn may have completed while the status read was
        // in flight. The manager does not forward turn/started to this window.
        const changed = recoveryStatus(await latestTurn(threadId));
        if (changed) return { status: changed };
        if (quota || wakeup) {
          const usage = quota ? await quotaState() : null;
          const expectedAccount = quota?.handoff ? quota.handoff.targetFingerprint : quota?.observed?.account;
          if ((quota && (!usage?.allowed || usage.account !== expectedAccount)) ||
              !validId(settings.clientUserMessageId)) return { status: "notReady" };
          if (invalidated || typeof authorize !== "function" || !await authorize()) return { status: "cancelled" };
          // Re-read after the slow operations. Manager connections may not
          // forward notifications. No protocol precondition exists on turn/start.
          const [current, empty, same] = await Promise.all([
            request("thread/read", { threadId, includeTurns: false }), emptyQueue(), matchesLogin(),
          ]);
          const finalThread = current?.result?.thread;
          if (wakeup && !same) return { status: "wrongAccount" };
          if (finalThread?.id !== threadId || blockedStatus(finalThread) ||
              finalThread.canAcceptDirectInput === false || !empty || !same || invalidated) return { status: "notReady" };
          // A user turn may already be idle again by the time the queue read finishes.
          if (quota) quotaThread = finalThread;
          const verified = recoveryStatus(await latestTurn(threadId));
          if (verified) return { status: verified };
          const age = usage ? Date.now() - usage.requestedAt : 0;
          if (invalidated || age < 0 || age > 9000) return { status: "notReady" };
        }
        if (observed.size || invalidated) return { status: "changed" };
      } else {
        window.dispatchEvent(new MessageEvent("message", {
          data: { type: "navigate-to-route", path: `/local/${threadId}` },
        }));
      }
      // Use only the last checked thread's model pair. Older servers may omit
      // it. Keep approval and sandbox decisions with the native session.
      const model = typeof quotaThread?.model === "string" && quotaThread.model.trim();
      const effort = model && typeof quotaThread.reasoningEffort === "string" && quotaThread.reasoningEffort.trim();
      // The app-server may accept a turn even when its response is lost.
      attempted = true;
      const sent = await request("turn/start", {
        threadId, input: [{ type: "text", text: settings.prompt, text_elements: [] }],
        ...(quota || wakeup || switchingQuota ? { clientUserMessageId: settings.clientUserMessageId } : {}),
        ...(model ? { model } : {}),
        ...(effort ? { effort } : {}),
        ...(wakeup && settings.model ? { model: settings.model } : {}),
        ...(wakeup && settings.effort ? { effort: settings.effort } : {}),
        turnTrigger: "cockpit_resume",
      });
      expectedTurn = sent?.result?.turn?.id;
      if (typeof expectedTurn !== "string" || !expectedTurn) {
        // Only a request rejected before execution is safe to retry.
        if (background && ![-32600, -32601, -32602].includes(sent?.error?.code)) {
          if (quota || wakeup) {
            const latest = await latestTurn(threadId);
            if (latest?.turn && latest.turn !== settings.expectedTurn && await hasReceipt(latest.turn)) {
              return { status: "started" };
            }
          }
          return { status: "uncertain" };
        }
        return { status: sent?.error ? "rejected" : "uncertain" };
      }
      // Manager RPC does not deliver turn/started through window.message.
      // Verify the returned ID without resubmitting the prompt.
      if (background && expectedTurn === settings.expectedTurn) return { status: "uncertain" };
      if (native || background) {
        // Persisted turn pages may lag the acknowledgement. Only poll reads;
        // a missing confirmation never authorizes another turn/start.
        for (const delay of background ? [0, 150, 400, 800] : [0]) {
          if (delay) await new Promise(resolve => setTimeout(resolve, delay));
          const latest = await latestTurn(threadId);
          if (latest?.turn === expectedTurn || (background && observed.has(expectedTurn))) {
            if (!(quota || wakeup) || await hasReceipt(expectedTurn)) return { status: "started" };
            continue;
          }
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
  return await withRpc(mode === "observe" ? "cockpit_idle_probe" : "cockpit_resume", execute, (quota || wakeup || settings.stop) ? { coalesce: false } : {}) ??
    (attempted ? { status: "uncertain" } : { status: "pending", stage: "connection" });
})
