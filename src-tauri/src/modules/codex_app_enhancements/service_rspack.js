// Rspack duplicates factories in independent lazy routes. Keep the native
// selectors and submission pipeline, changing only their gates.
(() => {
  "use strict";
  const root = typeof window === "object" ? window : globalThis;
  const N = "[A-Za-z_$][\\w$]*";
  const fast = "globalThis.__cockpitNativeFast";
  const blobPolicyBlocked = "blob-scripts-blocked-by-csp";
  const pattern = source => new RegExp(source, "g");
  const escape = value => value.replace(/\$/g, "\\$");
  function speedCandidates(reader, state) {
    const assets = state?.rspackSpeedAssets;
    if (!assets) throw Error("speed-assets-unavailable");
    if (assets.entryScripts.length !== reader.entryScripts.length ||
        !assets.entryScripts.every((name, index) => name === reader.entryScripts[index])) {
      throw Error("speed-assets-build-mismatch");
    }
    const ids = names => names.flatMap(name => {
      const id = name.split(".")[0];
      return reader.has(id) && reader.urlFor(id).endsWith("/" + name) ? [id] : [];
    });
    return {
      hosts: ids(assets.hosts),
      menus: ids(assets.menus),
      modelQueries: ids(assets.modelQueries),
    };
  }

  function transformChunk({ url, source }, transform) {
    const patched = transform(source);
    return patched === null ? null : { url, source: patched };
  }

  function compileSpeed(candidates, patch) {
    const hosts = candidates.hosts.flatMap(id => {
      const module = patch(id, speedQueue);
      return module ? [{ id, module }] : [];
    });
    if (hosts.length !== 1) throw Error("speed-host-contract");
    const menus = candidates.menus.map(id => patch(id, speedMenu)).filter(Boolean);
    if (!menus.length) throw Error("speed-menu-contract");
    return { host: hosts[0].id, modules: [hosts[0].module, ...menus] };
  }

  function one(source, re, reason, optional = false) {
    const matches = [...source.matchAll(re)];
    if (optional && matches.length === 0) return null;
    if (matches.length !== 1) throw Error(reason);
    return matches[0];
  }

  function edit(source, match, value) {
    return source.slice(0, match.index) + value + source.slice(match.index + match[0].length);
  }

  function speedMenu(source) {
    const match = one(source, pattern(String.raw`\b(?<host>${N})=${N}\?\.hostId\?\?${N},(?<account>${N})=\(0,${N}\.${N}\)\(\k<host>\),${N}=(?<native>\k<account>\?\.authMethod==="chatgpt"\|\|\k<account>\?\.authMethod==="personalAccessToken"\|\|\k<account>\?\.authMethod==="amazonBedrock")(?=,${N}=\k<account>\?\.authMethod\?\?null;[\s\S]{0,650}serviceTierAccess:)`), "speed-menu-contract", true);
    if (!match) return null;
    const { host, account, native } = match.groups;
    return edit(source, match, match[0].replace(native, () => `(${native}||${fast}.allow(${host},${account}?.authMethod))`));
  }

  function speedQueue(source) {
    // Current desktop builds pass the thread's model provider after the eligibility callback.
    const queued = one(source, pattern(String.raw`async\(\)=>\{if\("local"===(?<manager>${N})\.getHostId\(\)&&await ${N}\.isUsingCopilotInference\(\)\)return!1;let (?<account>${N})=await \k<manager>\.getAccount\(\{priority:"critical"\}\);return (?<native>\k<account>\.account\?\.type==="chatgpt"\|\|\k<account>\.account\?\.type==="amazonBedrock")(?=\}(?:,\k<manager>\.getThreadModelProvider\(${N}\))?\)\},async writeServiceTier\()`), "speed-saved-request-contract", true);
    if (!queued) return null;
    const { manager, account, native } = queued.groups;
    source = edit(source, queued, queued[0].replace(native, () => `(${native}||${fast}.allow(${manager}.getHostId(),${account}.account?.type))`));

    const explicit = one(source, pattern(String.raw`let (?<options>${N})=${N}\.submissionOptions,[\s\S]{0,240}?(?<host>${N})=\k<options>\?\.executionHostId\?\?(?<manager>${N})\.getHostId\(\);[\s\S]{0,1700}?if\(null==\k<options>\.serviceTier\)return null;let\{account:(?<account>${N})\}=await \k<manager>\.getAccount\(\{priority:"critical"\}\);return (?<native>\k<account>\?\.type==="chatgpt"\|\|\k<account>\?\.type==="amazonBedrock")(?=\?\k<options>\.serviceTier:null\}\)\(\),)`), "speed-explicit-request-contract");
    const runtime = source.slice(explicit.index - 180, explicit.index)
      .match(new RegExp(String.raw`\{settings:${N},storage:${N},filesystem:${N},runtime:(${N})\}`))?.[1];
    if (!runtime) throw Error("speed-explicit-runtime-contract");
    const vars = explicit.groups;
    const allow = `${vars.host}==="local"&&!${vars.manager}.isCloudHost&&${fast}.allow(${vars.manager}.getHostId(),${vars.account}?.type)&&!await ${runtime}.isUsingCopilotInference()`;
    return edit(source, explicit, explicit[0].replace(vars.native, () => `(${vars.native}||${allow})`));
  }

  function wantsPredictions(state) {
    return state?.nativePredictions === true
      && (state.apiKeyAuthVerified === true || state.apiService === true || state.sshPredictions === true);
  }

  function allowsBlobScripts(document) {
    const policies = document.querySelectorAll('meta[http-equiv="Content-Security-Policy" i]');
    return Array.from(policies).every(meta => {
      const directives = meta.content.toLowerCase().split(';').map(value => value.trim().split(/\s+/));
      const find = name => directives.find(([directive]) => directive === name);
      const script = find('script-src-elem') ?? find('script-src') ?? find('default-src');
      return !script || script.includes('blob:');
    });
  }

  async function verifyRequestedDocument() {
    const state = root.__cockpitEnhancements;
    const wantSpeed = state?.nativeFast === true;
    const wantPredictions = wantsPredictions(state);
    if (!wantSpeed && !wantPredictions) return { ok: false, reason: "disabled" };
    const entries = [...(root.document?.scripts ?? [])].map(script => script.src)
      .filter(url => /^app:\/\/-\/assets\/\d+\.[a-f0-9]+\.js$/.test(url));
    // Only the live adapter can handle a split entry without reading all scripts.
    const live = wantPredictions
      && root.__cockpitLivePredictions?.runtimeEntries(entries);
    if (!entries.length || (entries.length > 8 && !live)) return { ok: false, reason: "unsupported-entry" };
    const read = async url => {
      const response = await root.fetch(url, { signal: AbortSignal.timeout(6000) });
      if (!response.ok) throw Error("asset-unavailable");
      const source = await response.text();
      if (source.length > 24 * 1024 * 1024) throw Error("source-limit");
      return source;
    };
    try {
      if (!allowsBlobScripts(root.document)) {
        if (live && state.nativePredictionPatchState !== "active")
          return await root.__cockpitLivePredictions.install(entries);
        if (wantPredictions) return state.nativePredictionPatchState === "active"
          ? { ok: true } : { ok: false, reason: state.nativePredictionPatchReason || "prediction-preload-required" };
        return { ok: false, reason: blobPolicyBlocked };
      }
      if (entries.length > 8) return { ok: false, reason: "unsupported-entry" };
      const roots = new Map(await Promise.all(entries.map(async url => [url, await read(url)])));
      const html = entries.map(url => '<script src="' + url + '"></script>').join("");
      const rspack = root.__cockpitPredictionRspack;
      const reader = rspack.chunkReader(html, url => roots.get(url));
      const verifySpeed = async () => {
        const candidates = speedCandidates(reader, state);
        await Promise.all([...new Set([...candidates.hosts, ...candidates.menus])].map(async id => {
          const url = reader.urlFor(id);
          roots.set(url, await read(url));
        }));
        compileSpeed(candidates, (id, transform) => transformChunk(reader(id), transform));
      };
      const verifyPredictions = async () => {
        await Promise.all(Object.entries(rspack.selectLayout(reader)).map(async ([kind, id]) => {
          const source = await read(reader.urlFor(id));
          const result = rspack.transform(source, kind, id);
          if (!result.ok) throw Error(result.reason);
        }));
      };
      const checks = [];
      if (wantPredictions) checks.push(verifyPredictions());
      if (wantSpeed) checks.push(verifySpeed());
      const outcomes = await Promise.allSettled(checks);
      if (outcomes.some(result => result.status === "fulfilled")) return { ok: true };
      return { ok: false, reason: outcomes[0].reason?.message || "rspack-contract-failed" };
    } catch (error) {
      return { ok: false, reason: error.message || "rspack-contract-failed" };
    }
  }

  function ultraReasoning(source) {
    const match = one(source, pattern(String.raw`authMethod:(?<host>${N}\.hostId)===${N}\.${N}\?(?<auth>${N}\.authMethod):null,[^;]{0,900}includeUltraReasoningEffort:(?<gate>\(0,${N}\.${N}\)\(${N},"1186680773"\)),isAuthLoading:[\s\S]{0,550}?isCustomModelProvider:(?<custom>\(0,${N}\.${N}\)\(${N}\)),workspaceDependenciesEnabled:`), "ultra-reasoning-contract");
    const { host, auth, gate, custom } = match.groups;
    return edit(source, match, match[0].replace(gate,
      () => `${fast}.includeUltra(${gate},${host},${auth},${custom},null)`));
  }

  function ultraModelQuery(source) {
    const match = one(source, pattern(String.raw`\{additionalAvailableModels:${N},authMethod:(?<auth>${N}),enabledReasoningEfforts:${N},hostId:(?<host>${N}),includeUltraReasoningEffort:(?<requested>${N})=!0,limit:${N}=100,specialty:${N},teamCatalog:(?<team>${N})\},\{get:(?<get>${N}),queryClient:${N},scope:${N}\}\)=>\{[^;]{1,1200}?(?<custom>${N})=\(0,${N}\.${N}\)\(${N}\),[^;]{1,1200}?(?<selected>${N})=(?<native>\k<requested>&&\k<get>\(${N}\.${N},"1186680773"\));(?=return\{queryKey:)`), "ultra-model-query-contract", true);
    if (!match) return null;
    const { auth, host, requested, team, custom, selected, native } = match.groups;
    if (!source.slice(match.index, match.index + 3500).includes(`includeUltraReasoningEffort:${selected},isCustomModelProvider:${custom}`))
      throw Error("ultra-model-selector-contract");
    return edit(source, match, match[0].replace(native,
      () => `${requested}&&${fast}.includeUltra(${native},${host},${auth},${custom},${team})`));
  }

  // 26.1215 bundles the picker and model query in the same async chunk.
  // Keep the caller's opt-out, provider selection and team catalog checks.
  function prepareUltraChunk(reader, state, modules) {
    const assets = state.rspackSpeedAssets;
    if (!state.nativeFast || !state.apiKeyAuthVerified || !assets?.hosts || !assets.modelQueries) return null;
    const candidates = speedCandidates(reader, state);
    const shared = candidates.hosts.filter(id => candidates.modelQueries.includes(id));
    if (shared.length !== 1) return null;
    const url = reader.urlFor(shared[0]);
    const chunk = modules.find(m => m.url === url) ?? reader(shared[0]);
    const picker = one(chunk.source, pattern(String.raw`authMethod:"local"===(?<host>${N}\.hostId)\?(?<auth>${N}\.authMethod):null,[^;]{0,1100}?includeUltraReasoningEffort:(?<gate>${N}\.\w+\(${N},"1186680773"\)),isAuthLoading:"local"!==\k<host>\|\|`), "ultra-picker", true);
    if (!picker) return null;
    const query = one(chunk.source, pattern(String.raw`\{additionalAvailableModels:${N},authMethod:(?<auth>${N}),enabledReasoningEfforts:${N},hostId:(?<host>${N}),includeUltraReasoningEffort:(?<requested>${N})=!0,limit:${N},teamCatalog:(?<team>${N}),conversationId:${N}\},\{get:(?<get>${N}),queryClient:${N},scope:${N}\}\)=>\{[\s\S]{1,900}?,(?<custom>${N})=${N}\.c\(${N},${N}\),${N}=\k<custom>&&null==${N},[\s\S]{1,1900}?select:\k<get>\(${N},\{additionalAvailableModels:${N},apiKeyDaybreakSupported:${N},authMethod:\k<auth>,[^;]{1,250}?includeUltraReasoningEffort:\k<requested>&&(?<gate>\k<get>\(${N}\.\w+,"1186680773"\))\}\)`), "ultra-selector", true);
    if (!query) return null;
    let source = chunk.source;
    for (const match of [picker, query].sort((a,b) => b.index - a.index)) {
      const { gate, host, auth, custom, team } = match.groups;
      const call = `${fast}.includeUltra(${gate},${host},${auth},${custom ?? "true"},${team ?? "null"})`;
      source = edit(source, match, match[0].replace(gate, () => call));
    }
    return { url, source };
  }

  function preloadSameOrigin(reader, state, publish, load) {
    const runtime = root.__cockpitNativePredictions;
    const owner = state.owner;
    const requested = wantsPredictions(state);
    let predictions = false, predictionError, ultra, ultraError;
    const current = () => root.__cockpitEnhancements?.owner === owner
      && (!predictions || wantsPredictions(root.__cockpitEnhancements))
      && (!ultra || root.__cockpitEnhancements.nativeFast && root.__cockpitEnhancements.apiKeyAuthVerified);
    const finish = (patchState, reason) => {
      if (!current()) return;
      const config = root.__cockpitEnhancements;
      const features = [config.nativeFast, config.quotaCompat, config.apiKeyAuthVerified, config.apiService]
        .map(value => value === true ? "1" : "0").join("") + (requested ? "1" : "");
      Object.assign(config, {
        nativePatchState: patchState === "pending" ? "preloading" : patchState,
        nativePatchMode: "rspack-predictions",
        nativePatchReason: reason,
        nativePatchFeatures: features,
        nativePatchRequestedFeatures: features,
        nativePredictionPatchState: predictions ? patchState : requested ? "unsupported" : "disabled",
        nativePredictionPatchReason: requested ? predictionError || reason : undefined,
        nativeUltraPatchReason: ultraError || (ultra ? reason : undefined),
        nativeUltraPatchState: ultra ? patchState : "disabled",
      });
    };
    try {
      if (!publish) throw Error("prediction-preload-required");
      const modules = [];
      if (requested) {
        try {
          modules.push(...root.__cockpitPredictionRspack.prepareSameOrigin(reader, state.rspackSpeedAssets));
          predictions = true;
        } catch (error) { predictionError = error.message; }
      }
      try { ultra = prepareUltraChunk(reader, state, modules); }
      catch (error) { ultraError = error.message; if (!predictions) throw error; }
      if (ultra) {
        const index = modules.findIndex(m => m.url === ultra.url);
        if (index < 0) modules.push(ultra);
        else modules[index] = ultra;
      }
      if (!modules.length) throw Error(predictionError || "ultra-selector-unavailable");
      // The native imports resolve to the original URLs and reuse their ESM
      // cache. Warm every route so settings still work after the bounded CDP worker exits.
      publish(modules);
      root.__cockpitNativeInstallStarted = true;
      const reason = predictions ? "prediction-preloading" : "ultra-preloading";
      finish("pending", reason);
      if (predictions) runtime.setReady(true);
      Promise.all(modules.map(({ url }) => load(url))).then(imports => {
        if (!current()) return;
        if (!imports.every(module => module.__cockpitPredictionChunk === true))
          throw Error("prediction-chunk-response-missed");
        finish("active", predictions ? "rspack-predictions-installed" : "rspack-ultra-installed");
      }).catch(error => {
        if (!current()) return;
        root.__cockpitNativeInstallStarted = false;
        if (predictions) runtime.setReady(false);
        finish("unsupported", error.message === "prediction-chunk-response-missed" ? error.message : "prediction-module-load-failed");
      });
      if (predictions) root.addEventListener("pagehide", () => runtime.runtime.dispose(), { once: true });
      return { ok: true, reason, predictions: { ok: predictions, reason: predictionError },
        ultra: { ok: Boolean(ultra), reason: ultraError } };
    } catch (error) {
      finish("unsupported", error.message);
      return { ok: false, reason: error.message };
    }
  }

  function preload(html, read, publish, load = url => import(url)) {
    const state = root.__cockpitEnhancements;
    const rspack = root.__cockpitPredictionRspack;
    const reader = rspack.chunkReader(html, read);
    if (!reader) return null;
    const chunks = new Map();
    const readChunk = id => {
      if (!chunks.has(id)) chunks.set(id, reader(id));
      return chunks.get(id);
    };
    readChunk.has = reader.has;
    const wantSpeed = state?.nativeFast === true;
    const wantPredictions = wantsPredictions(state);
    const blobAllowed = allowsBlobScripts(new root.DOMParser().parseFromString(html, 'text/html'));
    if (!blobAllowed && (wantPredictions || wantSpeed && state.apiKeyAuthVerified)) {
      const result = preloadSameOrigin(reader, state, publish, load);
      return { mode: "rspack", predictions: { ok: false, reason: result.reason }, ...result };
    }
    const modules = new Map();
    const prepare = (enabled, build) => {
      if (!enabled) return { ok: false, reason: "disabled" };
      if (!blobAllowed) return { ok: false, reason: blobPolicyBlocked };
      try {
        const batch = build();
        for (const module of batch) modules.set(module.url, module);
        return { ok: true };
      } catch (error) {
        return { ok: false, reason: error.message };
      }
    };
    const patch = (id, transform) => {
      const chunk = readChunk(id);
      return transformChunk(modules.get(chunk.url) ?? chunk, transform);
    };
    let candidates, host;
    const speed = prepare(wantSpeed, () => {
      candidates = speedCandidates(reader, state);
      const compiled = compileSpeed(candidates, patch);
      host = compiled.host;
      return compiled.modules;
    });
    const ultra = prepare(speed.ok, () => {
      const queries = candidates.modelQueries.map(id => patch(id, ultraModelQuery)).filter(Boolean);
      if (!queries.length) throw Error("ultra-model-query-contract");
      return [patch(host, ultraReasoning), ...queries];
    });
    const predictions = prepare(wantPredictions, () => {
      const readWithPreparedModules = id => {
        const chunk = readChunk(id);
        return modules.get(chunk.url) ?? chunk;
      };
      readWithPreparedModules.has = readChunk.has;
      const result = rspack.prepare(html, read, readWithPreparedModules);
      if (!result.ok) throw Error(result.reason);
      return result.modules;
    });
    const ok = rspack.installModules([...modules.values()], () => root.__cockpitNativePredictions?.runtime.dispose());
    const reason = ok ? "rspack-contracts-installed"
      : modules.size ? "rspack-install-failed"
      : [speed, predictions].find(result => result.reason !== "disabled")?.reason ?? "rspack-contracts-disabled";
    const mask = [wantSpeed, state?.quotaCompat, state?.apiKeyAuthVerified, state?.apiService]
      .map(value => value === true ? "1" : "0").join("") + (state?.nativePredictions ? "1" : "");
    if (state) {
      root.__cockpitNativePredictions?.setReady(ok && predictions.ok);
      Object.assign(state, {
        nativePatchState: ok ? "active" : "unsupported",
        nativePatchMode: "rspack",
        nativePatchReason: reason,
        nativePatchFeatures: mask,
        nativePatchRequestedFeatures: mask,
        nativePredictionPatchState: wantPredictions ? ok && predictions.ok ? "ready" : "unsupported" : "disabled",
        nativePredictionPatchReason: predictions.reason ?? (ok ? undefined : "rspack-install-failed"),
      });
    }
    return { ok, reason, mode: "rspack", speed, ultra, predictions };
  }

  root.__cockpitServiceRspack = { preload, verifyRequestedDocument };
  root.__cockpitLivePredictions?.schedule?.();
})();
