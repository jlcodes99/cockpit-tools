import type { CodexQuickConfig } from "../types/codex";
import { invoke } from "@tauri-apps/api/core";

export async function getCodexInstanceQuickConfig(
  instanceId: string,
  apiServicePreview = false,
  previewAccountId?: string | null,
): Promise<CodexQuickConfig> {
  return await invoke("codex_get_instance_quick_config", {
    instanceId,
    apiServicePreview,
    previewAccountId,
  });
}

export const CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT =
  "CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT";

interface ConfigServiceOptions {
  loader: (
    instanceId: string,
    apiServicePreview?: boolean,
    previewAccountId?: string | null,
  ) => Promise<CodexQuickConfig>;
  timeoutMs?: number;
  maxEntries?: number;
}

interface PendingRead {
  promise: Promise<CodexQuickConfig>;
  resolve: (config: CodexQuickConfig) => void;
  reject: (error: unknown) => void;
  timer?: ReturnType<typeof setTimeout>;
}

/** 启动预览只缓存实例配置快照；后台读超时不影响已有快照。 */
export function createCodexLaunchPreviewConfigService({
  loader,
  timeoutMs = 10_000,
  maxEntries = 20,
}: ConfigServiceOptions) {
  const cache = new Map<string, CodexQuickConfig>();
  const pendingReads = new Map<string, PendingRead>();

  // Two different accounts can be previewed against the same profile concurrently.
  const targetKey = (instanceId: string, apiServicePreview = false, accountId?: string | null) =>
    JSON.stringify([instanceId, apiServicePreview, apiServicePreview ? null : accountId ?? null]);

  const cacheConfig = (key: string, config: CodexQuickConfig) => {
    cache.delete(key);
    cache.set(key, config);
    while (cache.size > Math.max(1, maxEntries)) {
      const oldestId = cache.keys().next().value;
      if (oldestId === undefined) break;
      cache.delete(oldestId);
    }
  };

  const getCachedCodexLaunchPreviewConfig = (
    profile: string,
    apiServicePreview = false,
    previewAccountId?: string | null,
  ): CodexQuickConfig | null => {
    const key = targetKey(profile, apiServicePreview, previewAccountId);
    const config = cache.get(key);
    if (!config) return null;
    // 最近打开的实例保留，避免多开实例的历史缓存无限增长。
    cache.delete(key);
    cache.set(key, config);
    return config;
  };

  const finishRead = (key: string, request: PendingRead): boolean => {
    if (pendingReads.get(key) !== request) return false;
    pendingReads.delete(key);
    clearTimeout(request.timer);
    return true;
  };

  const invalidatePreviewCache = (profile: string, savedTarget?: string) => {
    // IPC reads cannot be cancelled. Detach earlier snapshots before they can
    // repopulate a different target with the previous profile settings.
    for (const [key, request] of pendingReads) {
      if (key !== savedTarget && JSON.parse(key)[0] === profile && finishRead(key, request)) {
        request.reject(new Error("CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED"));
      }
    }
    for (const oldKey of cache.keys()) {
      if (JSON.parse(oldKey)[0] === profile) cache.delete(oldKey);
    }
  };

  const rememberCodexLaunchPreviewConfig = (
    profile: string,
    config: CodexQuickConfig,
    apiServicePreview = false,
    previewAccountId?: string | null,
  ): void => {
    const key = targetKey(profile, apiServicePreview, previewAccountId);
    invalidatePreviewCache(profile, key);
    cacheConfig(key, config);
    const request = pendingReads.get(key);
    if (request && finishRead(key, request)) {
      // 保存结果比进行中的读取更新：让等待读取的界面也收到保存后的值。
      request.resolve(config);
    }
  };

  const loadCodexLaunchPreviewConfig = (
    profile: string,
    apiServicePreview = false,
    previewAccountId?: string | null,
  ): Promise<CodexQuickConfig> => {
    const key = targetKey(profile, apiServicePreview, previewAccountId);
    const existing = pendingReads.get(key);
    if (existing) return existing.promise;

    let resolve!: PendingRead["resolve"];
    let reject!: PendingRead["reject"];
    const promise = new Promise<CodexQuickConfig>((onResolve, onReject) => {
      resolve = onResolve;
      reject = onReject;
    });
    const request: PendingRead = { promise, resolve, reject };
    pendingReads.set(key, request);
    request.timer = setTimeout(() => {
      if (!finishRead(key, request)) return;
      reject(new Error(CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT));
    }, timeoutMs);

    // IPC 无法取消；身份检查防止超时、重试或保存后的旧结果覆盖新状态。
    void Promise.resolve()
      .then(() => loader(profile, apiServicePreview, previewAccountId))
      .then(
        (config) => {
          if (!finishRead(key, request)) return;
          cacheConfig(key, config);
          resolve(config);
        },
        (error: unknown) => {
          if (finishRead(key, request)) reject(error);
        },
      );
    return promise;
  };

  return {
    invalidatePreviewCache,
    getCachedCodexLaunchPreviewConfig,
    loadCodexLaunchPreviewConfig,
    rememberCodexLaunchPreviewConfig,
  };
}

export const {
  invalidatePreviewCache,
  getCachedCodexLaunchPreviewConfig,
  loadCodexLaunchPreviewConfig,
  rememberCodexLaunchPreviewConfig,
} = createCodexLaunchPreviewConfigService({ loader: getCodexInstanceQuickConfig });
