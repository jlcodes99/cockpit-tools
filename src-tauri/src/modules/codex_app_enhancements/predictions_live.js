// Codex can finish loading before the browser worker has a profile. Reuse
// the mounted editor and local manager, never reload an existing conversation.
(() => {
  const root = window;
  if (root.__cockpitLivePredictions) return;
  const flag = "4290031608";
  let release, timer, generation = 0;
  const boundService = state => state?.nativePredictions === true
    && state.apiService === true && state.apiKeyAuthVerified === false;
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

  // 26.1215 splits the bootstrap into 24 scripts. Resolve just the runtime
  // by module id; its content hash is specific to each desktop build.
  function runtimeEntry(entries) {
    const matches = entries.filter(url => /^app:\/\/-\/assets\/348410\.[a-f0-9]+\.js$/.test(url));
    return matches.length === 1 ? matches[0] : null;
  }

  async function resolve(url, service) {
    const editor = document.querySelector('.ProseMirror[contenteditable="true"]');
    if (!editor || document.readyState !== "complete") return pending;
    // Like the speed menu, only import entry modules already used by this page.
    const req = (await import(url)).__webpack_require__;
    if (!req?.c || !req.m || String(req.j) !== "348410") return unsupported;
    const cached = id => req.c[id]?.exports;
    const gate = cached("OMIV")?.J, signal = cached("dlg1")?.S;
    const services = cached("GaA7")?.appServices;
    const managerForHost = cached("Dgwo")?.V;
    const read = cached("RxZZ")?.C, settings = cached("B4HU")?.W;
    const scope = editorScope(editor, cached("OWtl")?.u?.id);
    if (!scope || !signal || !services?.cumberbatch) return pending;
    if (!String(req.m.dlg1).includes('"' + flag + '"') || !String(req.m.dlg1).includes('appServices.cumberbatch')
      || !String(req.m.B4HU).includes('composer-predictions-enabled')
      || typeof gate?.resolve !== "function" || typeof managerForHost !== "function"
      || typeof read !== "function" || typeof settings !== "function"
      || !Object.getOwnPropertyDescriptor(services, "cumberbatch")?.writable) return unsupported;
    const manager = managerForHost(scope, "local");
    const auth = await manager.getAuthMethod();
    if (!editor.isConnected || (service ? auth !== "chatgpt" : !["apiKey", "apikey"].includes(auth))) return pending;
    const nativeEnabled = s => read(s.get.bind(s), settings().enabled) === true;
    return { scope, services, gate, signal, managerForHost, nativeEnabled, editor };
  }

  async function install(entries) {
    const state = root.__cockpitEnhancements, api = root.__cockpitNativePredictions;
    const epoch = generation, service = boundService(state);
    const eligible = () => epoch === generation && root.__cockpitEnhancements === state
      && state?.nativePredictions === true && root.top === root
      && (service ? boundService(state) : state.apiKeyAuthVerified === true && !state.apiService)
      && location.protocol === "app:" && location.hostname === "-" && location.pathname === "/index.html";
    const url = runtimeEntry(entries);
    if (!eligible() || !api || !url) return unsupported;
    if (release) return { ok: api.runtime.allow("local"), live: true };
    let installed = false;
    try {
      if (hasGraph(state)) return unsupported;
      const result = await resolve(url, service);
      if (result.ok === false) return result;
      if (!eligible() || release || hasGraph(state) || !result.editor.isConnected) return pending;
      const { scope, services, gate, signal, managerForHost, nativeEnabled } = result;
      const original = services.cumberbatch, previous = scope.get(gate, flag);
      if (typeof previous !== "boolean") return unsupported;
      api.runtime.register({ managerForHost, nativeEnabled, sampleViaManager: true });
      const adapter = api.runtime.serviceFor(scope, "local", original);
      const proxy = new Proxy(original, {
        get(target, key) {
          if (key === "isEnabledByRemoteConfig" || key === "requestUserMessagePrediction") return adapter[key];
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
    if (!boundService(state) || root.top !== root || release) return;
    const epoch = ++generation;
    clearTimeout(timer);
    const current = () => epoch === generation && root.__cockpitEnhancements === state
      && boundService(state) && !release;
    const delays = [250, 500, 1000, 2000, 4000, 8000, 15000];
    const attempt = async () => {
      if (!current()) return;
      if (graphReady(state)) return;
      if (document.readyState === "complete" && !hasGraph(state)) {
        const result = await install(Array.from(document.scripts, script => script.src));
        if (!current() || result.reason !== pending.reason) return;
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
  root.__cockpitLivePredictions = { install, dispose, runtimeEntry, schedule };
})();
