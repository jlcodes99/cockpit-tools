((state, reasoningDefaults) => {
  const { payload, handledSelectedModel } = state;
  const models = Array.isArray(payload.models)
    ? payload.models.filter((item) => item && typeof item.id === "string" && item.id.trim() !== "")
    : [];
  const modelIds = models.map((item) => String(item.id));
  const modelMeta = {};
  for (const item of models) modelMeta[String(item.id).trim().toLowerCase()] = item;
  const shellToUpstream = {};
  const rawShells = payload.shells && typeof payload.shells === "object" ? payload.shells : {};
  for (const [shell, upstream] of Object.entries(rawShells)) {
    const key = String(shell || "").trim().toLowerCase();
    const value = String(upstream || "").trim();
    if (key && value) shellToUpstream[key] = value;
  }
  const selectedModel =
    typeof payload.selectedModel === "string" && payload.selectedModel.trim() !== ""
      ? payload.selectedModel.trim()
      : (modelIds[0] || "");
  const root = window.__cockpitCodexInjection || (window.__cockpitCodexInjection = {});
  root.hostHeartbeatAt = Date.now();
  root.hostAvailable = true;
  root.mode = "deepseek-official-picker";
  // Remember only IDs actually offered by this managed picker. A historical
  // model can be stale after changing providers. Unknown user-defined IDs
  // and explicit per-request selections must still pass through untouched.
  const retired = root.retiredPickerModels || new Set();
  for (const id of root.pickerModelIds || []) {
    if (!modelMeta[id] && !shellToUpstream[id]) retired.add(id);
  }
  root.pickerModelIds = [...Object.keys(modelMeta), ...Object.keys(shellToUpstream)];
  for (const id of root.pickerModelIds) retired.delete(id);
  root.retiredPickerModels = retired;
  root.selectedModel = selectedModel;
  const staleBar = document.querySelector("[data-cockpit-deepseek-bar]");
  if (staleBar) staleBar.remove();
  if (handledSelectedModel && root.pendingSelectedModel === handledSelectedModel) {
    root.pendingSelectedModel = null;
  }
  const displayName = {};
  for (const item of models) displayName[String(item.id)] = item.name || String(item.id);
  const reasoningLevels = payload.reasoningLevels || reasoningDefaults;
  const defaultReasoningEffort = payload.defaultReasoningEffort || "high";
  const reasoningDescriptors = () => reasoningLevels.map((effort) => ({
    effort,
    reasoningEffort: effort,
    description: effort,
  }));
  const applyReasoningMetadata = (item) => {
    if (!item || typeof item !== "object") return;
    const levels = reasoningDescriptors();
    // The desktop app has used both camelCase and snake_case model metadata
    // across releases. Keep both shapes in sync so DeepSeek exposes its
    // actual low/high/max picker instead of inheriting Codex defaults.
    item.defaultReasoningEffort = defaultReasoningEffort;
    item.supportedReasoningEfforts = levels;
    item.default_reasoning_level = defaultReasoningEffort;
    item.supported_reasoning_levels = levels;
  };
  const applyInputMetadata = (item, official) => {
    if (!item || typeof item !== "object") return;
    const meta = modelMeta[String(official || "").trim().toLowerCase()];
    const supportsImage = Boolean(meta && meta.vision);
    const modalities = supportsImage ? ["text", "image"] : ["text"];
    const hasAudio = [item.inputModalities, item.input_modalities]
      .some(inputs => Array.isArray(inputs) && inputs.includes("audio"));
    if (meta?.audio === true || (meta?.audio == null && hasAudio)) modalities.push("audio");
    // Same dual-shape rule as reasoning metadata: the app reads one of these
    // depending on release, and a missing value would hide image input.
    item.inputModalities = modalities;
    item.input_modalities = modalities;
    item.supportsImageDetailOriginal = false;
    item.supports_image_detail_original = false;
  };
  const listMethods = { "model/list": true, "list-models-for-host": true };
  const writeMethods = {
    "thread/start": true,
    "turn/start": true,
    "thread/resume": true,
    "thread/compact/start": true,
    "set-default-model-config-for-host": true,
    "config/value/write": true,
  };
  const normalize = (value) => String(value || "").trim().toLowerCase();
  const toUpstream = (value) => {
    const slug = normalize(value);
    if (!slug) return null;
    if (shellToUpstream[slug]) return shellToUpstream[slug];
    return modelMeta[slug] ? String(modelMeta[slug].id) : null;
  };
  const keepSlug = (value) => Boolean(toUpstream(value));
  const reportSelected = (value) => {
    const upstream = toUpstream(value);
    if (!upstream || upstream === selectedModel || upstream === handledSelectedModel) return;
    root.pendingSelectedModel = upstream;
  };
  const descriptor = (official) => {
    const item = {
      model: official,
      id: official,
      slug: official,
      name: displayName[official] || official,
      displayName: displayName[official] || official,
      display_name: displayName[official] || official,
      description: displayName[official] || official,
      hidden: false,
      visibility: "list",
      isDefault: official === selectedModel,
    };
    applyReasoningMetadata(item);
    applyInputMetadata(item, official);
    return item;
  };
  const patchItem = (item) => {
    if (!item || typeof item !== "object") return false;
    const official = toUpstream(item.model || item.slug || item.id);
    if (!official) return false;
    item.hidden = false;
    item.visibility = "list";
    const name = displayName[official];
    item.displayName = name;
    item.display_name = name;
    item.name = name;
    item.description = name;
    item.model = official;
    item.slug = official;
    item.id = official;
    applyReasoningMetadata(item);
    applyInputMetadata(item, official);
    return true;
  };
  // 只认真正的模型描述符：每一项都必须有 slug，并带模型展示字段。
  // 队列、线程、项目列表同样是数组，宽松判定会把它们当成模型列表改写。
  const isModelArray = (value) => Array.isArray(value) && value.length > 0 && value.every((item) => {
    if (!item || typeof item !== "object") return false;
    if (typeof item.slug !== "string" || item.slug.trim() === "") return false;
    return (
      typeof item.display_name === "string" ||
      typeof item.displayName === "string" ||
      typeof item.description === "string"
    );
  });
  const patchModelArray = (value) => {
    if (!isModelArray(value)) return false;
    for (let index = value.length - 1; index >= 0; index -= 1) {
      const slug = value[index]?.model || value[index]?.slug || value[index]?.id;
      if (!keepSlug(slug)) {
        value.splice(index, 1);
        continue;
      }
      patchItem(value[index]);
    }
    const have = new Set(value.map((item) => normalize(item.model || item.slug || item.id)));
    for (const official of modelIds) {
      if (!have.has(official)) value.unshift(descriptor(official));
    }
    return true;
  };
  const patchContainer = (value, depth) => {
    if (!value || typeof value !== "object" || depth > 5) return false;
    let changed = patchModelArray(value);
    if (patchModelArray(value.models)) changed = true;
    if (patchModelArray(value.data)) changed = true;
    if (value.result && patchContainer(value.result, depth + 1)) changed = true;
    if (value.message?.result && patchContainer(value.message.result, depth + 1)) changed = true;
    return changed;
  };
  // 只有用户在 Codex 里显式切模型（默认模型配置、config 写入）才算切换；
  // 发消息时的 turn/start、thread/start 也会带 model 字段，那是当次请求用的模型，
  // 不能据此写配置——turn 进行中改后端状态会让服务端队列失效。
  const switchMethods = { "set-default-model-config-for-host": true, "config/value/write": true };
  const rewriteOutgoing = (method, params) => {
    if (!params || typeof params !== "object") return;
    const reportable = switchMethods[method] === true;
    if (method === "config/value/write") {
      const key = String(params.key || params.path || params.name || "");
      if (key.toLowerCase().includes("model") && params.value != null) {
        reportSelected(String(params.value));
        const upstream = toUpstream(params.value);
        if (upstream) params.value = upstream;
      }
    }
    // sendRequest passes the parameters directly. The desktop bridge can
    // wrap those same parameters in a {method, params} envelope.
    for (const target of [params, params.params]) {
      if (!target || typeof target !== "object" || !target.model) continue;
      if (method === "thread/resume" && retired.has(normalize(target.model)) && modelMeta[normalize(selectedModel)]) {
        target.model = selectedModel;
      }
      if (reportable) reportSelected(target.model);
      const upstream = toUpstream(target.model);
      if (upstream) target.model = upstream;
    }
    if (params.request && typeof params.request === "object") rewriteOutgoing(params.request.method, params.request.params || params.request);
  };
  const wrapResult = (method, result) => {
    if (listMethods[method]) {
      try { patchContainer(result, 0); } catch {}
    }
    return result;
  };
  const wrapInvoke = (method, params, invoke) => {
    if (writeMethods[method]) {
      try { rewriteOutgoing(method, params); } catch {}
    }
    const result = invoke();
    if (!listMethods[method] || result == null) return result;
    if (typeof result.then === "function") return result.then((value) => wrapResult(method, value));
    return wrapResult(method, result);
  };
  const patchStatsigConfig = (name, config) => {
    if (String(name || "") !== "107580212" || !config?.value || typeof config.value !== "object") return config;
    const available = Array.isArray(config.value.available_models) ? [...config.value.available_models] : [];
    for (const slug of modelIds) if (!available.includes(slug)) available.push(slug);
    config.value = { ...config.value, available_models: available, use_hidden_models: false };
    return config;
  };
  const patchStatsig = () => {
    const statsig = window.__STATSIG__ || globalThis.__STATSIG__;
    if (!statsig || typeof statsig !== "object") return;
    const clients = [statsig.firstInstance, typeof statsig.instance === "function" ? statsig.instance() : null]
      .concat(statsig.instances && typeof statsig.instances === "object" ? Object.values(statsig.instances) : [])
      .filter(Boolean);
    for (const client of clients) {
      if (typeof client.getDynamicConfig !== "function" || client.__cockpitModelPatched) continue;
      const original = client.getDynamicConfig.bind(client);
      client.getDynamicConfig = (name, options) => root.officialPickerHooks.patchStatsigConfig(name, original(name, options));
      client.__cockpitModelPatched = true;
    }
  };
  const wrapFunction = (original) => {
    if (typeof original !== "function" || original.__cockpitOfficialPickerWrapped) return original;
    const wrapped = function(method, params, options) {
      return root.officialPickerHooks.wrapInvoke(String(method || ""), params, () => options == null ? original.call(this, method, params) : original.call(this, method, params, options));
    };
    wrapped.__cockpitOfficialPickerWrapped = true;
    return wrapped;
  };
  const patchSendRequest = (target) => {
    if (!target || typeof target.sendRequest !== "function" || target.__cockpitOfficialPickerPatched) return false;
    target.sendRequest = wrapFunction(target.sendRequest.bind(target));
    target.__cockpitOfficialPickerPatched = true;
    return true;
  };
  const wrapBridge = () => {
    const bridge = window.electronBridge;
    if (!bridge || typeof bridge.sendMessageFromView !== "function" || bridge.__cockpitOfficialPickerPatched) return;
    const original = bridge.sendMessageFromView.bind(bridge);
    bridge.sendMessageFromView = function(message) {
      try {
        const method = message?.type || message?.method;
        if (method) root.officialPickerHooks.rewriteOutgoing(String(method), message);
        if (message?.request) root.officialPickerHooks.rewriteOutgoing(String(message.request.method || ""), message.request.params || message.request);
      } catch {}
      return original(message);
    };
    bridge.__cockpitOfficialPickerPatched = true;
  };
  const installHooks = () => {
    if (root.officialPickerInstalled) return;
    root.officialPickerInstalled = true;
    const originalParse = JSON.parse;
    JSON.parse = function(text, reviver) {
      const value = originalParse.apply(this, arguments);
      try { root.officialPickerHooks.patchContainer(value, 0); } catch {}
      return value;
    };
    const originalDefine = Object.defineProperty;
    Object.defineProperty = function(obj, prop, desc) {
      if (desc && (prop === "sendRequest" || prop === "setMessageHandler") && typeof desc.value === "function") {
        if (prop === "sendRequest") {
          desc = Object.assign({}, desc, { value: wrapFunction(desc.value) });
        } else {
          const originalSet = desc.value;
          desc = Object.assign({}, desc, {
            value: function(handler) {
              return originalSet.call(this, typeof handler === "function" ? wrapFunction(handler) : handler);
            },
          });
        }
      }
      return originalDefine.call(this, obj, prop, desc);
    };
  };
  root.officialPickerHooks = { wrapInvoke, patchStatsigConfig, rewriteOutgoing, patchContainer };
  installHooks();
  wrapBridge();
  patchStatsig();
  patchSendRequest(root.appServerClient);
  const pendingMeta = typeof root.pendingSelectedModel === "string"
    ? modelMeta[normalize(root.pendingSelectedModel)]
    : null;
  const pendingSelectedModel = pendingMeta
    && pendingMeta.id !== selectedModel
    && pendingMeta.id !== handledSelectedModel
    ? String(pendingMeta.id)
    : null;
  return { selectedModel: pendingSelectedModel };
    })
