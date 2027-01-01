import { relayRoute } from './apikeyFunLinks';
import { isOpenAIOfficialUsageAccount, isOpenAIOfficialUsageUrl } from './openaiOfficialUsage';
import type { ModelProviderUsageIntegrationType, ModelProviderUsageSummary } from '../services/modelProviderUsageService';
import { codexProviderNeedsProtocolGateway } from './codexLocalAccessAccounts';
import type { CodexAccount } from "../types/codex";
import {
  buildCodexProviderGatewayBindId,
  CODEX_PROVIDER_GATEWAY_BIND_PREFIX,
} from "../types/instance.ts";
import {
  DEEPSEEK_API_BASE_URL,
  DEEPSEEK_API_PROVIDER_ID,
  DEEPSEEK_CODEX_MODEL_CATALOG,
  OPENCODE_GO_API_PROVIDER_ID,
  findCodexApiProviderPresetByBaseUrl,
} from "./codexProviderPresets.ts";
import {
  isCodexApiKeyAccount,
  isCodexChatCompletionsApiKeyAccount,
  isCodexNewApiAccount,
} from "../types/codex.ts";

export const DEEPSEEK_ACCESS_MODE_GATEWAY = "gateway";
export const DEEPSEEK_ACCESS_MODE_DIRECT = "direct";
export const DEEPSEEK_ACCESS_MODE_CDP = "cdp";
export const DEEPSEEK_DEFAULT_STARTUP_MODEL = "deepseek-flash";

export const DEEPSEEK_DIRECT_MODELS = [
  {
    id: "deepseek-flash",
    label: "DeepSeek-V4.1-Flash",
  },
  {
    id: "deepseek-v4-pro",
    label: "DeepSeek-V4-Pro",
  },
] as const;

export type DeepSeekAccessMode = "gateway" | "direct" | "cdp";

export function codexProviderAccessModes(account: DeepSeekStartTarget): DeepSeekAccessMode[] {
  if (account.api_provider_id === "workbuddy_acp" || account.api_provider_id === "antigravity_acp") return ["gateway"];
  const needsGateway = Boolean(account.upstream_grok_account_id?.trim())
    || account.api_provider_id === "cockpit_chatgpt_plan"
    || codexProviderNeedsProtocolGateway(account);
  return needsGateway ? ["gateway", "cdp"] : ["gateway", "direct", "cdp"];
}

export function resolveCodexProviderAccessMode(account?: DeepSeekStartTarget | null): DeepSeekAccessMode | undefined {
  if (!account) return undefined;
  if (account.api_provider_id === "workbuddy_acp" || account.api_provider_id === "antigravity_acp") return "gateway";
  const stored = account.api_instance_access_mode?.trim().toLowerCase();
  return codexProviderAccessModes(account).find((mode) => mode === stored)
    ?? (isDeepSeekAccount(account) ? "gateway" : undefined);
}

export function resolveCodexProviderBindAccountId(
  account: DeepSeekStartTarget & { id: string },
  fallback = account.id,
): string {
  const mode = resolveCodexProviderAccessMode(account);
  if (mode === "gateway") return buildCodexProviderGatewayBindId(account.id);
  return mode ? account.id : fallback;
}

export type DeepSeekStartTarget = Pick<
  CodexAccount,
  | "api_provider_id"
  | "api_base_url"
  | "api_wire_api"
  | "api_instance_access_mode"
  | "api_startup_model"
  | "api_model_catalog"
  | "upstream_grok_account_id"
> & {
  id?: string;
};

export type DeepSeekStartChoice = {
  accessMode: DeepSeekAccessMode;
  modelId: string;
};

export function isKimiCodeUrl(baseUrl?: string | null): boolean {
  try {
    const url = new URL(baseUrl?.trim() ?? "");
    return url.protocol === "https:" && !url.port && !url.username && !url.password &&
      ["api.kimi.ai", "api.kimi.com"].includes(url.hostname) &&
      ["/coding", "/coding/v1"].includes(url.pathname.replace(/\/+$/, ""));
  } catch {
    return false;
  }
}

export function isCodexTokenPlanAccount(
  account: Pick<CodexAccount, "api_provider_id" | "api_base_url">,
): boolean {
  const providerId = (account.api_provider_id || "").trim().toLowerCase();
  if (isKimiCodeUrl(account.api_base_url) || findCodexApiProviderPresetByBaseUrl(account.api_base_url ?? "")?.id === OPENCODE_GO_API_PROVIDER_ID) {
    return true;
  }
  if (
    providerId === "minimax" ||
    providerId === "minimax-cn" ||
    providerId === "minimax-portal" ||
    providerId === "minimax-portal-cn" ||
    providerId === "zhipu" ||
    providerId === "zai" ||
    providerId === "zai-coding-plan"
  ) {
    return true;
  }
  try {
    const host = new URL((account.api_base_url || "").trim()).hostname.toLowerCase();
    return [
      "api.minimax.cn",
      "api.minimaxi.com",
      "www.minimaxi.com",
      "api.minimax.io",
      "www.minimax.io",
      "open.bigmodel.cn",
      "bigmodel.cn",
      "api.z.ai",
      "z.ai",
    ].includes(host);
  } catch {
    return false;
  }
}

export function isDeepSeekAccount(
  account: Pick<CodexAccount, "api_provider_id" | "api_base_url">,
): boolean {
  const providerId = (account.api_provider_id || "").trim().toLowerCase();
  if (providerId === DEEPSEEK_API_PROVIDER_ID) {
    return true;
  }
  const baseUrl = (account.api_base_url || "").trim().toLowerCase();
  return (
    baseUrl.includes("api.deepseek.com") ||
    baseUrl === DEEPSEEK_API_BASE_URL.toLowerCase()
  );
}

export function isApiKeyFunUsageAccount(account: Pick<CodexAccount, "api_base_url">): boolean {
  return Boolean(relayRoute(account.api_base_url));
}

export function isMoonshotBalanceUrl(baseUrl?: string | null): boolean {
  try {
    const url = new URL(baseUrl?.trim() ?? "");
    return url.protocol === "https:" && !url.port && !url.username && !url.password &&
      ["api.moonshot.cn", "api.moonshot.ai"].includes(url.hostname) &&
      ["", "/v1", "/anthropic"].includes(url.pathname.replace(/\/+$/, ""));
  } catch {
    return false;
  }
}

export function canShowCodexProviderBalance(
  relayBalanceDisabled: boolean,
  baseUrl?: string | null,
  mode?: string | null,
): boolean {
  if (!relayBalanceDisabled || mode === "cockpit" || isOpenAIOfficialUsageUrl(baseUrl ?? "")) {
    return true;
  }
  const provider = { api_base_url: baseUrl ?? undefined, api_provider_id: undefined };
  return isDeepSeekAccount(provider) || isCodexTokenPlanAccount(provider) || isMoonshotBalanceUrl(baseUrl);
}

export function isCodexApiKeyUsageQueryEligible(
  account: CodexAccount,
  integrationType?: ModelProviderUsageIntegrationType | 'custom' | null,
  summary?: Pick<ModelProviderUsageSummary, 'mode' | 'cockpit'>,
): boolean {
  const tokenPlan = isCodexTokenPlanAccount(account);
  return (
    isCodexApiKeyAccount(account) &&
    !isCodexNewApiAccount(account) &&
    (!isCodexChatCompletionsApiKeyAccount(account) ||
      isDeepSeekAccount(account) ||
      tokenPlan || isOpenAIOfficialUsageAccount(account) || isApiKeyFunUsageAccount(account) ||
      isMoonshotBalanceUrl(account.api_base_url) ||
      integrationType === 'sub2api' || integrationType === 'new_api' ||
      integrationType === 'custom' || summary?.mode === 'custom' ||
      summary?.mode === 'sub2api' || summary?.mode === 'new_api' || Boolean(summary?.cockpit)) &&
    Boolean(account.openai_api_key?.trim())
  );
}

export function shouldShowCodexApiKeyUsagePanel(
  account: CodexAccount,
  hideRelayQuota = false,
): boolean {
  if (!isCodexApiKeyAccount(account) || isCodexNewApiAccount(account)) {
    return false;
  }
  const deepseek = isDeepSeekAccount(account);
  const tokenPlan = isCodexTokenPlanAccount(account);
  const moonshot = isMoonshotBalanceUrl(account.api_base_url);
  if (isCodexChatCompletionsApiKeyAccount(account) && !deepseek && !tokenPlan && !moonshot && !isOpenAIOfficialUsageAccount(account) && !isApiKeyFunUsageAccount(account)) {
    return false;
  }
  return !hideRelayQuota || deepseek || tokenPlan || moonshot || isOpenAIOfficialUsageAccount(account);
}

export function isDeepSeekResponsesAccount(
  account: Pick<CodexAccount, "api_provider_id" | "api_base_url" | "api_wire_api">,
): boolean {
  if (!isDeepSeekAccount(account)) {
    return false;
  }
  const wire = (account.api_wire_api || "responses").trim().toLowerCase();
  return wire === "responses";
}

export function resolveDeepSeekAccessMode(
  account?: DeepSeekStartTarget | null,
): DeepSeekAccessMode {
  if (!account || !isDeepSeekResponsesAccount(account)) {
    return DEEPSEEK_ACCESS_MODE_GATEWAY;
  }
  const mode = (account.api_instance_access_mode || "").trim().toLowerCase();
  if (mode === DEEPSEEK_ACCESS_MODE_DIRECT) {
    return DEEPSEEK_ACCESS_MODE_DIRECT;
  }
  if (mode === DEEPSEEK_ACCESS_MODE_CDP) {
    return DEEPSEEK_ACCESS_MODE_CDP;
  }
  return DEEPSEEK_ACCESS_MODE_GATEWAY;
}

export function isDeepSeekDirectAccess(
  account: Pick<
    CodexAccount,
    "api_provider_id" | "api_base_url" | "api_wire_api" | "api_instance_access_mode"
  >,
): boolean {
  return resolveDeepSeekAccessMode(account) === DEEPSEEK_ACCESS_MODE_DIRECT;
}

export function isDeepSeekCdpAccess(
  account: Pick<
    CodexAccount,
    "api_provider_id" | "api_base_url" | "api_wire_api" | "api_instance_access_mode"
  >,
): boolean {
  return resolveDeepSeekAccessMode(account) === DEEPSEEK_ACCESS_MODE_CDP;
}

export function shouldUseDeepSeekProviderGateway(
  account: Pick<
    CodexAccount,
    "api_provider_id" | "api_base_url" | "api_wire_api" | "api_instance_access_mode"
  >,
): boolean {
  return (
    isDeepSeekAccount(account) &&
    !isDeepSeekDirectAccess(account) &&
    !isDeepSeekCdpAccess(account)
  );
}

export function resolveDeepSeekStartupModel(
  account?: Pick<CodexAccount, "api_startup_model" | "api_model_catalog"> | null,
): string {
  const model = (account?.api_startup_model || "").trim().toLowerCase();
  const catalog = (account?.api_model_catalog ?? [])
    .map((item) => item.trim().toLowerCase())
    .filter((item) => item.length > 0);
  if (
    model &&
    (catalog.includes(model) ||
      (DEEPSEEK_CODEX_MODEL_CATALOG as readonly string[]).includes(model) ||
      model === "deepseek-flash")
  ) {
    return model;
  }
  return catalog[0] ?? DEEPSEEK_DEFAULT_STARTUP_MODEL;
}

/** 启动弹框的模型选项：账号模型列表优先，展示名沿用已知映射，其余显示模型 ID。 */
export function resolveDeepSeekModelOptions(
  account?: Pick<CodexAccount, "api_model_catalog"> | null,
): { id: string; label: string }[] {
  const catalog = (account?.api_model_catalog ?? [])
    .map((model) => model.trim())
    .filter((model, index, list) => model.length > 0 && list.indexOf(model) === index);
  const ids = catalog.length > 0 ? catalog : DEEPSEEK_DIRECT_MODELS.map((model) => model.id);
  return ids.map((id) => {
    const known = DEEPSEEK_DIRECT_MODELS.find(
      (model) => model.id.toLowerCase() === id.toLowerCase(),
    );
    return { id, label: known?.label ?? id };
  });
}

export function resolveDeepSeekBindAccountId(
  account: Pick<
    CodexAccount,
    | "id"
    | "api_provider_id"
    | "api_base_url"
    | "api_wire_api"
    | "api_instance_access_mode"
  >,
): string {
  if (shouldUseDeepSeekProviderGateway(account)) {
    return buildCodexProviderGatewayBindId(account.id);
  }
  return account.id;
}

export function parseCodexBoundAccountId(
  bindAccountId?: string | null,
): string | null {
  const bindId = (bindAccountId || "").trim();
  if (!bindId) {
    return null;
  }
  if (bindId.startsWith(CODEX_PROVIDER_GATEWAY_BIND_PREFIX)) {
    return bindId.slice(CODEX_PROVIDER_GATEWAY_BIND_PREFIX.length) || null;
  }
  return bindId;
}
