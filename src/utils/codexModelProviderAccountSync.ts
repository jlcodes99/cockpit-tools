import { resolveAccountUsageBaseUrl, isOpenAIOfficialUsageUrl, OPENAI_OFFICIAL_USAGE_BASE_URL } from "./openaiOfficialUsage";
import type {
  CodexAccount,
  CodexApiProviderMode,
  CodexProviderWireApi,
} from "../types/codex";
import type { CodexModelProvider } from "../services/codexModelProviderService";
import { isApiKeyFunProviderBaseUrl } from "./apikeyFunLinks";
import {
  CODEX_API_PROVIDER_CUSTOM_ID,
  DEEPSEEK_API_PROVIDER_ID,
  resolveCodexApiProviderPresetId,
} from "./codexProviderPresets";
import { resolveCodexProviderCapabilityProfile } from "./codexProviderGateway";
import {
  modelCapabilitiesFromAccount, modelInputStates, resolveCodexModelProviderForApiKey,
  type CodexProviderModelCapabilities,
} from "./codexModelProviderKeyConfig";
import { resolveCodexModelProviderAccountName } from "./codexModelProviderAccountName";
import { resolveProviderModelVisionState } from "./codexModelProviderVision";

export interface CodexModelProviderAccountSnapshot {
  apiBaseUrl: string;
  apiProviderMode: CodexApiProviderMode;
  apiProviderId: string;
  apiProviderName: string;
  apiModelCatalog?: string[];
  apiModelContextWindows?: Record<string, number>;
  apiWireApi: CodexProviderWireApi;
  apiAuthScheme?: "x-api-key" | "bearer";
  apiResponsesTools?: CodexModelProvider["responsesTools"];
  apiSupportsWebsockets: boolean;
  apiSupportsVision: boolean;
  apiModelVisionSupport: Record<string, boolean>;
  apiModelAudioSupport: Record<string, boolean>;
  apiVisionRoutingModel?: string;
  accountName: string;
}

export function resolveCodexModelProviderForAccount(
  provider: CodexModelProvider,
  apiKey: string,
  account?: CodexAccount,
): CodexModelProvider {
  const key = provider.apiKeys.find(item => item.apiKey.trim() === apiKey.trim());
  const providerBaseUrl = normalizeBaseUrl(provider.baseUrl);
  // Rust omits an empty catalog on a generic Responses account. Prefilling
  // another key's provider defaults here would turn a tool edit into a model filter.
  const unrestricted = key && provider.wireApi === "responses"
    && resolveCodexApiProviderPresetId(provider.baseUrl) === CODEX_API_PROVIDER_CUSTOM_ID
    && !isApiKeyFunProviderBaseUrl(provider.baseUrl);
  if (!account?.openai_api_key?.trim() || (!account.api_model_catalog?.length && !unrestricted)
    || account.openai_api_key.trim() !== apiKey.trim()
    || !providerBaseUrl || normalizeBaseUrl(resolveAccountUsageBaseUrl(account)) !== providerBaseUrl
    || key?.modelCatalog !== undefined) {
    return resolveCodexModelProviderForApiKey(provider, apiKey);
  }
  return resolveCodexModelProviderForApiKey({
    ...provider,
    modelCatalog: account.api_model_catalog ?? [],
    responsesTools: account.api_responses_tools ?? provider.responsesTools,
    modelContextWindows: account.api_model_context_windows,
    supportsVision: account.api_supports_vision === true,
    modelCapabilities: modelCapabilitiesFromAccount(account),
    visionRoutingModel: account.api_vision_routing_model ?? undefined,
  }, apiKey);
}

export function mergeCodexModelProviderCredentialInput(
  provider: CodexModelProvider | null,
  fallback: {
    providerId?: string | null;
    previousProviderId?: string | null;
    providerName?: string | null;
    apiBaseUrl: string;
    apiKey: string;
    apiKeyName?: string | null;
    usageApiKey?: string;
    sourceTag?: string | null;
    modelCatalog?: string[];
    modelContextWindows?: Record<string, number>;
    supportsVision?: boolean;
    modelCapabilities?: CodexProviderModelCapabilities;
    visionRoutingModel?: string | null;
    website?: string | null;
    apiKeyUrl?: string | null;
    wireApi?: CodexProviderWireApi | null;
    authScheme?: "x-api-key" | "bearer";
    supportsWebsockets?: boolean;
    integrationType?: "sub2api" | "new_api" | null;
  },
) {
  provider = provider ? resolveCodexModelProviderForApiKey(provider, fallback.apiKey) : null;
  return {
    ...fallback,
    providerId: provider?.id ?? fallback.providerId,
    providerName: provider?.name ?? fallback.providerName,
    apiBaseUrl: provider?.baseUrl ?? fallback.apiBaseUrl,
    apiKeyName: provider?.apiKeys.find(
      (item) => item.apiKey.trim() === fallback.apiKey.trim(),
    )?.name ?? fallback.apiKeyName,
    sourceTag: provider?.sourceTag ?? fallback.sourceTag,
    modelCatalog: fallback.modelCatalog ?? provider?.modelCatalog,
    modelContextWindows:
      fallback.modelContextWindows ?? provider?.modelContextWindows,
    supportsVision: provider?.supportsVision ?? fallback.supportsVision,
    modelCapabilities: provider?.modelCapabilities ?? fallback.modelCapabilities,
    visionRoutingModel:
      provider?.visionRoutingModel ?? fallback.visionRoutingModel,
    website: provider?.website ?? fallback.website,
    apiKeyUrl: provider?.apiKeyUrl ?? fallback.apiKeyUrl,
    wireApi:
      fallback.wireApi ??
      provider?.wireApi ??
      resolveCodexProviderCapabilityProfile({
        baseUrl: provider?.baseUrl ?? fallback.apiBaseUrl,
      }).wireApi,
    authScheme: fallback.authScheme ?? provider?.authScheme,
    supportsWebsockets:
      fallback.supportsWebsockets ?? provider?.supportsWebsockets,
    integrationType: provider?.integrationType ?? fallback.integrationType,
  };
}

function normalizeBaseUrl(value?: string | null): string | null {
  const trimmed = value?.trim();
  if (!trimmed) return null;
  if (isOpenAIOfficialUsageUrl(trimmed)) return OPENAI_OFFICIAL_USAGE_BASE_URL;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    return `${parsed.origin}${parsed.pathname}`.replace(/\/+$/, "").toLowerCase();
  } catch {
    return null;
  }
}

export function buildCodexModelProviderAccountSnapshot(
  provider: CodexModelProvider,
  apiKeyName?: string | null,
  apiKey?: string | null,
): CodexModelProviderAccountSnapshot {
  provider = resolveCodexModelProviderForApiKey(provider, apiKey);
  const presetId = isOpenAIOfficialUsageUrl(provider.baseUrl) ? "openai_official" : resolveCodexApiProviderPresetId(provider.baseUrl);
  const isOpenAI = presetId === "openai_official";
  const wireApi = provider.wireApi ?? "responses";
  const visionStates = modelInputStates(provider.modelCapabilities, "supportsVision");
  const modelVisionSupport = new Map<string, [string, boolean]>();
  for (const [model, capability] of Object.entries(provider.modelCapabilities ?? {})) {
    const key = model.trim().toLowerCase();
    if (key && typeof capability.supportsVision === "boolean") modelVisionSupport.set(key, [model, capability.supportsVision]);
  }
  if (presetId !== DEEPSEEK_API_PROVIDER_ID) {
    for (const model of provider.modelCatalog ?? []) {
      const key = model.trim().toLowerCase();
      if (!key || modelVisionSupport.has(key)) continue;
      modelVisionSupport.set(key, [
        model,
        resolveProviderModelVisionState(
          model,
          visionStates,
          provider.supportsVision === true,
        ),
      ]);
    }
  }

  return {
    apiBaseUrl: provider.baseUrl,
    apiProviderMode: isOpenAI ? "openai_builtin" : "custom",
    apiProviderId: provider.id,
    apiProviderName: provider.name,
    apiModelCatalog: provider.modelCatalog,
    apiModelContextWindows: provider.modelContextWindows,
    apiWireApi: wireApi,
    apiAuthScheme: provider.authScheme,
    apiResponsesTools: !isOpenAI && wireApi === "responses" ? provider.responsesTools ?? "auto" : "auto",
    apiSupportsWebsockets:
      !isOpenAI && wireApi === "responses" && provider.supportsWebsockets === true,
    apiSupportsVision: provider.supportsVision === true,
    apiModelVisionSupport: Object.fromEntries(modelVisionSupport.values()),
    apiModelAudioSupport: !isOpenAI && presetId !== DEEPSEEK_API_PROVIDER_ID && wireApi === "responses"
      ? modelInputStates(provider.modelCapabilities, "supportsAudio") : {},
    apiVisionRoutingModel: provider.visionRoutingModel,
    accountName: resolveCodexModelProviderAccountName(provider.name, apiKeyName),
  };
}

export function buildLinkedCodexAccountSnapshot(
  provider: CodexModelProvider,
  account: CodexAccount,
  modelKeyId: string | null,
): CodexModelProviderAccountSnapshot | null {
  const key = provider.apiKeys.find(item => item.apiKey.trim() === account.openai_api_key?.trim());
  const snapshot = buildCodexModelProviderAccountSnapshot(provider, key?.name, account.openai_api_key);
  if (modelKeyId === null || key?.id === modelKeyId) return snapshot;

  // A sibling key may have an unrestricted catalog even when the provider
  // acquired a default catalog from another key. Only sync shared fields.
  if (account.api_provider_id === snapshot.apiProviderId
    && account.api_provider_name === snapshot.apiProviderName
    && resolveAccountUsageBaseUrl(account) === snapshot.apiBaseUrl
    && (account.api_wire_api ?? "responses") === snapshot.apiWireApi
    && (account.api_auth_scheme ?? "x-api-key") === (snapshot.apiAuthScheme ?? "x-api-key")
    && !!account.api_supports_websockets === snapshot.apiSupportsWebsockets) {
    return null;
  }
  return {
    ...snapshot,
    apiModelCatalog: account.api_model_catalog ?? [],
    apiModelContextWindows: account.api_model_context_windows,
    apiResponsesTools: snapshot.apiProviderMode === "custom" && snapshot.apiWireApi === "responses"
      ? account.api_responses_tools ?? "auto" : "auto",
    apiSupportsVision: account.api_supports_vision === true,
    apiModelVisionSupport: account.api_model_vision_support ?? {},
    apiModelAudioSupport: snapshot.apiProviderMode === "custom" && snapshot.apiWireApi === "responses"
      ? account.api_model_audio_support ?? {} : {},
    apiVisionRoutingModel: account.api_vision_routing_model ?? undefined,
  };
}
