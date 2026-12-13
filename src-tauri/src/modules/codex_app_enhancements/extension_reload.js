// Send one fixed request to the local app-server that owns this desktop's threads.
// Skill metadata and error text never leave the client.
(async (rpc) => {
  if (location.protocol !== "app:" || location.hostname !== "-") return "unavailable";
  const valid = result => {
    if (!result || typeof result !== "object" || Array.isArray(result)) return false;
    return rpc.method === "config/mcpServer/reload" ||
      (Array.isArray(result.data) && result.data.length > 0 &&
        result.data.every(row => Array.isArray(row?.skills) && Array.isArray(row.errors) && !row.errors.length));
  };

  // Current unified desktop builds expose appServerManagers through the same
  // already-loaded entry modules used by the service tier integration. The
  // account-only handle cannot reload MCP. Open a short-lived local client.
  async function managersForDesktop() {
    const scripts = [...document.scripts].map(script => script.src)
      .filter(url => /^app:\/\/-\/assets\/\d+\.[a-f0-9]+\.js$/.test(url));
    if (!scripts.length) return null;
    const entries = await Promise.allSettled(scripts.map(url => import(url)));
    const runtime = entries.map(r => r.value?.__webpack_require__).find(r => r?.c && r?.m);
    if (!runtime) return null;
    for (const id of Object.keys(runtime.c)) {
      const exports = runtime.c[id]?.exports;
      if (!exports || !Object.hasOwn(exports, "appServices") || !Object.hasOwn(exports, "setAppServices")) continue;
      if (typeof runtime.m[id] === "function" &&
          Function.prototype.toString.call(runtime.m[id]).includes("setAppServices")) {
        return exports.appServices?.appServerManagers;
      }
    }
    return null;
  }

  let manager, timer;
  try {
    const managers = await managersForDesktop();
    if (managers) {
      if (typeof managers.open !== "function") return "unavailable";
      const connection = await managers.open("local");
      if (connection?.status !== "ready") return "disconnected";
      manager = connection.manager;
      if (typeof manager?.sendRequest !== "function") return "unavailable";
      const result = await Promise.race([
        manager.sendRequest(rpc.method, rpc.params, { priority: "background", timeoutMs: 3200 }),
        new Promise(resolve => { timer = setTimeout(() => resolve(null), 3500); }),
      ]);
      return valid(result) ? "accepted" : "unconfirmed";
    }
  } catch (error) {
    return error?.code === -32601 ? "unavailable" : "request-failed";
  } finally {
    clearTimeout(timer);
    manager?.[Symbol.dispose]?.();
  }

  // Older desktop clients use the Electron message bridge. A rejected native
  // request must never be replayed through a second transport.
  const bridge = window.electronBridge;
  if (typeof bridge?.sendMessageFromView !== "function") return "unavailable";
  const id = "cockpit-extensions:" + crypto.randomUUID();
  return new Promise((resolve) => {
    const finish = (state) => {
      clearTimeout(timer);
      window.removeEventListener("message", receive);
      resolve(state);
    };
    const receive = ({ data }) => {
      if (data?.type !== "mcp-response" || data.hostId !== "local" || data.message?.id !== id) return;
      const { result, error } = data.message;
      if (error?.code === -32601) return finish("unavailable");
      finish(error == null && valid(result) ? "accepted" : "unconfirmed");
    };
    timer = setTimeout(() => finish("timeout"), 3500);
    window.addEventListener("message", receive);
    Promise.resolve().then(() => bridge.sendMessageFromView({
      type: "mcp-request", hostId: "local", request: { id, ...rpc },
      source: "cockpit_extensions", priority: "background", timeoutMs: 3500, coalesce: false,
    })).catch(() => finish("bridge-rejected"));
  });
})
