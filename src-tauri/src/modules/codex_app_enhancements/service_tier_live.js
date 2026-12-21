// Attach to the original picker only after the renderer has mounted a composer.
(() => {
  const resolverVersion = 4;
  if (window.__cockpitServiceTierLive?.resolverVersion === resolverVersion) return;
  let plan, preparing;
  const notice = "__cockpitServiceTierCaptured";
  const allowed = () => {
    const state = window.__cockpitEnhancements;
    return state?.nativeFast === true && state.apiKeyAuthVerified === true;
  };

  function readLegacyRequirements() {
    return new Promise(resolve => {
      const id = "cockpit-service-tier:" + crypto.randomUUID();
      const finish = result => {
        clearTimeout(timer);
        window.removeEventListener("message", receive);
        resolve(result);
      };
      const receive = ({ data }) => {
        if (data?.type === "mcp-response" && data.hostId === "local" && data.message?.id === id) {
          finish(data.message.result ?? null);
        }
      };
      const timer = setTimeout(() => finish(null), 2200);
      window.addEventListener("message", receive);
      Promise.resolve().then(() => window.electronBridge.sendMessageFromView({
        type: "mcp-request", hostId: "local",
        request: { id, method: "configRequirements/read" },
        source: "cockpit_service_tier", priority: "interactive", timeoutMs: 2000, coalesce: false,
      })).catch(() => finish(null));
    });
  }

  // The unified desktop host routes configRequirements/read through its
  // account RPC client. Its Electron message bridge rejects mcp-request.
  async function readRequirements(runtime) {
    let client, timer;
    try {
      for (const id of Object.keys(runtime.c)) {
        const exports = runtime.c[id]?.exports;
        if (!exports || !Object.hasOwn(exports, "appServices") ||
            !Object.hasOwn(exports, "setAppServices") ||
            !sourceOf(runtime.m[id]).includes("setAppServices")) continue;
        const managers = exports.appServices?.appServerManagers;
        if (!managers) break;
        // Use the same short-lived local RPC handle as the native query.
        // Do not dispose the shared managers service or retry via another
        // transport when the selected host rejects the read.
        client = managers.openAccount("local");
        return await Promise.race([
          client.sendRequest("configRequirements/read", undefined,
            { priority: "interactive", timeoutMs: 2000 }),
          new Promise(resolve => { timer = setTimeout(() => resolve(null), 2200); }),
        ]);
      }
      return await readLegacyRequirements();
    } catch {
      return null;
    } finally {
      clearTimeout(timer);
      client?.[Symbol.dispose]?.();
    }
  }

  const sourceOf = fn => typeof fn === "function" ? Function.prototype.toString.call(fn) : "";
  const requestMarker = /\bserviceTierForRequest\s*:/;
  const menuMarker = /\bavailableOptions\s*\.\s*length\s*>\s*1\b/;

  // A lazy chunk can replace a factory after Rspack has cached its exports.
  // Module IDs are shared across chunks, minified local names are not. Read
  // aliases only from the live closures, and dependencies only from factories.
  function importsOf(factory) {
    const loader = /^[^(]*\(\s*[\w$]+\s*,\s*[\w$]+\s*,\s*([\w$]+)\s*\)/.exec(factory)?.[1];
    const imports = new Set();
    if (!loader) return imports;
    for (const [, callee, name, number] of factory.matchAll(
      /=\s*([\w$]+)\(\s*(?:["']([^"']+)["']|(\d+))\s*\)/g
    )) {
      if (callee === loader) imports.add(name ?? number);
    }
    return imports;
  }

  // Rspack emits both (0, mod.fn)(...) and mod.fn(...). Normalize only the
  // inspected text so the live binding names still come from the cached closure.
  function directCalls(source) {
    return source.replace(/\(0,\s*([A-Za-z_$][\w$]*\.[\w$]+)\)\(/g, "$1(");
  }

  function findTarget(fn, source, imports) {
    // The picker can destructure the retry callback in a later declarator.
    const matches = [...directCalls(source).matchAll(
      /(?:\b(?:let|const|var)|,)\s*\{\s*serviceTierAccess\s*:\s*[\w$]+\s*(?:,\s*retry\s*:\s*[\w$]+\s*)?\}\s*=\s*([A-Za-z_$][\w$]*)\.([\w$]+)\(/g
    )];
    if (matches.length !== 1) return null;
    const [, binding, key] = matches[0];
    return { fn, binding, imports, key };
  }

  function inspect(runtime, ids) {
    const requests = new Map(), menus = new Map();
    for (const id of ids) {
      const factory = sourceOf(runtime.m[id]);
      if (!factory.includes("serviceTierAccess") ||
          !(requestMarker.test(factory) || menuMarker.test(factory))) continue;
      const exports = runtime.c[id]?.exports;
      if (!exports) continue;
      const imports = importsOf(factory);
      for (const key of Object.keys(exports)) {
        const fn = exports[key];
        const source = sourceOf(fn);
        const request = requestMarker.test(source) && source.includes("selectedServiceTier");
        if (!request && !menuMarker.test(source)) continue;
        const target = findTarget(fn, source, imports);
        if (target) (request ? requests : menus).set(fn, target);
      }
    }
    if (!requests.size || !menus.size) return { state: "modules-pending" };
    if (requests.size !== 1 || menus.size !== 1) return { state: "ambiguous" };
    const [request] = requests.values(), [menu] = menus.values();
    if (request.fn === menu.fn || request.key !== menu.key)
      return { state: "hook-mismatch" };
    const hooks = [];
    for (const id of request.imports) {
      if (!menu.imports.has(id) || !sourceOf(runtime.m[id]).includes("serviceTierAccess")) continue;
      const original = runtime.c[id]?.exports;
      const hook = sourceOf(original?.[request.key]);
      if (hook.includes("serviceTierAccess") && hook.includes("authMethod"))
        hooks.push({ id, original, hook });
    }
    if (hooks.length !== 1) return { state: hooks.length ? "ambiguous" : "hook-mismatch" };
    const [{ id, original, hook }] = hooks;

    // Use the client's own policy function referenced by the hook. Do not
    // synthesize capabilities from model names or run unknown module factories.
    const calls = new Set(Array.from(directCalls(hook).matchAll(/[\w$]+\.([\w$]+)\(/g), m => m[1]));
    const normalizers = new Set();
    for (const dep of importsOf(sourceOf(runtime.m[id]))) {
      if (!sourceOf(runtime.m[dep]).includes("featureRequirements")) continue;
      for (const key of calls) {
        const fn = runtime.c[dep]?.exports?.[key];
        const source = sourceOf(fn);
        if (source.includes("featureRequirements") && source.includes("fast_mode") &&
            source.includes("ultrafast")) normalizers.add(fn);
      }
    }
    if (normalizers.size !== 1) return { state: "policy-mismatch" };
    const [normalize] = normalizers;
    return { state: "matched", targets: [request, menu], original, normalize };
  }

  // Only inspect loaded factories. A changed manifest, missing disk index or
  // partial match falls back to short slices of the already evaluated graph.
  const candidates = new Set();
  const inspected = new WeakSet();
  async function discover(runtime, entries) {
    const hints = window.__cockpitEnhancements.rspackSpeedAssets;
    if (hints?.liveTargets?.length && hints.entryScripts.length === entries.length &&
        entries.every((url, i) => url.endsWith("/" + hints.entryScripts[i]))) {
      const result = inspect(runtime, hints.liveTargets);
      if (result.state === "matched" || result.state === "ambiguous") return result;
    }
    let start = performance.now();
    for (const id of Object.keys(runtime.c)) {
      const factory = runtime.m[id];
      if (typeof factory !== "function" || inspected.has(factory)) continue;
      inspected.add(factory);
      const source = sourceOf(factory);
      if (source.includes("serviceTierAccess") &&
          (requestMarker.test(source) || menuMarker.test(source))) candidates.add(id);
      if (performance.now() - start >= 4) {
        await new Promise(resolve => setTimeout(resolve, 0));
        start = performance.now();
      }
    }
    return inspect(runtime, candidates);
  }

  async function prepare() {
    if (!allowed() || location.protocol !== "app:" || location.hostname !== "-" ||
        location.pathname !== "/index.html") return { state: "unsupported" };
    if (plan?.captured.size === 2) return { state: "active" };
    if (plan) return { state: "ready", bindings: plan.targets.map(target => target.binding) };
    if (document.readyState !== "complete" ||
        !document.querySelector('[contenteditable="true"][role="textbox"]')) return { state: "pending" };

    const entries = [...document.scripts].map(script => script.src)
      .filter(url => /^app:\/\/-\/assets\/\d+\.[a-f0-9]+\.js$/.test(url));
    // Keep the full list for manifest validation but only load the runtime
    // from large split builds. Older layouts still use bounded discovery.
    const candidates = entries.length > 8
      ? entries.filter(url => url.includes("/348410.")) : entries;
    if (!candidates.length || (entries.length > 8 && candidates.length !== 1)) return { state: "unsupported" };
    // These are the native entry modules already evaluated by the page.
    const entry = (await Promise.allSettled(candidates.map(url => import(url))))
      .map(result => result.value?.__webpack_require__).find(runtime => runtime?.c);
    if (!entry?.m) return { state: "modules-pending" };
    let match;
    try {
      match = await discover(entry, entries);
    } catch {
      return { state: "modules-pending" };
    }
    if (match.state !== "matched") return match;
    const { targets, original, normalize } = match;
    const key = targets[0].key;
    const requirements = await readRequirements(entry);
    if (!requirements || !Object.hasOwn(requirements, "requirements"))
      return { state: "requirements-unavailable" };
    let access;
    try { access = normalize(requirements); }
    catch { return { state: "policy-mismatch" }; }
    if (typeof access?.fast !== "boolean" || typeof access.ultrafast !== "boolean" ||
        !(access.fast || access.ultrafast)) return { state: "unsupported" };

    const captured = new Set();
    const replacement = {
      ...original,
      [key](...args) {
        const result = original[key](...args);
        if (captured.size !== targets.length || !allowed() || args[0]?.hostId !== "local" ||
            result?.isLoading !== false || result.serviceTierAccess != null) return result;
        return { ...result, serviceTierAccess: access };
      },
    };
    plan = { targets, original, replacement, captured, armed: false };
    return { state: "ready", bindings: targets.map(target => target.binding) };
  }

  function capture(index, original) {
    if (!plan?.armed || !allowed() || (original !== plan.original && original !== plan.replacement)) return original;
    plan.captured.add(index);
    if (plan.captured.size === plan.targets.length) {
      plan.armed = false;
      queueMicrotask(() => window[notice]?.("active"));
    }
    return plan.replacement;
  }

  window.__cockpitServiceTierLive = {
    resolverVersion,
    // A background window can resume after the host's evaluation deadline.
    // Reuse its in-flight lookup instead of issuing a second requirements read.
    prepare: () => preparing ??= prepare().finally(() => { preparing = undefined; }),
    capture,
    target: index => plan?.targets[index]?.fn,
    arm: () => {
      if (!plan || !allowed() || typeof window[notice] !== "function") return false;
      plan.armed = true;
      return true;
    },
  };
})();
