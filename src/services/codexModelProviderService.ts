import { resolveCodexProviderCapabilityProfile } from "../utils/codexProviderGateway";
import { normalizeCustomProviderUsage, type CustomProviderUsage } from '../utils/codexCustomProviderUsage';
import { openAIUsageBinding, isOpenAIOfficialUsageUrl, OPENAI_OFFICIAL_USAGE_BASE_URL, resolveAccountUsageBaseUrl } from '../utils/openaiOfficialUsage';
import { invoke } from '@tauri-apps/api/core';
import type { TFunction } from 'i18next';
import type { CodexAccount } from '../types/codex';
import type {
  CodexProviderEnableModePreference,
  CodexProviderWireApi,
} from '../utils/codexProviderGateway';
import type { CodexLocalAccessTestResult } from '../types/codexLocalAccess';
import {
  DEEPSEEK_API_BASE_URL,
  DEEPSEEK_API_PROVIDER_ID,
  DEEPSEEK_CODEX_MODEL_CATALOG,
  DEEPSEEK_CODEX_VISION_MODEL_CATALOG,
  OPENCODE_GO_API_PROVIDER_ID,
  findCodexApiProviderPresetById,
  opencodeGoCatalog,
  resolveCodexApiProviderPresetId,
} from '../utils/codexProviderPresets';
import {
  APIKEY_FUN_DEFAULT_MODEL_CATALOG,
  isApiKeyFunProviderBaseUrl,
  normalizeApiKeyFunProviderBaseUrl,
} from '../utils/apikeyFunLinks';
import {
  queryModelProviderUsage,
  resolveModelProviderUsageMode,
  type ModelProviderUsageSummary,
} from './modelProviderUsageService';
import { moveCodexProviderApiKey } from '../utils/codexModelProviderApiKeyMove';
import { migrateCodexModelProviderVisionCapabilities } from '../utils/codexModelProviderVisionMigration';
import { cloneCodexProviderModelConfig, modelCapabilitiesFromAccount, type CodexProviderModelCapabilities, type CodexProviderModelConfig } from '../utils/codexModelProviderKeyConfig';

export interface CodexModelProviderApiKey extends CodexProviderModelConfig {
  id: string;
  name: string;
  apiKey: string;
  /** OpenAI organization usage only; excluded from client/account credential snapshots. */
  usageApiKey?: string;
  usageKeyVersion?: number;
  createdAt: number;
  updatedAt: number;
}

export interface CodexModelProvider {
  id: string;
  name: string;
  baseUrl: string;
  sourceTag?: string;
  integrationType?: 'sub2api' | 'new_api';
  customUsage?: CustomProviderUsage;
  modelCatalog?: string[];
  opencodeGoCatalogVersion?: number;
  modelContextWindows?: Record<string, number>;
  responsesTools?: CodexProviderModelConfig['responsesTools'];
  supportsVision?: boolean;
  modelCapabilities?: CodexProviderModelCapabilities;
  visionRoutingModel?: string;
  boundInstanceId?: string;
  website?: string;
  apiKeyUrl?: string;
  authScheme?: 'x-api-key' | 'bearer';
  wireApi?: CodexProviderWireApi | null;
  supportsWebsockets: boolean;
  enableModePreference?: CodexProviderEnableModePreference;
  boundOauthAccountId?: string | null;
  apiKeys: CodexModelProviderApiKey[];
  /** Explicit removals must survive background account-to-provider reconciliation. */
  excludedApiKeyHashes?: string[];
  /** Credential-free tombstone: account scans must respect an explicit provider removal. */
  deletedAt?: number;
  createdAt: number;
  updatedAt: number;
}

export type CodexModelProviderUsageSummary = ModelProviderUsageSummary;

interface UpsertFromCredentialInput {
  providerId?: string | null;
  previousProviderId?: string | null;
  providerName?: string | null;
  apiBaseUrl: string;
  apiKey: string;
  usageApiKey?: string;
  apiKeyName?: string | null;
  sourceTag?: string | null;
  modelCatalog?: string[];
  modelContextWindows?: Record<string, number>;
  responsesTools?: CodexProviderModelConfig['responsesTools'];
  supportsVision?: boolean;
  modelCapabilities?: CodexProviderModelCapabilities;
  visionRoutingModel?: string | null;
  website?: string | null;
  apiKeyUrl?: string | null;
  authScheme?: 'x-api-key' | 'bearer';
  wireApi?: CodexProviderWireApi | null;
  supportsWebsockets?: boolean;
  integrationType?: 'sub2api' | 'new_api' | null;
}

let providerIdCounter = 0;
let keyIdCounter = 0;
let cachedProviders: CodexModelProvider[] | null = null;
let providersCacheRevision = 0;
let providerMutationTail: Promise<unknown> = Promise.resolve();

function serializeProviderMutation<T>(operation: () => Promise<T>): Promise<T> {
  const result = providerMutationTail.then(operation, operation);
  providerMutationTail = result.catch(() => undefined);
  return result;
}

function serializedProviderMutation<Args extends unknown[], Result>(
  operation: (...args: Args) => Promise<Result>,
): (...args: Args) => Promise<Result> {
  return (...args) => serializeProviderMutation(() => operation(...args));
}

async function apiKeyFingerprint(apiKey: string): Promise<string> {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(apiKey.trim()));
  return Array.from(new Uint8Array(digest), (value) => value.toString(16).padStart(2, '0')).join('');
}

async function allowExplicitApiKey(provider: CodexModelProvider, apiKey: string): Promise<void> {
  if (!provider.excludedApiKeyHashes?.length) return;
  const hash = await apiKeyFingerprint(apiKey);
  provider.excludedApiKeyHashes = provider.excludedApiKeyHashes.filter((item) => item !== hash);
}


function createProviderId(): string {
  return `cmp_${Date.now()}_${++providerIdCounter}`;
}

function createApiKeyId(): string {
  return `cmk_${Date.now()}_${++keyIdCounter}`;
}

function sanitizeName(value: string): string {
  return value.trim();
}

function sanitizeApiKey(value: string): string {
  return value.trim();
}

function normalizeWireApi(value: unknown): CodexProviderWireApi | undefined {
  return value === 'responses' || value === 'chat_completions' || value === 'anthropic' ? value : undefined;
}

function normalizeSupportsWebsockets(
  value: unknown,
  wireApi?: CodexProviderWireApi,
  baseUrl?: string,
): boolean {
  return (
    wireApi === 'responses' &&
    value === true &&
    resolveCodexApiProviderPresetId(baseUrl ?? '') !== 'openai_official'
  );
}

function normalizeEnableModePreference(
  value: unknown,
): CodexProviderEnableModePreference | undefined {
  return value === 'auto' || value === 'direct' || value === 'gateway' ? value : undefined;
}

function normalizeModelCatalog(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const seen = new Set<string>();
  const models: string[] = [];
  for (const item of value) {
    const model = String(item ?? '').trim();
    const key = model.toLowerCase();
    if (!model || seen.has(key)) continue;
    seen.add(key);
    models.push(model);
  }
  return models.length > 0 ? models : undefined;
}

export function normalizeModelContextWindows(
  value: unknown,
  catalog: string[] = [],
): Record<string, number> | undefined {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return undefined;
  const source = value as Record<string, unknown>;
  const next: Record<string, number> = {};
  const keys = catalog.length > 0 ? catalog : Object.keys(source);
  for (const model of keys) {
    const trimmed = model.trim();
    if (!trimmed) continue;
    const raw =
      source[trimmed] ??
      Object.entries(source).find(([name]) => name.trim().toLowerCase() === trimmed.toLowerCase())?.[1];
    const parsed = typeof raw === 'number' ? raw : Number(String(raw ?? '').trim());
    if (Number.isInteger(parsed) && parsed > 0) {
      next[trimmed] = parsed;
    }
  }
  return Object.keys(next).length > 0 ? next : undefined;
}

function normalizeModelCapabilities(
  value: unknown,
): CodexProviderModelCapabilities | undefined {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return undefined;
  const result: CodexProviderModelCapabilities = {};
  for (const [rawModel, rawCapability] of Object.entries(value as Record<string, unknown>)) {
    const model = rawModel.trim().toLowerCase();
    if (!model || !rawCapability || typeof rawCapability !== 'object') continue;
    const { supportsVision, supportsAudio } = rawCapability as Record<string, unknown>;
    if (typeof supportsVision === 'boolean' || typeof supportsAudio === 'boolean') {
      result[model] = {
        ...(typeof supportsVision === 'boolean' ? { supportsVision } : {}),
        ...(typeof supportsAudio === 'boolean' ? { supportsAudio } : {}),
      };
    }
  }
  return Object.keys(result).length > 0 ? result : undefined;
}

function normalizeBoundInstanceId(value: unknown): string | undefined {
  const id = String(value ?? '').trim();
  return id || undefined;
}

function normalizeBoundOauthAccountId(value: unknown): string | undefined {
  const id = String(value ?? '').trim();
  return id || undefined;
}

function hasOwnProperty(value: object, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(value, key);
}

function normalizeIntegrationType(value: unknown): 'sub2api' | 'new_api' | undefined {
  return value === 'sub2api' || value === 'new_api' ? value : undefined;
}

function migrateApiKeyFunProvider(
  providers: CodexModelProvider[],
): { providers: CodexModelProvider[]; changed: boolean } {
  let changed = false;
  const next = providers.map((provider) => {
    const baseUrl = normalizeApiKeyFunProviderBaseUrl(provider.baseUrl);
    if (baseUrl !== provider.baseUrl) {
      changed = true;
      provider = {
        ...provider,
        baseUrl,
        updatedAt: Date.now(),
      };
    }
    return provider;
  });
  return { providers: next, changed };
}

/**
 * Normalize official DeepSeek providers without locking Chat Completions out.
 * - Missing wireApi defaults to Responses.
 * - Explicit chat_completions is preserved.
 * - Responses mode writes official catalog slugs and talks to the official API directly.
 */
function enforceDeepSeekProvider(provider: CodexModelProvider): boolean {
  if (resolveCodexApiProviderPresetId(provider.baseUrl) !== DEEPSEEK_API_PROVIDER_ID) {
    return false;
  }
  const modelCatalog = [...DEEPSEEK_CODEX_MODEL_CATALOG];
  let changed = false;

  if (provider.baseUrl !== DEEPSEEK_API_BASE_URL) {
    provider.baseUrl = DEEPSEEK_API_BASE_URL;
    changed = true;
  }

  const wireApi = provider.wireApi;
  if (wireApi !== 'responses' && wireApi !== 'chat_completions' && wireApi !== 'anthropic') {
    provider.wireApi = 'responses';
    changed = true;
  }

  if (provider.wireApi === 'responses') {
    if (provider.supportsWebsockets) {
      provider.supportsWebsockets = false;
      changed = true;
    }
    // DeepSeek Responses 的识图按模型声明，走 per-model 能力位。供应商级默认保持关闭，
    // 官方模型只补默认值，用户在模型列表里的开关（含手动关闭）原样保留。
    if (provider.supportsVision === true) {
      provider.supportsVision = false;
      changed = true;
    }
    const capabilities = provider.modelCapabilities ?? {};
    const nextCapabilities = { ...capabilities };
    for (const visionModel of DEEPSEEK_CODEX_VISION_MODEL_CATALOG) {
      if (!Object.keys(nextCapabilities).some(
        (model) => model.trim().toLowerCase() === visionModel.toLowerCase(),
      )) {
        nextCapabilities[visionModel] = { supportsVision: true };
      }
    }
    if (JSON.stringify(provider.modelCapabilities ?? {}) !== JSON.stringify(nextCapabilities)) {
      provider.modelCapabilities = nextCapabilities;
      changed = true;
    }
    if (provider.visionRoutingModel !== undefined) {
      provider.visionRoutingModel = undefined;
      changed = true;
    }
    // 模型列表以用户维护的为准，仅在为空时补官方默认。
    if (!provider.modelCatalog?.length) {
      provider.modelCatalog = modelCatalog;
      changed = true;
    }
  } else if (provider.wireApi === 'chat_completions' || provider.wireApi === 'anthropic') {
    // Chat Completions stays on gateway path.
    if (provider.enableModePreference === 'direct') {
      provider.enableModePreference = 'gateway';
      changed = true;
    }
    if (provider.supportsWebsockets) {
      provider.supportsWebsockets = false;
      changed = true;
    }
  }

  if (changed) {
    provider.updatedAt = Date.now();
  }
  return changed;
}

function presetModelCatalogForBaseUrl(baseUrl: string): string[] | undefined {
  if (isApiKeyFunProviderBaseUrl(baseUrl)) {
    return normalizeModelCatalog(APIKEY_FUN_DEFAULT_MODEL_CATALOG);
  }
  return normalizeModelCatalog(
    findCodexApiProviderPresetById(isOpenAIOfficialUsageUrl(baseUrl) ? "openai_official" : resolveCodexApiProviderPresetId(baseUrl))
      ?.modelCatalog,
  );
}

function upgradeOpenCodeGoCatalog(provider: CodexModelProvider): boolean {
  if (resolveCodexApiProviderPresetId(provider.baseUrl) !== OPENCODE_GO_API_PROVIDER_ID
    || (provider.opencodeGoCatalogVersion ?? 0) >= opencodeGoCatalog.version) return false;

  const { legacyModels, imageModel, version } = opencodeGoCatalog;
  const upgrade = (config: CodexProviderModelConfig, inheritedCatalog?: string[]) => {
    if (config.modelCatalog?.length === legacyModels.length
      && config.modelCatalog.every((model, index) => model === legacyModels[index])) {
      config.modelCatalog = [...config.modelCatalog, imageModel];
    }
    const catalog = config.modelCatalog ?? inheritedCatalog;
    if (catalog?.some((model) => model.toLowerCase() === imageModel)
      && !Object.keys(config.modelCapabilities ?? {}).some((model) => model.toLowerCase() === imageModel)) {
      config.modelCapabilities = { ...config.modelCapabilities, [imageModel]: { ...config.modelCapabilities?.[imageModel], supportsVision: true } };
    }
  };
  upgrade(provider);
  for (const key of provider.apiKeys) {
    if (key.modelCatalog !== undefined || key.modelCapabilities !== undefined) {
      upgrade(key, provider.modelCatalog);
    }
  }
  provider.wireApi ??= 'chat_completions';
  provider.opencodeGoCatalogVersion = version;
  return true;
}

export function normalizeCodexModelProviderBaseUrl(value: string): string | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  if (isOpenAIOfficialUsageUrl(trimmed)) return OPENAI_OFFICIAL_USAGE_BASE_URL;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null;
    return `${parsed.origin.toLowerCase()}${parsed.pathname.replace(/\/+$/, '')}`;
  } catch {
    return null;
  }
}

function normalizeBaseUrlForStore(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return '';
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return trimmed;
    return `${parsed.origin}${parsed.pathname}`.replace(/\/+$/, '');
  } catch {
    return trimmed;
  }
}

function deriveProviderNameFromBaseUrl(baseUrl: string): string {
  try {
    const host = new URL(baseUrl).hostname.toLowerCase();
    return host.replace(/^www\./, '') || 'Custom Provider';
  } catch {
    return 'Custom Provider';
  }
}

function cloneProviders(providers: CodexModelProvider[]): CodexModelProvider[] {
  return providers.map((provider) => ({
    ...provider,
    customUsage: normalizeCustomProviderUsage(provider.customUsage),
    modelCapabilities: provider.modelCapabilities
      ? Object.fromEntries(
          Object.entries(provider.modelCapabilities).map(([model, capability]) => [
            model,
            { ...capability },
          ]),
        )
      : undefined,
    visionRoutingModel: sanitizeName(provider.visionRoutingModel ?? '') || undefined,
    apiKeys: provider.apiKeys.map((apiKey) => ({ ...apiKey, ...cloneCodexProviderModelConfig(apiKey) })),
    excludedApiKeyHashes: provider.excludedApiKeyHashes ? [...provider.excludedApiKeyHashes] : undefined,
  }));
}

function normalizeApiKeyModelConfig(value: CodexProviderModelConfig): CodexProviderModelConfig {
  const config: CodexProviderModelConfig = {};
  if (Array.isArray(value.modelCatalog)) config.modelCatalog = normalizeModelCatalog(value.modelCatalog) ?? [];
  if (value.modelContextWindows !== undefined) {
    config.modelContextWindows = normalizeModelContextWindows(value.modelContextWindows, config.modelCatalog ?? []) ?? {};
  }
  if (value.responsesTools === 'auto' || value.responsesTools === 'search' || value.responsesTools === 'code_mode_only') {
    config.responsesTools = value.responsesTools;
  }
  if (typeof value.supportsVision === 'boolean') config.supportsVision = value.supportsVision;
  if (value.modelCapabilities !== undefined) config.modelCapabilities = normalizeModelCapabilities(value.modelCapabilities) ?? {};
  if (value.visionRoutingModel !== undefined) config.visionRoutingModel = sanitizeName(value.visionRoutingModel ?? '') || null;
  return config;
}

function toValidApiKeys(value: unknown, now: number): CodexModelProviderApiKey[] {
  if (!Array.isArray(value)) return [];
  const result: CodexModelProviderApiKey[] = [];
  for (const item of value) {
    if (!item || typeof item !== 'object') continue;
    const rawKey = sanitizeApiKey(String((item as { apiKey?: unknown }).apiKey ?? ''));
    if (!rawKey) continue;
    result.push({
      id: String((item as { id?: unknown }).id ?? createApiKeyId()),
      name: sanitizeName(String((item as { name?: unknown }).name ?? '')),
      apiKey: rawKey,
      usageApiKey: typeof (item as CodexModelProviderApiKey).usageApiKey === 'string' ? sanitizeApiKey((item as CodexModelProviderApiKey).usageApiKey!) || undefined : undefined,
      usageKeyVersion: typeof (item as CodexModelProviderApiKey).usageKeyVersion === 'number' ? (item as CodexModelProviderApiKey).usageKeyVersion : undefined,
      ...normalizeApiKeyModelConfig(item as CodexProviderModelConfig),
      createdAt: Number((item as { createdAt?: unknown }).createdAt ?? now),
      updatedAt: Number((item as { updatedAt?: unknown }).updatedAt ?? now),
    });
  }
  return result;
}

function toValidProviderList(raw: unknown): CodexModelProvider[] {
  if (!Array.isArray(raw)) return [];
  const now = Date.now();
  const providers: CodexModelProvider[] = [];
  const seenProviderIds = new Set<string>();
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue;
    const name = sanitizeName(String((item as { name?: unknown }).name ?? ''));
    const baseUrl = normalizeBaseUrlForStore(String((item as { baseUrl?: unknown }).baseUrl ?? ''));
    const normalizedBaseUrl = normalizeCodexModelProviderBaseUrl(baseUrl);
    if (!name || !baseUrl || !normalizedBaseUrl) continue;
    const id = String((item as { id?: unknown }).id ?? createProviderId());
    if (seenProviderIds.has(id)) continue;
    seenProviderIds.add(id);
    const boundOauthAccountId = normalizeBoundOauthAccountId(
      (item as { boundOauthAccountId?: unknown }).boundOauthAccountId,
    );
    const wireApi = normalizeWireApi((item as { wireApi?: unknown }).wireApi);
    providers.push({
      id,
      name,
      baseUrl,
      sourceTag: sanitizeName(String((item as { sourceTag?: unknown }).sourceTag ?? '')) || undefined,
      integrationType: normalizeIntegrationType(
        (item as { integrationType?: unknown }).integrationType,
      ),
      customUsage: normalizeCustomProviderUsage(item.customUsage),
      modelCatalog:
        normalizeModelCatalog((item as { modelCatalog?: unknown }).modelCatalog) ??
        presetModelCatalogForBaseUrl(baseUrl),
      opencodeGoCatalogVersion: typeof item.opencodeGoCatalogVersion === 'number'
        ? item.opencodeGoCatalogVersion : undefined,
      modelContextWindows: normalizeModelContextWindows(
        (item as { modelContextWindows?: unknown }).modelContextWindows,
        normalizeModelCatalog((item as { modelCatalog?: unknown }).modelCatalog) ??
          presetModelCatalogForBaseUrl(baseUrl) ??
          [],
      ),
      responsesTools: normalizeApiKeyModelConfig({ responsesTools: (item as CodexProviderModelConfig).responsesTools }).responsesTools,
      supportsVision: (item as { supportsVision?: unknown }).supportsVision === true,
      modelCapabilities: normalizeModelCapabilities(
        (item as { modelCapabilities?: unknown }).modelCapabilities,
      ),
      visionRoutingModel:
        sanitizeName(String((item as { visionRoutingModel?: unknown }).visionRoutingModel ?? '')) ||
        undefined,
      boundInstanceId: normalizeBoundInstanceId(
        (item as { boundInstanceId?: unknown }).boundInstanceId,
      ),
      website: sanitizeName(String((item as { website?: unknown }).website ?? '')) || undefined,
      apiKeyUrl: sanitizeName(String((item as { apiKeyUrl?: unknown }).apiKeyUrl ?? '')) || undefined,
      authScheme: (item as { authScheme?: unknown }).authScheme === 'bearer' ? 'bearer' : 'x-api-key',
      wireApi,
      supportsWebsockets: normalizeSupportsWebsockets(
        (item as { supportsWebsockets?: unknown }).supportsWebsockets,
        wireApi,
        baseUrl,
      ),
      enableModePreference: normalizeEnableModePreference(
        (item as { enableModePreference?: unknown }).enableModePreference,
      ),
      boundOauthAccountId,
      apiKeys: toValidApiKeys((item as { apiKeys?: unknown }).apiKeys, now),
      excludedApiKeyHashes: Array.isArray((item as { excludedApiKeyHashes?: unknown }).excludedApiKeyHashes)
        ? [...new Set(((item as { excludedApiKeyHashes: unknown[] }).excludedApiKeyHashes)
            .filter((value): value is string => typeof value === 'string' && /^[a-f0-9]{64}$/.test(value)))]
        : undefined,
      deletedAt: Number((item as CodexModelProvider).deletedAt) > 0 ? Number((item as CodexModelProvider).deletedAt) : undefined,
      createdAt: Number((item as { createdAt?: unknown }).createdAt ?? now),
      updatedAt: Number((item as { updatedAt?: unknown }).updatedAt ?? now),
    });
  }
  return providers.sort((a, b) => a.createdAt - b.createdAt);
}

function hasRemovedImageGenerationSetting(raw: unknown): boolean {
  if (!Array.isArray(raw)) return false;
  return raw.some(
    (item) =>
      Boolean(item) &&
      typeof item === 'object' &&
      hasOwnProperty(item, 'boundOauthUseLocalGateway'),
  );
}

function hasLegacySupportsWebsocketsProvider(raw: unknown): boolean {
  if (!Array.isArray(raw)) return false;
  return raw.some((item) => {
    if (!item || typeof item !== 'object') return false;
    return !hasOwnProperty(item, 'supportsWebsockets');
  });
}

async function loadProvidersFromDisk(): Promise<{
  providers: CodexModelProvider[];
  removedImageGenerationSetting: boolean;
  migratedSupportsWebsockets: boolean;
}> {
  const raw = await invoke<string>('load_codex_model_providers');
  const parsed = JSON.parse(raw);
  return {
    providers: toValidProviderList(parsed),
    removedImageGenerationSetting: hasRemovedImageGenerationSetting(parsed),
    migratedSupportsWebsockets: hasLegacySupportsWebsocketsProvider(parsed),
  };
}

async function saveProvidersToDisk(providers: CodexModelProvider[]): Promise<void> {
  await invoke('save_codex_model_providers', {
    data: JSON.stringify(providers, null, 2),
  });
}

async function ensureProvidersLoaded(): Promise<CodexModelProvider[]> {
  if (cachedProviders !== null) return cloneProviders(cachedProviders);
  const loadRevision = providersCacheRevision;
  const loadResult = await loadProvidersFromDisk();
  if (loadRevision !== providersCacheRevision) {
    return ensureProvidersLoaded();
  }
  const loadedProviders = loadResult.providers;
  let loaded = loadedProviders.filter((provider) => {
    // 兼容清理：移除旧版本自动注入但未配置 API Key 的默认预设项
    if (!provider.deletedAt && provider.id.startsWith('preset_') && provider.apiKeys.length === 0) {
      return false;
    }
    return true;
  });
  const migration = migrateApiKeyFunProvider(loaded);
  loaded = migration.providers;
  let migratedDeepSeek = false;
  let migratedOpenCodeGo = false;
  let migratedVisionCapabilities = false;
  for (const provider of loaded) {
    if (provider.deletedAt) continue;
    migratedDeepSeek = enforceDeepSeekProvider(provider) || migratedDeepSeek;
    migratedOpenCodeGo = upgradeOpenCodeGoCatalog(provider) || migratedOpenCodeGo;
    if (migrateCodexModelProviderVisionCapabilities(provider)) {
      provider.updatedAt = Date.now();
      migratedVisionCapabilities = true;
    }
  }
  if (
    loaded.length !== loadedProviders.length ||
    migration.changed ||
    migratedDeepSeek ||
    migratedOpenCodeGo ||
    migratedVisionCapabilities ||
    loadResult.removedImageGenerationSetting ||
    loadResult.migratedSupportsWebsockets
  ) {
    if (loadRevision !== providersCacheRevision) {
      return ensureProvidersLoaded();
    }
    await saveProvidersToDisk(loaded).catch(() => { });
    if (loadRevision !== providersCacheRevision) {
      return ensureProvidersLoaded();
    }
  }
  if (loadRevision !== providersCacheRevision) {
    return ensureProvidersLoaded();
  }
  cachedProviders = loaded;
  return cloneProviders(cachedProviders);
}

async function writeProviders(providers: CodexModelProvider[]): Promise<void> {
  const next = cloneProviders(providers);
  const writeRevision = ++providersCacheRevision;
  await saveProvidersToDisk(next);
  if (writeRevision === providersCacheRevision) {
    cachedProviders = next;
  }
}

export async function listCodexModelProviders(): Promise<CodexModelProvider[]> {
  return serializeProviderMutation(async () => (await ensureProvidersLoaded()).filter(provider => !provider.deletedAt));
}

function providerCredentialForMerge(account: CodexAccount) {
  if ((account.auth_mode ?? '').trim().toLowerCase() !== 'apikey'
    || account.api_provider_id === 'cockpit_chatgpt_plan' || account.upstream_grok_account_id?.trim()) return null;
  const apiKey = sanitizeApiKey(account.openai_api_key ?? '');
  const baseUrl = normalizeBaseUrlForStore(resolveAccountUsageBaseUrl(account));
  const endpoint = normalizeCodexModelProviderBaseUrl(baseUrl);
  return apiKey && endpoint ? { apiKey, baseUrl, endpoint } : null;
}

/** Imports without provider credentials need neither the provider file nor its write queue. */
export async function syncImportedCodexModelProviders(accounts: CodexAccount[]): Promise<CodexAccount[]> {
  const imported = new Map<string, CodexAccount>();
  for (const account of accounts) {
    if (providerCredentialForMerge(account)) imported.set(account.id, account);
  }
  const keys = [...imported.values()];
  if (keys.length) await mergeCodexModelProviderApiKeysFromAccounts(keys, { explicitImport: true });
  return keys;
}

export function formatCodexProviderImportError(error: unknown, t: TFunction): string {
  // JSON.parse can include part of the file containing the keys.
  return t('codex.import.providerSyncFailed', {
    error: error instanceof SyntaxError
      ? 'codex_model_providers.json · ' + t('common.shared.import.invalidJson')
      : String(error).replace(/^Error:\s*/, '').trim() || t('common.failed'),
  });
}

/** Every account entry path converges here; existing provider settings remain authoritative. */
export const mergeCodexModelProviderApiKeysFromAccounts = serializedProviderMutation(async function (
  accounts: CodexAccount[],
  options?: { explicitImport?: boolean },
): Promise<CodexModelProvider[]> {
  const providers = await ensureProvidersLoaded();
  const byId = new Map(providers.map(provider => [provider.id, provider]));
  const byEndpoint = new Map<string | null, CodexModelProvider[]>();
  for (const provider of providers) {
    const endpoint = normalizeCodexModelProviderBaseUrl(provider.baseUrl);
    const matches = byEndpoint.get(endpoint) ?? [];
    matches.push(provider);
    byEndpoint.set(endpoint, matches);
  }
  let changed = false;
  const now = Date.now();
  for (const [index, account] of accounts.entries()) {
    if (index > 0 && index % 100 === 0) await new Promise<void>(resolve => setTimeout(resolve, 0));
    const credential = providerCredentialForMerge(account);
    if (!credential) continue;
    const { apiKey, baseUrl, endpoint } = credential;
    const candidates = byEndpoint.get(endpoint) ?? [];
    let recordedId = account.api_provider_id?.trim() ?? '';
    const recorded = byId.get(recordedId);
    // An ID from an imported file can already point at another endpoint here.
    // Never add this credential to that endpoint or change its saved settings.
    if (recorded && !candidates.includes(recorded)) {
      if (!options?.explicitImport) continue;
      recordedId = '';
    }
    let provider = byId.get(recordedId) ?? (isManagedProviderId(recordedId)
      ? undefined : findProviderInEndpoint(candidates, apiKey) ?? undefined);
    // Multiple owners are intentionally ambiguous. The key is already saved,
    // so another import or background reconciliation must not create a third.
    if (!provider && !isManagedProviderId(recordedId) &&
        candidates.some(item => item.apiKeys.some(key => key.apiKey.trim() === apiKey))) continue;
    if (!provider && !options?.explicitImport && (isManagedProviderId(recordedId) || candidates.some(item => item.deletedAt))) continue;
    if (provider?.deletedAt && !options?.explicitImport) continue;
    if (!provider || provider.deletedAt) {
      const removed = provider;
      const preset = findCodexApiProviderPresetById(isOpenAIOfficialUsageUrl(baseUrl) ? "openai_official" : resolveCodexApiProviderPresetId(baseUrl));
      const wireApi = normalizeWireApi(account.api_wire_api) ?? resolveCodexProviderCapabilityProfile({ baseUrl }).wireApi;
      provider = {
        id: removed?.id ?? (isManagedProviderId(recordedId) ? recordedId : createProviderId()),
        name: sanitizeName(account.api_provider_name ?? '') || preset?.name || deriveProviderNameFromBaseUrl(baseUrl),
        baseUrl, wireApi,
        authScheme: account.api_auth_scheme ?? 'x-api-key',
        supportsWebsockets: normalizeSupportsWebsockets(account.api_supports_websockets, wireApi, baseUrl),
        supportsVision: account.api_supports_vision === true,
        modelCatalog: normalizeModelCatalog(account.api_model_catalog) ?? presetModelCatalogForBaseUrl(baseUrl),
        modelContextWindows: normalizeModelContextWindows(account.api_model_context_windows, account.api_model_catalog ?? []),
        responsesTools: account.api_responses_tools ?? 'auto',
        modelCapabilities: account.api_model_vision_support || account.api_model_audio_support
          ? modelCapabilitiesFromAccount(account) : undefined,
        visionRoutingModel: account.api_vision_routing_model?.trim() || undefined,
        boundOauthAccountId: account.bound_oauth_account_id?.trim() || undefined,
        enableModePreference: 'auto', apiKeys: [], createdAt: now, updatedAt: now,
      };
      enforceDeepSeekProvider(provider);
      if (removed) {
        providers.splice(providers.indexOf(removed), 1, provider);
        const previousMatches = byEndpoint.get(normalizeCodexModelProviderBaseUrl(removed.baseUrl));
        if (previousMatches) previousMatches.splice(previousMatches.indexOf(removed), 1);
      } else {
        providers.push(provider);
      }
      byId.set(provider.id, provider);
      candidates.push(provider);
      byEndpoint.set(endpoint, candidates);
      changed = true;
    }
    if (provider.apiKeys.some(item => sanitizeApiKey(item.apiKey) === apiKey)) continue;
    if (provider.excludedApiKeyHashes?.length) {
      if (options?.explicitImport) await allowExplicitApiKey(provider, apiKey);
      else if (provider.excludedApiKeyHashes.includes(await apiKeyFingerprint(apiKey))) continue;
    }
    provider.apiKeys.push({
      id: createApiKeyId(), name: sanitizeName(account.account_name ?? ''), apiKey,
      ...normalizeApiKeyModelConfig({
        modelCatalog: account.api_model_catalog, modelContextWindows: account.api_model_context_windows,
        supportsVision: account.api_supports_vision,
        responsesTools: account.api_responses_tools ?? 'auto',
        modelCapabilities: account.api_model_vision_support || account.api_model_audio_support
          ? modelCapabilitiesFromAccount(account) : undefined,
        visionRoutingModel: account.api_vision_routing_model,
      }),
      createdAt: now, updatedAt: now,
    });
    provider.updatedAt = now;
    changed = true;
  }
  if (changed) await writeProviders(providers);
  return cloneProviders(providers.filter(provider => !provider.deletedAt));
});

export function invalidateCodexModelProviderCache(): void {
  providersCacheRevision += 1;
  cachedProviders = null;
}

export function findCodexModelProviderById(
  providers: CodexModelProvider[],
  providerId?: string | null,
): CodexModelProvider | null {
  if (!providerId) return null;
  return providers.find((provider) => provider.id === providerId) ?? null;
}

export function findCodexModelProviderByBaseUrl(
  providers: CodexModelProvider[],
  baseUrl: string,
  apiKey?: string | null,
): CodexModelProvider | null {
  const normalized = normalizeCodexModelProviderBaseUrl(baseUrl);
  if (!normalized) return null;
  return findProviderInEndpoint(providers.filter(provider => normalizeCodexModelProviderBaseUrl(provider.baseUrl) === normalized), apiKey);
}

function isManagedProviderId(id: string): boolean {
  return id.startsWith('cmp_') || id.startsWith('preset_');
}

function findProviderInEndpoint(providers: CodexModelProvider[], apiKey?: string | null): CodexModelProvider | null {
  const key = apiKey?.trim();
  const owners = key ? providers.filter(provider => provider.apiKeys.some(item => item.apiKey.trim() === key)) : [];
  if (owners.length > 0) return owners.length === 1 ? owners[0] : null;
  return providers.length === 1 ? providers[0] : null;
}

export function findCodexModelProviderForAccount(
  providers: CodexModelProvider[], account: CodexAccount,
): CodexModelProvider | null {
  const id = account.api_provider_id?.trim() ?? '';
  const direct = findCodexModelProviderById(providers, id);
  if (direct && account.openai_api_key) {
    const baseUrl = resolveAccountUsageBaseUrl(account);
    if (baseUrl && baseUrl !== direct.baseUrl &&
        normalizeCodexModelProviderBaseUrl(baseUrl) !== normalizeCodexModelProviderBaseUrl(direct.baseUrl)) {
      const key = account.openai_api_key.trim();
      const imported = findCodexModelProviderByBaseUrl(providers, baseUrl, key);
      if (imported?.apiKeys.some(item => item.apiKey.trim() === key)) return imported;
      // A saved provider may be in the middle of propagating its own URL edit.
      return direct.apiKeys.some(item => item.apiKey.trim() === key) ? direct : null;
    }
  }
  if (direct || isManagedProviderId(id)) return direct;
  return findCodexModelProviderByBaseUrl(providers, resolveAccountUsageBaseUrl(account), account.openai_api_key);
}

function ensureApiKeyOnProvider(
  provider: CodexModelProvider,
  apiKey: string,
  apiKeyName?: string | null,
): void {
  const normalized = sanitizeApiKey(apiKey);
  if (!normalized) return;
  const now = Date.now();
  const existing = provider.apiKeys.find((item) => sanitizeApiKey(item.apiKey) === normalized);
  if (existing) {
    // #1510: reusing the same key must not clobber a saved display name.
    existing.updatedAt = now;
    return;
  }
  provider.apiKeys.push({
    id: createApiKeyId(),
    name: sanitizeName(apiKeyName ?? ''),
    apiKey: normalized,
    createdAt: now,
    updatedAt: now,
  });
}

export const createCodexModelProvider = serializedProviderMutation(async function (input: {
  name: string;
  baseUrl: string;
  sourceTag?: string;
  modelCatalog?: string[];
  modelContextWindows?: Record<string, number>;
  responsesTools?: CodexProviderModelConfig['responsesTools'];
  supportsVision?: boolean;
  modelCapabilities?: CodexProviderModelCapabilities;
  visionRoutingModel?: string;
  boundInstanceId?: string;
  website?: string;
  apiKeyUrl?: string;
  authScheme?: 'x-api-key' | 'bearer';
  wireApi?: CodexProviderWireApi;
  supportsWebsockets?: boolean;
  enableModePreference?: CodexProviderEnableModePreference;
  integrationType?: 'sub2api' | 'new_api';
  customUsage?: CustomProviderUsage;
  boundOauthAccountId?: string | null;
  initialApiKey?: string;
  initialApiKeyName?: string;
  initialUsageApiKey?: string;
}): Promise<CodexModelProvider> {
  const name = sanitizeName(input.name);
  const baseUrl = normalizeBaseUrlForStore(input.baseUrl);
  const normalizedBaseUrl = normalizeCodexModelProviderBaseUrl(baseUrl);
  if (!name) throw new Error('PROVIDER_NAME_REQUIRED');
  if (!normalizedBaseUrl) throw new Error('PROVIDER_BASE_URL_INVALID');
  const providers = await ensureProvidersLoaded();
  const now = Date.now();
  const wireApi = normalizeWireApi(input.wireApi);
  const provider: CodexModelProvider = {
    id: createProviderId(),
    name,
    baseUrl,
    sourceTag: sanitizeName(input.sourceTag ?? '') || undefined,
    integrationType: normalizeIntegrationType(input.integrationType),
    customUsage: normalizeCustomProviderUsage(input.customUsage),
    modelCatalog:
      normalizeModelCatalog(input.modelCatalog) ??
      presetModelCatalogForBaseUrl(baseUrl),
    modelContextWindows: normalizeModelContextWindows(
      input.modelContextWindows,
      normalizeModelCatalog(input.modelCatalog) ??
        presetModelCatalogForBaseUrl(baseUrl) ??
        [],
    ),
    supportsVision: input.supportsVision === true,
    responsesTools: input.responsesTools,
    modelCapabilities: normalizeModelCapabilities(input.modelCapabilities),
    visionRoutingModel: sanitizeName(input.visionRoutingModel ?? '') || undefined,
    boundInstanceId: normalizeBoundInstanceId(input.boundInstanceId),
    website: sanitizeName(input.website ?? '') || undefined,
    apiKeyUrl: sanitizeName(input.apiKeyUrl ?? '') || undefined,
    authScheme: input.authScheme === 'bearer' ? 'bearer' : 'x-api-key',
    wireApi,
    supportsWebsockets: normalizeSupportsWebsockets(input.supportsWebsockets, wireApi, baseUrl),
    enableModePreference: normalizeEnableModePreference(input.enableModePreference),
    boundOauthAccountId: normalizeBoundOauthAccountId(input.boundOauthAccountId),
    apiKeys: [],
    createdAt: now,
    updatedAt: now,
  };
  enforceDeepSeekProvider(provider);
  if (input.initialApiKey) {
    ensureApiKeyOnProvider(provider, input.initialApiKey, input.initialApiKeyName);
    if (input.initialUsageApiKey?.trim() && isOpenAIOfficialUsageUrl(baseUrl)) {
      provider.apiKeys[0].usageApiKey = input.initialUsageApiKey.trim();
      provider.apiKeys[0].usageKeyVersion = 1;
    }
  }
  providers.push(provider);
  await writeProviders(providers);
  return { ...provider, apiKeys: provider.apiKeys.map((apiKey) => ({ ...apiKey })) };
});

export const updateCodexModelProvider = serializedProviderMutation(async function (
  providerId: string,
  patch: {
    name?: string;
    baseUrl?: string;
    sourceTag?: string | null;
    modelCatalog?: string[] | null;
    modelContextWindows?: Record<string, number> | null;
    responsesTools?: CodexProviderModelConfig['responsesTools'];
    supportsVision?: boolean;
    modelCapabilities?: CodexProviderModelCapabilities | null;
    visionRoutingModel?: string | null;
    boundInstanceId?: string | null;
    website?: string;
    apiKeyUrl?: string;
    authScheme?: 'x-api-key' | 'bearer';
  wireApi?: CodexProviderWireApi | null;
    supportsWebsockets?: boolean;
    enableModePreference?: CodexProviderEnableModePreference | null;
    integrationType?: 'sub2api' | 'new_api' | null;
    customUsage?: CustomProviderUsage | null;
    boundOauthAccountId?: string | null;
    keyModelConfig?: { apiKeyId: string; config: CodexProviderModelConfig };
  },
): Promise<CodexModelProvider> {
  const providers = await ensureProvidersLoaded();
  const provider = providers.find((item) => item.id === providerId);
  if (!provider || provider.deletedAt) throw new Error('PROVIDER_NOT_FOUND');
  const modelKey = patch.keyModelConfig
    ? provider.apiKeys.find(key => key.id === patch.keyModelConfig!.apiKeyId) : undefined;
  if (patch.keyModelConfig && !modelKey) throw new Error('API_KEY_NOT_FOUND');

  const nextName = patch.name === undefined ? provider.name : sanitizeName(patch.name);
  const nextBaseUrl =
    patch.baseUrl === undefined
      ? provider.baseUrl
      : normalizeBaseUrlForStore(patch.baseUrl);
  const normalizedBaseUrl = normalizeCodexModelProviderBaseUrl(nextBaseUrl);
  if (!nextName) throw new Error('PROVIDER_NAME_REQUIRED');
  if (!normalizedBaseUrl) throw new Error('PROVIDER_BASE_URL_INVALID');

  provider.name = nextName;
  if (normalizeCodexModelProviderBaseUrl(provider.baseUrl) !== normalizeCodexModelProviderBaseUrl(nextBaseUrl)) {
    // Declarations belong to the previous upstream, including per-key choices.
    delete provider.responsesTools;
    for (const key of provider.apiKeys) delete key.responsesTools;
  }
  provider.baseUrl = nextBaseUrl;
  if (patch.sourceTag !== undefined) {
    provider.sourceTag =
      patch.sourceTag === null ? undefined : sanitizeName(patch.sourceTag) || undefined;
  }
  if (patch.modelCatalog !== undefined) {
    provider.modelCatalog =
      patch.modelCatalog === null
        ? presetModelCatalogForBaseUrl(nextBaseUrl)
        : normalizeModelCatalog(patch.modelCatalog);
  } else if (!provider.modelCatalog || provider.modelCatalog.length === 0) {
    provider.modelCatalog = presetModelCatalogForBaseUrl(nextBaseUrl);
  }
  if (patch.modelContextWindows !== undefined) {
    provider.modelContextWindows = normalizeModelContextWindows(
      patch.modelContextWindows,
      provider.modelCatalog ?? [],
    );
  } else {
    provider.modelContextWindows = normalizeModelContextWindows(
      provider.modelContextWindows,
      provider.modelCatalog ?? [],
    );
  }
  if (patch.responsesTools !== undefined) provider.responsesTools = patch.responsesTools;
  if (patch.supportsVision !== undefined) {
    provider.supportsVision = patch.supportsVision === true;
  }
  if (patch.modelCapabilities !== undefined) {
    provider.modelCapabilities =
      patch.modelCapabilities === null
        ? undefined
        : normalizeModelCapabilities(patch.modelCapabilities);
  }
  if (patch.visionRoutingModel !== undefined) {
    provider.visionRoutingModel =
      patch.visionRoutingModel === null
        ? undefined
        : sanitizeName(patch.visionRoutingModel) || undefined;
  }
  if (patch.boundInstanceId !== undefined) {
    provider.boundInstanceId =
      patch.boundInstanceId === null
        ? undefined
        : normalizeBoundInstanceId(patch.boundInstanceId);
  }
  if (patch.website !== undefined) {
    provider.website = sanitizeName(patch.website) || undefined;
  }
  if (patch.apiKeyUrl !== undefined) {
    provider.apiKeyUrl = sanitizeName(patch.apiKeyUrl) || undefined;
  }
  if (patch.authScheme !== undefined) provider.authScheme = patch.authScheme;
  if (patch.wireApi !== undefined) {
    provider.wireApi =
      patch.wireApi === null ? undefined : normalizeWireApi(patch.wireApi);
  }
  if (patch.supportsWebsockets !== undefined || patch.wireApi !== undefined) {
    provider.supportsWebsockets = normalizeSupportsWebsockets(
      patch.supportsWebsockets ?? provider.supportsWebsockets,
      provider.wireApi ?? undefined,
      provider.baseUrl,
    );
  }
  if (patch.enableModePreference !== undefined) {
    provider.enableModePreference =
      patch.enableModePreference === null
        ? undefined
        : normalizeEnableModePreference(patch.enableModePreference);
  }
  if (patch.integrationType !== undefined) {
    provider.integrationType = normalizeIntegrationType(patch.integrationType);
  }
  if (patch.customUsage !== undefined) {
    provider.customUsage = normalizeCustomProviderUsage(patch.customUsage);
  }
  if (patch.boundOauthAccountId !== undefined) {
    provider.boundOauthAccountId =
      patch.boundOauthAccountId === null
        ? undefined
        : normalizeBoundOauthAccountId(patch.boundOauthAccountId);
  }
  enforceDeepSeekProvider(provider);
  provider.updatedAt = Date.now();
  if (modelKey && patch.keyModelConfig) {
    Object.assign(modelKey, normalizeApiKeyModelConfig(patch.keyModelConfig.config));
    modelKey.updatedAt = provider.updatedAt;
  }
  await writeProviders(providers);
  return { ...provider, apiKeys: provider.apiKeys.map((apiKey) => ({ ...apiKey })) };
});

export const addApiKeyToCodexModelProvider = serializedProviderMutation(async function (
  providerId: string,
  apiKey: string,
  apiKeyName?: string,
  usageApiKey?: string,
): Promise<CodexModelProvider> {
  const providers = await ensureProvidersLoaded();
  const provider = providers.find((item) => item.id === providerId);
  if (!provider || provider.deletedAt) throw new Error('PROVIDER_NOT_FOUND');
  ensureApiKeyOnProvider(provider, apiKey, apiKeyName);
  if (usageApiKey?.trim() && isOpenAIOfficialUsageUrl(provider.baseUrl)) {
    const key = provider.apiKeys.find(item => item.apiKey.trim() === apiKey.trim())!;
    key.usageApiKey = usageApiKey.trim();
    key.usageKeyVersion = (key.usageKeyVersion ?? 0) + 1;
  }
  await allowExplicitApiKey(provider, apiKey);
  provider.updatedAt = Date.now();
  await writeProviders(providers);
  return { ...provider, apiKeys: provider.apiKeys.map((item) => ({ ...item, ...cloneCodexProviderModelConfig(item) })) };
});

export const removeApiKeyFromCodexModelProvider = serializedProviderMutation(async function (
  providerId: string,
  apiKeyId: string,
): Promise<CodexModelProvider> {
  const providers = await ensureProvidersLoaded();
  const provider = providers.find((item) => item.id === providerId);
  if (!provider || provider.deletedAt) throw new Error('PROVIDER_NOT_FOUND');
  const removedKey = provider.apiKeys.find((item) => item.id === apiKeyId);
  const nextApiKeys = provider.apiKeys.filter((item) => item.id !== apiKeyId);
  if (nextApiKeys.length === provider.apiKeys.length) {
    return { ...provider, apiKeys: provider.apiKeys.map((item) => ({ ...item, ...cloneCodexProviderModelConfig(item) })) };
  }
  provider.apiKeys = nextApiKeys;
  if (removedKey) {
    provider.excludedApiKeyHashes = [...new Set([
      ...(provider.excludedApiKeyHashes ?? []), await apiKeyFingerprint(removedKey.apiKey),
    ])];
  }
  provider.updatedAt = Date.now();
  await writeProviders(providers);
  return { ...provider, apiKeys: provider.apiKeys.map((item) => ({ ...item, ...cloneCodexProviderModelConfig(item) })) };
});

/** Explicit rename for an existing provider API key (#1510). Does not rewrite key material. */
export const renameApiKeyOnCodexModelProvider = serializedProviderMutation(async function (
  providerId: string,
  apiKeyId: string,
  name: string,
): Promise<CodexModelProvider> {
  const providers = await ensureProvidersLoaded();
  const provider = providers.find((item) => item.id === providerId);
  if (!provider || provider.deletedAt) throw new Error('PROVIDER_NOT_FOUND');
  const apiKey = provider.apiKeys.find((item) => item.id === apiKeyId);
  if (!apiKey) throw new Error('API_KEY_NOT_FOUND');

  const now = Date.now();
  apiKey.name = sanitizeName(name);
  apiKey.updatedAt = now;
  provider.updatedAt = now;
  await writeProviders(providers);
  return { ...provider, apiKeys: provider.apiKeys.map((item) => ({ ...item, ...cloneCodexProviderModelConfig(item) })) };
});

/** Replace the secret for an existing provider API key without changing its id. */
export const updateApiKeyOnCodexModelProvider = serializedProviderMutation(async function (
  providerId: string,
  apiKeyId: string,
  apiKey: string,
  name?: string,
): Promise<CodexModelProvider> {
  const normalizedApiKey = sanitizeApiKey(apiKey);
  if (!normalizedApiKey) throw new Error("API_KEY_REQUIRED");

  const providers = await ensureProvidersLoaded();
  const provider = providers.find((item) => item.id === providerId);
  if (!provider || provider.deletedAt) throw new Error("PROVIDER_NOT_FOUND");
  const existing = provider.apiKeys.find((item) => item.id === apiKeyId);
  if (!existing) throw new Error("API_KEY_NOT_FOUND");

  const duplicate = provider.apiKeys.some(
    (item) => item.id !== apiKeyId && sanitizeApiKey(item.apiKey) === normalizedApiKey,
  );
  if (duplicate) throw new Error("API_KEY_EXISTS");

  const now = Date.now();
  existing.apiKey = normalizedApiKey;
  await allowExplicitApiKey(provider, normalizedApiKey);
  if (name !== undefined) {
    existing.name = sanitizeName(name);
  }
  existing.updatedAt = now;
  provider.updatedAt = now;
  await writeProviders(providers);
  return { ...provider, apiKeys: provider.apiKeys.map((item) => ({ ...item, ...cloneCodexProviderModelConfig(item) })) };
});

export async function testCodexModelProviderConnection(input: {
  baseUrl: string;
  apiKey: string;
  authScheme?: 'x-api-key' | 'bearer';
  wireApi?: CodexProviderWireApi | null;
}): Promise<CodexLocalAccessTestResult> {
  return await invoke('codex_test_model_provider_connection', {
    baseUrl: input.baseUrl,
    apiKey: input.apiKey,
    wireApi: input.wireApi ?? null,
    authScheme: input.authScheme ?? null,
  });
}

export interface CodexModelProviderChatTestTarget {
  providerId: string;
  providerName: string;
  baseUrl: string;
  apiKeyId?: string | null;
  apiKeyName?: string | null;
  apiKey: string;
  authScheme?: 'x-api-key' | 'bearer';
  wireApi?: CodexProviderWireApi | null;
  modelCatalog?: string[];
}

export interface CodexModelProviderChatTestRecord {
  providerId: string;
  providerName: string;
  apiKeyId?: string | null;
  apiKeyName?: string | null;
  wireApi: CodexProviderWireApi;
  accessMode: 'direct' | 'gateway';
  modelId?: string | null;
  success: boolean;
  prompt: string;
  reply?: string | null;
  error?: string | null;
  durationMs?: number | null;
  firstTextMs?: number | null;
  timestamp: number;
}

export interface CodexModelProviderChatTestBatchResult {
  runId: string;
  records: CodexModelProviderChatTestRecord[];
  successCount: number;
  failureCount: number;
}

export function compareCodexModelProviderChatTestRecords(
  left: CodexModelProviderChatTestRecord,
  right: CodexModelProviderChatTestRecord,
): number {
  if (left.success !== right.success) return left.success ? -1 : 1;
  if (!left.success) return 0;
  return (left.durationMs ?? Number.MAX_SAFE_INTEGER) - (right.durationMs ?? Number.MAX_SAFE_INTEGER);
}

export interface CodexModelProviderChatTestProgressPayload {
  runId: string;
  total: number;
  completed: number;
  successCount: number;
  failureCount: number;
  running: boolean;
  phase:
    | 'batch_started'
    | 'provider_started'
    | 'provider_completed'
    | 'batch_completed'
    | 'batch_cancelled';
  currentProviderId?: string | null;
  item?: CodexModelProviderChatTestRecord | null;
}

export async function testCodexModelProviderChatBatch(input: {
  targets: CodexModelProviderChatTestTarget[];
  prompt?: string | null;
  model?: string | null;
  runId?: string | null;
}): Promise<CodexModelProviderChatTestBatchResult> {
  return await invoke('codex_model_provider_chat_test_batch', {
    targets: input.targets,
    prompt: input.prompt ?? null,
    model: input.model ?? null,
    runId: input.runId ?? null,
  });
}

export async function cancelCodexModelProviderChatTest(runId: string): Promise<boolean> {
  return await invoke('codex_cancel_model_provider_chat_test', { runId });
}

const officialUsageQueries = new Map<string, Promise<CodexModelProviderUsageSummary>>();

export async function queryCodexModelProviderUsage(input: {
  baseUrl: string;
  apiKey: string;
  accountId?: string;
  usageApiKey?: string;
  integrationType?: 'sub2api' | 'new_api' | null;
  customUsage?: CustomProviderUsage;
}): Promise<CodexModelProviderUsageSummary> {
  if (!isOpenAIOfficialUsageUrl(input.baseUrl)) {
    const summary = await queryModelProviderUsage({ ...input, respectRelayBalanceSwitch: true });
    // Some /usage responses report the billing mode instead of the API type.
    // Keep the original detail rows and use the same detection as account cards.
    const mode = resolveModelProviderUsageMode(summary);
    return mode === 'sub2api' || mode === 'new_api' ? { ...summary, mode } : summary;
  }
  if (!input.usageApiKey?.trim()) throw new Error('OPENAI_USAGE_NOT_CONFIGURED');
  const id = JSON.stringify([input.usageApiKey.trim(), input.accountId]);
  const existing = officialUsageQueries.get(id);
  if (existing) return await existing;
  const pending = queryModelProviderUsage(input);
  officialUsageQueries.set(id, pending);
  try { return await pending; }
  finally { if (officialUsageQueries.get(id) === pending) officialUsageQueries.delete(id); }
}

export const OPENAI_USAGE_CONFIG_CHANGED_EVENT = 'codex-openai-usage-config-changed';

/** Query settings are account-specific; ordinary model edits never overwrite them. */
export const updateCodexOpenAIUsageKey = serializedProviderMutation(async function (
  providerId: string, apiKeyId: string, usageApiKey: string,
  expected: { apiKey: string; usageApiKey?: string },
): Promise<CodexModelProvider> {
  const providers = await ensureProvidersLoaded();
  const provider = providers.find(item => item.id === providerId && !item.deletedAt);
  const key = provider?.apiKeys.find(item => item.id === apiKeyId);
  if (!provider || !key || !isOpenAIOfficialUsageUrl(provider.baseUrl) ||
      key.apiKey !== expected.apiKey || (key.usageApiKey ?? '') !== (expected.usageApiKey ?? '')) {
    throw new Error('OPENAI_USAGE_CONFIG_CHANGED');
  }
  key.usageApiKey = sanitizeApiKey(usageApiKey) || undefined;
  key.usageKeyVersion = (key.usageKeyVersion ?? 0) + 1;
  key.updatedAt = provider.updatedAt = Date.now();
  await writeProviders(providers);
  if (typeof window !== 'undefined') window.dispatchEvent(new CustomEvent(OPENAI_USAGE_CONFIG_CHANGED_EVENT, { detail: { providerId, apiKeyId, binding: openAIUsageBinding(providerId, apiKeyId, key.usageKeyVersion) } }));
  return cloneProviders([provider])[0];
});

export async function saveCodexModelProviderDetectedIntegrationType(
  providerId: string,
  integrationType: 'sub2api' | 'new_api',
): Promise<CodexModelProvider> {
  return updateCodexModelProvider(providerId, { integrationType });
}

/** A delayed import query must not override a provider edited while it was running. */
export const saveImportedCodexUsageTypes = serializedProviderMutation(async function (
  detected: Map<string, { baseUrl: string; apiKey: string; mode: 'sub2api' | 'new_api' }>,
): Promise<void> {
  const providers = await ensureProvidersLoaded();
  let changed = false;
  for (const provider of providers) {
    const result = detected.get(provider.id);
    if (!result || provider.deletedAt || provider.integrationType || provider.customUsage ||
        provider.baseUrl !== result.baseUrl || !provider.apiKeys.some(key => key.apiKey === result.apiKey)) continue;
    provider.integrationType = result.mode;
    provider.updatedAt = Date.now();
    changed = true;
  }
  if (changed) await writeProviders(providers);
});

export const deleteCodexModelProvider = serializedProviderMutation(async function (providerId: string): Promise<void> {
  const providers = await ensureProvidersLoaded();
  const index = providers.findIndex(item => item.id === providerId && !item.deletedAt);
  if (index < 0) return;
  const previous = providers[index];
  const now = Date.now();
  providers[index] = { id: previous.id, name: previous.name, baseUrl: previous.baseUrl,
    supportsWebsockets: false, apiKeys: [], createdAt: previous.createdAt, updatedAt: now, deletedAt: now };
  await writeProviders(providers);
});

export const upsertCodexModelProviderFromCredential = serializedProviderMutation(async function (
  input: UpsertFromCredentialInput,
): Promise<CodexModelProvider> {
  const apiBaseUrl = normalizeBaseUrlForStore(input.apiBaseUrl);
  const normalizedBaseUrl = normalizeCodexModelProviderBaseUrl(apiBaseUrl);
  const apiKey = sanitizeApiKey(input.apiKey);
  if (!normalizedBaseUrl || !apiKey) {
    throw new Error('PROVIDER_CREDENTIAL_INVALID');
  }
  const providers = await ensureProvidersLoaded();
  const requestedProviderId = input.providerId?.trim() ?? '';
  let provider = findCodexModelProviderById(providers, requestedProviderId);
  if (!provider && !isManagedProviderId(requestedProviderId)) {
    provider = findCodexModelProviderByBaseUrl(providers, apiBaseUrl, apiKey);
  }

  if (!provider) {
    const now = Date.now();
    const wireApi = normalizeWireApi(input.wireApi);
    provider = {
      id: isManagedProviderId(requestedProviderId) ? requestedProviderId : createProviderId(),
      name:
        sanitizeName(input.providerName ?? '') ||
        deriveProviderNameFromBaseUrl(apiBaseUrl),
      baseUrl: apiBaseUrl,
      sourceTag: sanitizeName(input.sourceTag ?? '') || undefined,
      modelCatalog:
        normalizeModelCatalog(input.modelCatalog) ??
        presetModelCatalogForBaseUrl(apiBaseUrl),
      supportsVision: input.supportsVision === true,
      responsesTools: input.responsesTools,
      modelCapabilities: normalizeModelCapabilities(input.modelCapabilities),
      visionRoutingModel: sanitizeName(input.visionRoutingModel ?? '') || undefined,
      integrationType: normalizeIntegrationType(input.integrationType),
      website: sanitizeName(input.website ?? '') || undefined,
      apiKeyUrl: sanitizeName(input.apiKeyUrl ?? '') || undefined,
      wireApi,
      supportsWebsockets: normalizeSupportsWebsockets(input.supportsWebsockets, wireApi, apiBaseUrl),
      enableModePreference: 'auto',
      boundOauthAccountId: undefined,
      apiKeys: [],
      createdAt: now,
      updatedAt: now,
    };
    providers.push(provider);
  } else if (input.providerName && sanitizeName(input.providerName)) {
    provider.name = sanitizeName(input.providerName);
    provider.updatedAt = Date.now();
  }

  delete provider.deletedAt;
  if (input.sourceTag !== undefined) {
    provider.sourceTag = sanitizeName(input.sourceTag ?? '') || undefined;
  }

  const previous = findCodexModelProviderById(providers, input.previousProviderId);
  const sameEndpoint = previous && normalizeCodexModelProviderBaseUrl(previous.baseUrl) === normalizedBaseUrl;
  const moveResult = sameEndpoint ? 'not_moved' : moveCodexProviderApiKey(providers, previous?.id, provider.id, apiKey);
  if (moveResult === 'not_moved' || moveResult === 'name_conflict') {
    ensureApiKeyOnProvider(provider, apiKey, input.apiKeyName);
  }
  await allowExplicitApiKey(provider, apiKey);
  provider.baseUrl = apiBaseUrl;
  const key = provider.apiKeys.find((item) => sanitizeApiKey(item.apiKey) === apiKey)!;
  if (input.usageApiKey !== undefined && isOpenAIOfficialUsageUrl(apiBaseUrl)) {
    key.usageApiKey = sanitizeApiKey(input.usageApiKey) || undefined;
    key.usageKeyVersion = (key.usageKeyVersion ?? 0) + 1;
  }
  Object.assign(key, normalizeApiKeyModelConfig(input));
  key.updatedAt = Date.now();
  if (input.website !== undefined) {
    provider.website = sanitizeName(input.website ?? '') || undefined;
  }
  if (input.apiKeyUrl !== undefined) {
    provider.apiKeyUrl = sanitizeName(input.apiKeyUrl ?? '') || undefined;
  }
  if (input.authScheme !== undefined) provider.authScheme = input.authScheme;
  if (input.wireApi !== undefined) {
    provider.wireApi = normalizeWireApi(input.wireApi);
  }
  if (input.supportsWebsockets !== undefined || input.wireApi !== undefined) {
    provider.supportsWebsockets = normalizeSupportsWebsockets(
      input.supportsWebsockets ?? provider.supportsWebsockets,
      provider.wireApi ?? undefined,
      provider.baseUrl,
    );
  }
  if (input.integrationType !== undefined) {
    provider.integrationType = normalizeIntegrationType(input.integrationType);
  }
  enforceDeepSeekProvider(provider);
  provider.updatedAt = Date.now();
  await writeProviders(providers);
  return { ...provider, apiKeys: provider.apiKeys.map((item) => ({ ...item, ...cloneCodexProviderModelConfig(item) })) };
});

export function findCodexModelProviderAccountIds(
  providers: CodexModelProvider[],
  accounts: CodexAccount[],
  allProviders = providers,
): string[] {
  const providerIds = new Set(providers.map(provider => provider.id.trim()).filter(Boolean));
  return accounts.filter(account => {
    if ((account.auth_mode ?? '').trim().toLowerCase() !== 'apikey') return false;
    const provider = findCodexModelProviderForAccount(allProviders, account);
    return provider !== null && providerIds.has(provider.id);
  }).map(account => account.id);
}
