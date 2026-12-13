(async (withRpc) => {
  if (location.protocol !== "app:" || location.hostname !== "-") return "unknown";
  const deadline = Date.now() + 5000;
  return await withRpc("cockpit_idle_probe", async request => {
    async function read(method, params) {
      const remaining = deadline - Date.now();
      if (remaining <= 0) throw new Error("timeout");
      return (await request(method, params, remaining))?.result;
    }

    // A thread may unload between list and read. Only disregard a missing
    // thread if a fresh list confirms it is gone. Check new arrivals too.
    for (let pass = 0; pass < 2; pass++) {
      const visited = new Set();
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
            if (thread.status?.type === "active") return "busy";
            if (!["idle", "systemError"].includes(thread.status?.type)) return "unknown";
          }
        }
        cursor = page.nextCursor ?? null;
        if (cursor !== null) {
          if (typeof cursor !== "string" || !cursor || visited.has(cursor)) return "unknown";
          visited.add(cursor);
        }
      } while (cursor !== null);
      if (!unresolved) return "idle";
    }
    return "unknown";
  }) ?? "disconnected";
})
