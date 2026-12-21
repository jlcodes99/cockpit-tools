import type { CodexLocalAccessCollection } from "../types/codexLocalAccess.ts";
import type { CodexInstanceApiRoute, CodexInstanceModelRouting } from "../types/instance.ts";

export const buildCodexModelRoutingValue = (
  enabled: boolean,
  routes: CodexInstanceApiRoute[],
  catalog?: CodexInstanceModelRouting["catalog"],
): CodexInstanceModelRouting => ({
  // null means "no update" to Tauri. Retain routes while explicitly disabling.
  enabled,
  version: 1,
  routes: routes.map((route) => ({
    ...route,
    selectedModels: route.selectedModels?.slice(),
    extraModels: route.extraModels?.slice(),
  })),
  ...(catalog && { catalog }),
});

export const areCodexModelRoutingsEqual = (
  previous: CodexInstanceModelRouting | null | undefined,
  next: CodexInstanceModelRouting | null | undefined,
): boolean =>
  JSON.stringify(previous ?? buildCodexModelRoutingValue(false, [])) ===
  JSON.stringify(next ?? buildCodexModelRoutingValue(false, []));

export const resolveRoutingCatalog = <T extends { model_id: string }>(
  models: T[],
  enabled: boolean,
  defaultModelId: string | null | undefined,
) => ({
  enabled: enabled && models.length > 0,
  models,
  defaultModelId: models.some((model) => model.model_id === defaultModelId)
    ? defaultModelId ?? null
    : null,
});

export interface CodexServiceModelScope {
  accountIds: readonly string[];
  modelPrefix?: string | null;
}

// 跟随 API 服务启动使用的密钥范围，只传递展示需要的成员 ID 和模型前缀。
export function codexServiceModelScope(
  collection?: Pick<CodexLocalAccessCollection, "apiKey" | "apiKeys" | "accountIds"> | null,
): CodexServiceModelScope {
  if (!collection) return { accountIds: [] };
  const key = collection.apiKeys.find((item) => item.enabled && item.key === collection.apiKey.trim());
  const inherits = !key?.providerGateway && (key?.inheritAccountPool ?? !key?.accountIds?.length);
  return {
    accountIds: inherits ? collection.accountIds : key?.accountIds ?? [],
    modelPrefix: key?.modelPrefix,
  };
}
