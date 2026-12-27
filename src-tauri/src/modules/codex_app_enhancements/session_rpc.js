// One transport and one local client per operation. Never retry turn/start on
// another transport: a missing reply does not mean the turn was rejected.
(async (source, run, { coalesce } = {}) => {
  const priority = source === "cockpit_idle_probe" ? "background" : "interactive";
  async function managersForDesktop() {
    const scripts = [...document.scripts].map(script => script.src)
      .filter(url => /^app:\/\/-\/assets\/\d+\.[a-f0-9]+\.js$/.test(url));
    const entries = await Promise.allSettled(scripts.map(url => import(url)));
    for (const entry of entries) {
      const runtime = entry.value?.__webpack_require__;
      if (!runtime?.c || !runtime.m) continue;
      for (const id of Object.keys(runtime.c)) {
        const exports = runtime.c[id]?.exports;
        if (exports && Object.hasOwn(exports, "appServices") && Object.hasOwn(exports, "setAppServices") &&
            typeof runtime.m[id] === "function" && Function.prototype.toString.call(runtime.m[id]).includes("setAppServices")) {
          return exports.appServices?.appServerManagers;
        }
      }
    }
  }

  function legacy(method, params, timeoutMs = 3500) {
    return new Promise(resolve => {
      const id = source + ":" + crypto.randomUUID();
      const finish = reply => {
        clearTimeout(timer);
        window.removeEventListener("message", receive);
        resolve(reply);
      };
      const receive = ({ data }) => {
        if (data?.type === "mcp-response" && data.hostId === "local" && data.message?.id === id) finish(data.message);
      };
      const timer = setTimeout(() => finish(null), timeoutMs);
      window.addEventListener("message", receive);
      Promise.resolve().then(() => window.electronBridge.sendMessageFromView({
        type: "mcp-request", hostId: "local", request: { id, method, params },
        source, priority, timeoutMs, coalesce: false,
      })).catch(() => finish(null));
    });
  }

  function execute(request, native) {
    async function latestTurn(threadId) {
      const params = { threadId, limit: 1, sortDirection: "desc", itemsView: "notLoaded" };
      const page = await request("thread/turns/list", params);
      let turns = page?.result?.data;
      let latest = turns?.[0];
      if (!Array.isArray(turns)) {
        if (![-32601, -32602].includes(page?.error?.code)) return null;
        const read = await request("thread/read", { threadId, includeTurns: true });
        const thread = read?.result?.thread;
        if (thread?.id !== threadId || !Array.isArray(thread.turns)) return null;
        turns = thread.turns;
        latest = turns.at(-1);
      }
      if (!turns.length) return { turn: null };
      if (typeof latest?.id !== "string" || !latest.id) return null;
      const info = latest.error?.codexErrorInfo;
      const quotaFailed = latest.status === "failed" && (info === "usageLimitExceeded" ||
        info?.usageLimitExceeded != null || latest.error?.code === "usage_limit_exceeded");
      return { turn: latest.id, latest, quotaFailed };
    }
    return run(request, native, latestTurn);
  }

  let manager;
  try {
    const managers = await managersForDesktop();
    if (!managers) return await execute(legacy, false);
    const connection = await managers.open("local");
    if (connection?.status !== "ready") return null;
    manager = connection.manager;
    if (typeof manager?.sendRequest !== "function") return null;
    return await execute(async (method, params, timeoutMs = 3500) => {
      let timer;
      try {
        return await Promise.race([
          Promise.resolve(manager.sendRequest(method, params, {
            priority, timeoutMs, ...(coalesce === false ? { coalesce } : {}),
          })).then(result => ({ result })),
          new Promise(resolve => { timer = setTimeout(() => resolve(null), timeoutMs); }),
        ]);
      } catch (error) {
        // A broken transport is not a confirmed server rejection.
        return Number.isInteger(error?.code) ? { error: { code: error.code } } : null;
      } finally {
        clearTimeout(timer);
      }
    }, true);
  } catch {
    return null;
  } finally {
    manager?.[Symbol.dispose]?.();
  }
})
