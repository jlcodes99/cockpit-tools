// Codex can finish loading before the browser worker has a profile. Reuse
// the mounted editor and local manager, never reload an existing conversation.
(() => {
  const root = window;
  if (root.__cockpitLivePredictions) return;
  const flag = "4290031608";
  let release, timer, generation = 0;
  // The API Service may use a verified API key or a bound ChatGPT login.
  // Never infer a login from the service flag alone.
  function liveAuth(state) {
    if (state?.nativePredictions !== true) return null;
    // SSH authentication belongs to the target manager, never the local login.
    if (state.sshPredictions === true) return "ssh";
    if (state.apiKeyAuthVerified === true) return "apiKey";
    return state.apiService === true && state.apiKeyAuthVerified === false ? "chatgpt" : null;
  }
  const graphReady = state => ["active", "ready"].includes(state.nativePredictionPatchState);
  const hasGraph = state => graphReady(state) || state.nativePredictionPatchReason === "prediction-preloading";
  const pending = { ok: false, reason: "prediction-editor-pending" };
  const unsupported = { ok: false, reason: "prediction-live-unsupported" };

  function editorScope(editor, rootId) {
    // Only accept the scope provider on this editor's ancestor chain.
    for (let el = editor; el; el = el.parentElement) {
      const key = Object.keys(el).find(name => name.startsWith("__reactFiber$"));
      if (!key) continue;
      let fiber = el[key];
      for (let depth = 0; fiber && depth < 400; depth++, fiber = fiber.return) {
        if (fiber.tag !== 10) continue;
        const scope = fiber.memoizedProps?.value;
        if (scope?.chain instanceof Map && scope.chain.has(rootId)
          && typeof scope.get === "function" && typeof scope.set === "function"
          && typeof scope.watch === "function") return scope;
      }
      break;
    }
  }

  // Only reuse module scripts already loaded by the local main document.
  // Rspack's entry number and module keys can both change between builds.
  const asset = /^app:\/\/-\/assets\/(\d+)\.[a-f0-9]+\.js$/;
  let runtimeKey, runtimePromise;
  function runtimeEntries(entries) {
    const declared = new Set(Array.from(document.scripts)
      .filter(script => script.type === "module").map(script => script.src));
    const urls = entries.filter(url => declared.has(url) && asset.test(url));
    return urls.length && urls.length <= 64 && new Set(urls).size === urls.length ? urls : null;
  }

  async function runtimeFor(urls) {
    const key = urls.join("\n");
    if (key !== runtimeKey) {
      runtimeKey = key;
      runtimePromise = Promise.all(urls.map(async url => {
        const req = (await import(url)).__webpack_require__;
        return req?.c && req.m && String(req.j) === asset.exec(url)[1] ? req : null;
      })).then(results => {
        const matches = results.filter(Boolean);
        return matches.length === 1 ? matches[0] : null;
      });
    }
    return runtimePromise;
  }

  const sourceOf = fn => typeof fn === "function" ? Function.prototype.toString.call(fn) : "";
  const managerMarker = "AppServerManager RPC is unavailable for hostId:";
  const accessor = source => source.includes(managerMarker) && source.includes(".forHost(")
    && source.includes(".onRpcBroken(") && source.includes(".rpc.dup()");
  // Capture the bindings used together by the native composer signal, rather
  // than picking unrelated exports with a matching name from the module cache.
  const signalPattern = /(?:,|\blet |\bvar |\bconst )([\w$]+)=[\w$]+\.[\w$]+\(([\w$]+)\.([\w$]+),\(\{get:([\w$]+)\}\)=>\4\(([\w$]+)\.([\w$]+),"(\d+)"\)&&([\w$]+)\.([\w$]+)\(\4,([\w$]+)\.([\w$]+)\(\)\.enabled\)&&null!=([\w$]+)\.appServices\.cumberbatch\)/g;

  function discover(req) {
    let signalId, factory, managerId;
    for (const id of Object.keys(req.c)) {
      const source = sourceOf(req.m[id]);
      if (source.includes("cumberbatch-has-accepted-prediction-1") && source.includes(".appServices.cumberbatch")) {
        if (signalId != null) return unsupported;
        signalId = id;
        factory = source;
      }
      if (accessor(source)) {
        if (managerId != null) return unsupported;
        managerId = id;
      }
    }
    if (!factory || managerId == null) return pending;
    const matches = [...factory.matchAll(signalPattern)];
    if (matches.length !== 1) return unsupported;
    const [, name, scopeVar, scopeKey, , gateVar, gateKey, gateId, readVar, readKey,
      settingsVar, settingsKey, servicesVar] = matches[0];
    if (gateId !== flag) return unsupported;
    const loader = /^[^(]*\([\w$]+,[\w$]+,([\w$]+)\)/.exec(factory)?.[1];
    if (!loader) return unsupported;
    const imports = new Map();
    for (const [, alias, fn, id] of factory.matchAll(/([\w$]+)=([\w$]+)\("([^"]+)"\)/g)) {
      if (fn !== loader) continue;
      if (imports.has(alias) && imports.get(alias) !== id) return unsupported;
      imports.set(alias, id);
    }
    const keys = [...factory.matchAll(/[{,]([\w$]+):(?:\(\)=>)?([\w$]+)(?=[,}])/g)]
      .filter(([, , value]) => value === name);
    if (keys.length !== 1 || ![scopeVar, gateVar, readVar, settingsVar, servicesVar].every(v => imports.has(v)))
      return unsupported;
    const cached = alias => req.c[imports.get(alias)]?.exports;
    if (!sourceOf(req.m[imports.get(settingsVar)]).includes("composer-predictions-enabled")) return unsupported;
    const accessors = Object.values(req.c[managerId].exports).filter(fn => accessor(sourceOf(fn)));
    if (accessors.length !== 1) return unsupported;
    return {
      rootId: cached(scopeVar)?.[scopeKey]?.id, gate: cached(gateVar)?.[gateKey],
      read: cached(readVar)?.[readKey], settings: cached(settingsVar)?.[settingsKey],
      signal: req.c[signalId].exports?.[keys[0][1]], services: cached(servicesVar)?.appServices,
      managerForHost: accessors[0],
    };
  }

  async function resolve(urls, expectedAuth) {
    const editor = document.querySelector('.ProseMirror[contenteditable="true"]');
    if (!editor || document.readyState !== "complete") return pending;
    const req = await runtimeFor(urls);
    if (!req) return unsupported;
    const bindings = discover(req);
    if (bindings.ok === false) return bindings;
    const { rootId, gate, signal, services, managerForHost, read, settings } = bindings;
    if (rootId == null || !signal || !services?.cumberbatch) return pending;
    const scope = editorScope(editor, rootId);
    if (!scope) return pending;
    if (typeof gate?.resolve !== "function" || typeof managerForHost !== "function"
      || typeof read !== "function" || typeof settings !== "function"
      || !Object.getOwnPropertyDescriptor(services, "cumberbatch")?.writable) return unsupported;
    if (expectedAuth !== "ssh") {
      const manager = managerForHost(scope, "local");
      const auth = await root.__cockpitNativePredictions.runtime.authFor(manager);
      if (!editor.isConnected) return pending;
      if (auth !== expectedAuth)
        return { ok: false, reason: auth === "unknown" ? "prediction-auth-unknown" : "prediction-auth-mismatch" };
    }
    const nativeEnabled = s => read(s.get.bind(s), settings().enabled) === true;
    return { scope, services, gate, signal, managerForHost, nativeEnabled, editor };
  }

  async function install(entries) {
    const state = root.__cockpitEnhancements, api = root.__cockpitNativePredictions;
    const epoch = generation, expectedAuth = liveAuth(state), service = state?.apiService;
    const eligible = () => epoch === generation && root.__cockpitEnhancements === state
      && expectedAuth && liveAuth(state) === expectedAuth && state.apiService === service && root.top === root
      && location.protocol === "app:" && location.hostname === "-" && location.pathname === "/index.html";
    const urls = runtimeEntries(entries);
    if (!eligible() || !api || !urls) return unsupported;
    if (release) return { ok: api.runtime.allow(), live: true };
    let installed = false;
    try {
      if (hasGraph(state)) return unsupported;
      const result = await resolve(urls, expectedAuth);
      if (result.ok === false) return result;
      if (!eligible() || release || hasGraph(state) || !result.editor.isConnected) return pending;
      const { scope, services, gate, signal, managerForHost, nativeEnabled } = result;
      const original = services.cumberbatch, previous = scope.get(gate, flag);
      if (typeof previous !== "boolean") return unsupported;
      api.runtime.register({ managerForHost, nativeEnabled, sampleViaManager: true });
      const predict = (target, onIneligible) => {
        if (!api.runtime.allow(target?.hostId))
          return original.requestUserMessagePrediction?.(target, onIneligible) ?? Promise.resolve(null);
        return api.runtime.serviceFor(scope, target.hostId, original).requestUserMessagePrediction(target, onIneligible);
      };
      const proxy = new Proxy(original, {
        get(target, key) {
          if (key === "requestUserMessagePrediction") return predict;
          if (key === "isEnabledByRemoteConfig") return api.runtime.settingsFor(scope, original)?.[key];
          return Reflect.get(target, key, target);
        },
      });
      release = () => {
        if (services.cumberbatch !== proxy) return;
        services.cumberbatch = original;
        if (!previous && scope.get(gate, flag) === true) scope.set(gate, flag, false);
      };
      installed = true;
      services.cumberbatch = proxy;
      if (!api.setReady(true)) throw Error("prediction-not-ready");
      // The native signal still reads the user's composer preference. Only
      // change the in-memory prediction flag, never persisted preferences.
      if (!previous) scope.set(gate, flag, true);
      if (scope.get(signal) !== nativeEnabled(scope)) throw Error("prediction-signal-mismatch");
      const reason = "native-predictions-live";
      state.nativePredictionPatchState = "active";
      state.nativePredictionPatchReason = reason;
      root.addEventListener("pagehide", dispose, { once: true });
      return { ok: true, live: true, reason };
    } catch {
      if (installed) api.runtime.dispose();
      return unsupported;
    }
  }

  // Windows may register preload only for the next document. The current
  // editor can still mount later, without a worker probe or a page reload.
  function schedule() {
    const state = root.__cockpitEnhancements;
    const auth = liveAuth(state);
    if (!auth || root.top !== root || release) return;
    const service = state.apiService;
    const epoch = ++generation;
    clearTimeout(timer);
    const current = () => epoch === generation && root.__cockpitEnhancements === state
      && state.apiService === service && liveAuth(state) === auth && !release;
    const delays = [250, 500, 1000, 2000, 4000, 8000, 15000];
    const attempt = async () => {
      if (!current()) return;
      if (graphReady(state)) return;
      if (document.readyState === "complete" && !hasGraph(state)) {
        const result = await install(Array.from(document.scripts, script => script.src));
        if (!current() || hasGraph(state)) return;
        if (result.reason !== pending.reason && !result.reason?.startsWith("prediction-auth-")) return;
        state.nativePredictionPatchReason = result.reason;
      }
      if (delays.length) timer = setTimeout(attempt, delays.shift());
    };
    timer = setTimeout(attempt, 0);
    root.addEventListener("pagehide", dispose, { once: true });
  }

  function dispose() {
    generation++;
    clearTimeout(timer);
    const restore = release;
    release = undefined;
    if (restore) root.__cockpitNativePredictions.setReady(false);
    root.removeEventListener("pagehide", dispose);
    try { restore?.(); } catch { /* scope already destroyed */ }
  }
  root.__cockpitLivePredictions = { install, dispose, runtimeEntries, schedule };
})();
