import type { CodexModelProvider } from "../services/codexModelProviderService";
import type { CodexAccount } from "../types/codex";

export type CodexProviderModelCapabilities = Record<string, { supportsVision?: boolean; supportsAudio?: boolean }>;

/** Leave absent capabilities unknown. Declaring audio must not disable default image support. */
export function modelInputStates(
  capabilities: CodexProviderModelCapabilities | undefined,
  field: "supportsVision" | "supportsAudio",
): Record<string, boolean> {
  return Object.fromEntries(Object.entries(capabilities ?? {}).flatMap(([model, item]) => {
    const id = model.trim().toLowerCase();
    const value = item[field];
    return id && typeof value === "boolean" ? [[id, value]] : [];
  }));
}

export function modelCapabilitiesFromAccount(
  account: Pick<CodexAccount, "api_model_vision_support" | "api_model_audio_support">,
): CodexProviderModelCapabilities {
  const vision = account.api_model_vision_support ?? {};
  const audio = account.api_model_audio_support ?? {};
  const ids = new Set([...Object.keys(vision), ...Object.keys(audio)]);
  return Object.fromEntries([...ids].map(id => [id, {
    ...(typeof vision[id] === "boolean" ? { supportsVision: vision[id] } : {}),
    ...(typeof audio[id] === "boolean" ? { supportsAudio: audio[id] } : {}),
  }]));
}

/** A URL match links the provider, but must not replace a relay or manually entered key. */
export function resolveCodexAutofillKeyId(
  saved: readonly { id: string }[],
  previousId: string,
  manual: boolean,
): string {
  if (manual) return "";
  return saved.some((key) => key.id === previousId) ? previousId : saved[0]?.id ?? "";
}

/** Optional per-credential model settings. Missing fields inherit legacy provider defaults. */
export interface CodexProviderModelConfig {
  modelCatalog?: string[];
  responsesTools?: "auto" | "search" | "code_mode_only";
  modelContextWindows?: Record<string, number>;
  supportsVision?: boolean;
  modelCapabilities?: CodexProviderModelCapabilities;
  visionRoutingModel?: string | null;
}

export function cloneCodexProviderModelConfig(config: CodexProviderModelConfig): CodexProviderModelConfig {
  return {
    ...(config.modelCatalog !== undefined ? { modelCatalog: [...config.modelCatalog] } : {}),
    ...(config.modelContextWindows !== undefined ? { modelContextWindows: { ...config.modelContextWindows } } : {}),
    ...(config.responsesTools !== undefined ? { responsesTools: config.responsesTools } : {}),
    ...(config.supportsVision !== undefined ? { supportsVision: config.supportsVision } : {}),
    ...(config.modelCapabilities !== undefined ? {
      modelCapabilities: Object.fromEntries(Object.entries(config.modelCapabilities).map(([model, capability]) => [model, { ...capability }])),
    } : {}),
    ...(config.visionRoutingModel !== undefined ? { visionRoutingModel: config.visionRoutingModel } : {}),
  };
}

/** Resolve by credential, never by display name: names are optional and need not be unique. */
export function resolveCodexModelProviderForApiKey(
  provider: CodexModelProvider,
  apiKey?: string | null,
): CodexModelProvider {
  const key = provider.apiKeys.find((item) => apiKey?.trim() && item.apiKey.trim() === apiKey.trim());
  if (!key) return provider;
  const config = cloneCodexProviderModelConfig(key);
  // Once a key owns a catalog, inherited metadata can only refer to models in that catalog.
  const modelIds = config.modelCatalog === undefined ? null : new Set(config.modelCatalog.map((model) => model.toLowerCase()));
  const contexts = modelIds && config.modelContextWindows === undefined
    ? Object.fromEntries(Object.entries(provider.modelContextWindows ?? {}).filter(([model]) => modelIds.has(model.toLowerCase())))
    : config.modelContextWindows ?? provider.modelContextWindows;
  const capabilities = modelIds && config.modelCapabilities === undefined
    ? Object.fromEntries(Object.entries(provider.modelCapabilities ?? {}).filter(([model]) => modelIds.has(model.toLowerCase())))
    : config.modelCapabilities ?? provider.modelCapabilities;
  const inheritedVisionModel = provider.visionRoutingModel && (!modelIds || modelIds.has(provider.visionRoutingModel.toLowerCase()))
    ? provider.visionRoutingModel : undefined;
  // Empty arrays/maps and an explicit null routing model are preserved opt-outs.
  return { ...provider, ...config, modelContextWindows: contexts, modelCapabilities: capabilities,
    visionRoutingModel: config.visionRoutingModel === null ? undefined : config.visionRoutingModel ?? inheritedVisionModel };
}
