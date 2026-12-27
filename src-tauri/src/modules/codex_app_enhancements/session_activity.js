(async (withRpc, capture = false, quotaSince = null) => {
  if (location.protocol !== "app:" || location.hostname !== "-") return "unknown";
  const deadline = Date.now() + 5000;
  return await withRpc("cockpit_idle_probe", async (request, _native, latestTurn) => {
    async function read(method, params) {
      const remaining = deadline - Date.now();
      if (remaining <= 0) throw new Error("timeout");
      return (await request(method, params, remaining))?.result;
    }

    // A thread may unload between list and read. Only disregard a missing
    // thread if a fresh list confirms it is gone. Check new arrivals too.
    for (let pass = 0; pass < 2; pass++) {
      const visited = new Set();
      const active = new Map();
      const idle = new Map();
      let cursor = null;
      let unresolved = false;
      do {
        const page = await read("thread/loaded/list", { cursor, limit: 100 });
        if (!Array.isArray(page?.data) || !page.data.every(id => typeof id === "string" && id)) {
          return "unknown";
        }
        const ids = page.data;
        for (let i = 0; i < ids.length; i += 8) {
          const batch = ids.slice(i, i + 8);
          const results = await Promise.all(batch.map(threadId => read("thread/read", { threadId, includeTurns: false })));
          for (const [index, result] of results.entries()) {
            const thread = result?.thread;
            if (thread?.id !== batch[index] || thread.status?.type === "notLoaded") {
              unresolved = true;
              continue;
            }
            if (thread.status?.type === "active") {
              if (!capture) return "busy";
              const flags = thread.status.activeFlags;
              if (!Array.isArray(flags) || flags.some(flag =>
                flag !== "waitingOnApproval" && flag !== "waitingOnUserInput")) return "unknown";
              if (active.has(thread.id) && active.get(thread.id).waiting !== (flags.length > 0)) return "unknown";
              const spawn = thread.source?.subAgent?.thread_spawn;
              const parent = thread.parentThreadId ?? spawn?.parent_thread_id;
              const parentThreadId = typeof parent === "string" && parent !== thread.id &&
                /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(parent) ? parent : null;
              const name = [thread.name, thread.agentNickname, spawn?.agent_nickname]
                .find(value => typeof value === "string" && value.trim());
              active.set(thread.id, {
                threadId: thread.id,
                name: name?.trim().slice(0, 100) ?? null,
                parentThreadId,
                waiting: flags.length > 0,
              });
              continue;
            }
            if (!["idle", "systemError"].includes(thread.status?.type)) return "unknown";
            if (capture && quotaSince && thread.status.type === "idle" && !thread.archived &&
                (thread.updatedAt == null || thread.updatedAt >= quotaSince) &&
                !thread.status.activeFlags?.length && !thread.parentThreadId && !thread.source?.subAgent) {
              idle.set(thread.id, typeof thread.name === "string" ? thread.name.trim().slice(0, 100) : null);
            }
          }
        }
        cursor = page.nextCursor ?? null;
        if (cursor !== null) {
          if (typeof cursor !== "string" || !cursor || visited.has(cursor)) return "unknown";
          visited.add(cursor);
        }
      } while (cursor !== null);
      if (unresolved) continue;
      if (!capture) return "idle";
      const sessions = [...active.values()];
      for (let i = 0; i < sessions.length; i += 8) {
        const batch = sessions.slice(i, i + 8);
        await Promise.all(batch.map(async session => {
          if (session.waiting) return;
          const anchor = await latestTurn(session.threadId);
          if (anchor?.latest?.status !== "inProgress") return;
          // Approval or completion may race the turn lookup. Do not let a
          // stale active flag turn a later user cancellation into a resume.
          const current = (await read("thread/read", { threadId: session.threadId, includeTurns: false }))?.thread;
          if (current?.id !== session.threadId || current.status?.type !== "active" ||
              !Array.isArray(current.status.activeFlags)) return;
          if (current.status.activeFlags.some(flag => flag === "waitingOnApproval" || flag === "waitingOnUserInput")) {
            session.waiting = true;
          } else if (!current.status.activeFlags.length) {
            session.turn = anchor.turn;
          }
        }));
        // Never stop on a partial snapshot or on an old, already terminal turn.
        if (batch.some(session => !session.waiting && !session.turn)) return "unknown";
      }
      // An exhausted turn may already be idle by the first quota sample, or
      // finish during the countdown. Never search historical threads for work.
      if (idle.size) {
        const page = await read("thread/list", {
          currentAccountOnly: true, archived: false, sortKey: "updated_at", limit: 50,
        });
        const recent = Array.isArray(page?.data) ? page.data.filter(row =>
          idle.has(row?.id) && !active.has(row.id) && !row.archived && row.updatedAt >= quotaSince) : [];
        for (let i = 0; i < recent.length && Date.now() < deadline; i += 8) {
          const batch = recent.slice(i, i + 8);
          const turns = await Promise.all(batch.map(row => latestTurn(row.id)));
          for (let j = 0; j < batch.length; j++) {
            const anchor = turns[j], at = anchor?.latest?.completedAt;
            if (!anchor?.quotaFailed || !Number.isSafeInteger(at) || at < quotaSince || at > Date.now() / 1000) continue;
            const threadId = batch[j].id;
            if (!idle.has(threadId)) continue;
            sessions.push({ threadId, name: idle.get(threadId), turn: anchor.turn, waiting: false });
            idle.delete(threadId);
          }
        }
      }
      return sessions;
    }
    return "unknown";
  }, { coalesce: false }) ?? "disconnected";
})
