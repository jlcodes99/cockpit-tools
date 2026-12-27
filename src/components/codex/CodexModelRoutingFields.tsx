import type { CodexServiceModelScope } from "../../utils/codexModelRoutingValue";
import { resolveCodexAccountDisplayName } from "../../utils/codexAccountDisplayName";
import { getPlatformLabel } from "../../utils/platformMeta";
import type { TFunction } from "i18next";
import { confirm as confirmDialog } from "@tauri-apps/plugin-dialog";
import { GitBranch, Info, Plus, RefreshCw, SlidersHorizontal, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { useEscCloseTopmost } from "../../hooks/useEscClose";
import { useModalFocusTrap } from "../../hooks/useModalFocusTrap";
import { CodexAccountPlanBadge } from "./CodexAccountPlanBadge";
import { updateCodexApiKeyCredentials } from "../../services/codexService";
import { listModelProviderModels } from "../../services/modelProviderUsageService";
import type {
  CodexAccount,
  CodexApiProviderMode,
  CodexExperimentalModelDefinition,
  CodexProviderWireApi,
} from "../../types/codex";
import {
  CODEX_PROVIDER_GATEWAY_INTERNAL_NAMESPACE,
  CodexInstanceApiRoute,
  type CodexRoutingCatalog,
} from "../../types/instance";
export { buildCodexModelRoutingValue } from "../../utils/codexModelRoutingValue";
import { SingleSelectDropdown } from "../SingleSelectDropdown";
import { ModalErrorMessage } from "../ModalErrorMessage";
import type { CodexExperimentalModelSource } from "./CodexExperimentalModelEditor";
import "./CodexModelRoutingFields.css";

export const CODEX_MODEL_ROUTE_NAMESPACE_PATTERN =
  /^[a-z0-9][a-z0-9_-]{1,31}$/;
export const CODEX_RESERVED_MODEL_ROUTE_NAMESPACES = new Set([
  "official",
  "subscription",
  "openai",
  "codex",
  "oauth",
]);

export type CodexModelRoutingAccount = {
  id: string;
  email: string;
  auth_mode?: string;
  openai_api_key?: string | null;
  api_base_url?: string | null;
  api_provider_mode?: string | null;
  api_provider_id?: string | null;
  api_provider_name?: string | null;
  api_model_catalog?: string[] | null;
  api_model_mappings?: { client_model: string }[];
  api_wire_api?: string | null;
  api_auth_scheme?: "x-api-key" | "bearer" | null;
};

const PINYIN_TABLE: Record<string, string> = {
  卫: "wei", 龙: "long", 智: "zhi", 谱: "pu", 华: "hua", 为: "wei",
  阿: "a", 里: "li", 腾: "teng", 讯: "xun", 百: "bai", 度: "du",
  豆: "dou", 包: "bao", 火: "huo", 山: "shan", 月: "yue", 之: "zhi",
  暗: "an", 面: "mian", 阶: "jie", 跃: "yue", 星: "xing", 辰: "chen",
  零: "ling", 一: "yi", 万: "wan", 物: "wu", 川: "chuan",
  商: "shang", 汤: "tang", 旷: "kuang", 视: "shi", 深: "shen",
  求: "qiu", 索: "suo", 幻: "huan", 方: "fang", 昆: "kun", 仑: "lun",
  天: "tian", 工: "gong", 飞: "fei", 科: "ke", 大: "da",
  通: "tong", 义: "yi", 千: "qian", 问: "wen", 文: "wen", 心: "xin",
  言: "yan", 测: "ce", 试: "shi", 中: "zhong", 转: "zhuan", 代: "dai",
  理: "li", 专: "zhuan", 线: "xian", 备: "bei", 用: "yong", 正: "zheng",
  式: "shi", 官: "guan", 主: "zhu", 本: "ben", 地: "di", 私: "si",
  有: "you", 云: "yun", 端: "duan", 服: "fu", 务: "wu", 渠: "qu",
  道: "dao", 账: "zhang", 号: "hao", 池: "chi", 快: "kuai", 速: "su",
  高: "gao", 稳: "wen", 定: "ding", 新: "xin", 旧: "jiu", 优: "you",
  选: "xuan", 极: "ji", 简: "jian", 特: "te", 惠: "hui", 企: "qi",
  业: "ye", 个: "ge", 人: "ren", 国: "guo", 内: "nei", 外: "wai",
  海: "hai", 港: "gang", 美: "mei", 日: "ri", 欧: "ou", 亚: "ya",
  二: "er", 三: "san", 四: "si", 五: "wu", 六: "liu", 七: "qi", 八: "ba", 九: "jiu", 十: "shi",
};

const transliteratePinyin = (input: string): string => {
  let result = "";
  for (const char of input) {
    if (PINYIN_TABLE[char]) {
      result += PINYIN_TABLE[char];
    } else {
      result += char;
    }
  }
  return result;
};

const slugifyRouteNamespace = (source: string): string => {
  const converted = transliteratePinyin(source);
  return converted
    .toLowerCase()
    .replace(/^https?:\/\//, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 24);
};

const isSystemGeneratedId = (val: string): boolean =>
  /^(cmp|acc|account|uuid|usr|user|inst|instance)[-_0-9]/i.test(val) ||
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}/i.test(val) ||
  /^\d+$/.test(val);

const isLocalOrIpHost = (host: string): boolean => {
  const h = host.toLowerCase().trim();
  if (
    h === "localhost" ||
    h === "127.0.0.1" ||
    h === "0.0.0.0" ||
    h.startsWith("192.168.") ||
    h.startsWith("10.") ||
    /^\d+(\.\d+)*$/.test(h)
  ) {
    return true;
  }
  return false;
};

const hostFromAccount = (account?: CodexModelRoutingAccount | null): string => {
  const raw = account?.api_base_url?.trim();
  if (!raw) return "";
  try {
    return new URL(raw.includes("://") ? raw : `https://${raw}`).hostname;
  } catch {
    return "";
  }
};

export const shortCodexRouteAccountLabel = (
  account?: CodexModelRoutingAccount | null,
  fallback?: string,
): string => {
  const named = account?.api_provider_name?.trim() ?? "";
  if (named && !/^https?:\/\//i.test(named) && !named.includes(".")) {
    return named;
  }
  const host = hostFromAccount(account);
  if (host && !isLocalOrIpHost(host)) return host;
  return fallback || account?.email || named || "";
};

export const suggestCodexRouteNamespace = (
  account?: CodexModelRoutingAccount | null,
  displayText?: string,
): string => {
  if (!account && !displayText) return "";

  // 1. 下拉框 / 外部传入的明确展示名称 (如 "CPA", "卫龙", "Sub2API")
  const display = displayText?.trim() ?? "";

  // 2. 服务商自定义名称 (如 CPA, 卫龙)
  const named = account?.api_provider_name?.trim() ?? "";

  // 3. 服务商类型 ID (如 cpa, deepseek)
  const providerId = (account?.api_provider_id?.trim() ?? "").toLowerCase();
  const validProviderId =
    providerId &&
    providerId !== "custom" &&
    providerId !== "standard" &&
    providerId !== "default"
      ? providerId
      : "";

  // 4. Email 账号前缀 (过滤系统内部 ID 如 cmp-1783101683979-1)
  const emailPrefix = account?.email?.split("@")[0]?.trim() ?? "";
  const validEmailPrefix =
    emailPrefix &&
    !emailPrefix.startsWith("http") &&
    !isSystemGeneratedId(emailPrefix)
      ? emailPrefix
      : "";

  // 5. 远程域名主名 (如 api.sub2api.com -> sub2api, api.deepseek.com -> deepseek)
  const host = hostFromAccount(account);
  let domainSlug = "";
  if (host && !isLocalOrIpHost(host)) {
    const parts = host.split(".");
    if (parts.length > 1 && parts[0].toLowerCase() === "api") {
      domainSlug = parts[1] ?? "";
    } else {
      domainSlug = parts[0] ?? "";
    }
  }

  const candidates = [display, named, validProviderId, domainSlug, validEmailPrefix];
  for (const source of candidates) {
    if (!source) continue;
    const slug = slugifyRouteNamespace(source);
    if (
      CODEX_MODEL_ROUTE_NAMESPACE_PATTERN.test(slug) &&
      !CODEX_RESERVED_MODEL_ROUTE_NAMESPACES.has(slug) &&
      !isSystemGeneratedId(slug)
    ) {
      return slug;
    }
  }

  return "api";
};

export const normalizeCodexModelRoutingRoutes = (
  routes: CodexInstanceApiRoute[],
  accounts: CodexModelRoutingAccount[],
): CodexInstanceApiRoute[] => {
  const usedNamespaces = new Set<string>();
  return routes.map((route) => {
    const currentNamespace = route.namespace.trim().toLowerCase();
    if (currentNamespace !== CODEX_PROVIDER_GATEWAY_INTERNAL_NAMESPACE) {
      usedNamespaces.add(currentNamespace);
      return route;
    }

    const provider = accounts.find((account) => account.id === route.providerAccountId);
    const suggested = suggestCodexRouteNamespace(
      provider,
      provider ? shortCodexRouteAccountLabel(provider, provider.email) : undefined,
    );
    const base = suggested || "api";
    let namespace = base;
    let suffix = 2;
    while (usedNamespaces.has(namespace)) {
      namespace = `${base}-${suffix}`;
      suffix += 1;
    }
    usedNamespaces.add(namespace);
    return { ...route, namespace };
  });
};

export const createCodexModelRoute = (
  account?: CodexModelRoutingAccount | null,
  displayText?: string,
): CodexInstanceApiRoute => ({
  id:
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID()
      : `route-${Date.now()}-${Math.random().toString(16).slice(2)}`,
  namespace: suggestCodexRouteNamespace(account, displayText),
  providerAccountId: account?.id ?? "",
  enabled: true,
  extraModels: [],
});

export const collectCodexModelRouteNamespaces = (
  routes: CodexInstanceApiRoute[],
): Set<string> =>
  new Set(
    routes
      .map((route) => route.namespace.trim().toLowerCase())
      .filter(Boolean),
  );

export const isCodexRouteManagedModel = (
  modelId: string,
  namespaces: Set<string>,
): boolean => {
  const normalized = modelId.trim().toLowerCase();
  const separator = normalized.indexOf("/");
  return separator > 0 && namespaces.has(normalized.slice(0, separator));
};

export const eligibleCodexModelRoutingAccounts = (
  accounts: CodexModelRoutingAccount[],
): CodexModelRoutingAccount[] =>
  accounts.filter(
    (account) => account.auth_mode?.trim().toLowerCase() === "apikey",
  );

export const collectRouteUpstreamModels = (
  route: CodexInstanceApiRoute,
  account?: CodexModelRoutingAccount | null,
): string[] => {
  const seen = new Set<string>();
  const models: string[] = [];
  for (const value of [
    ...(account?.api_model_catalog ?? []),
    ...(route.extraModels ?? []),
  ]) {
    const model = value.trim();
    if (!model || !seen.add(model.toLowerCase())) continue;
    models.push(model);
  }
  return models;
};

interface ModelSourceOptions {
  serviceModelScope?: CodexServiceModelScope;
  directAccount?: CodexModelRoutingAccount | null;
  routingEnabled?: boolean;
  getAccountDisplayText?: (account: CodexModelRoutingAccount) => string;
}

// 只用当前服务成员的公开模型名。多家供应商共享同一个模型时，具体来源由请求调度决定。
function serviceProviderLabels(accounts: CodexModelRoutingAccount[], ids: readonly string[]) {
  const members = new Set(ids);
  const labels = new Map<string, string | null>();
  for (const account of eligibleCodexModelRoutingAccounts(accounts)) {
    if (!members.has(account.id)) continue;
    const label = shortCodexRouteAccountLabel(account);
    const models = account.api_model_catalog?.length
      ? account.api_model_catalog
      : (account.api_model_mappings ?? []).map((mapping) => mapping.client_model);
    for (const model of models) {
      const key = model.trim().toLowerCase();
      if (key) labels.set(key, labels.has(key) && labels.get(key) !== label ? null : label);
    }
  }
  return labels;
}

export function createCodexModelSourceResolver(
  routes: CodexInstanceApiRoute[],
  accounts: CodexModelRoutingAccount[],
  t: TFunction,
  { serviceModelScope, directAccount, routingEnabled, getAccountDisplayText }: ModelSourceOptions = {},
) {
  if (!serviceModelScope && !routingEnabled && directAccount?.auth_mode?.trim().toLowerCase() === "apikey") {
    const label = shortCodexRouteAccountLabel(directAccount, directAccount.email);
    return () => ({ label, kind: "api" as const });
  }
  const service = serviceModelScope && serviceProviderLabels(accounts, serviceModelScope.accountIds);
  const prefix = serviceModelScope?.modelPrefix?.replace(/\/+$/, "");
  return (modelId: string): CodexExperimentalModelSource => {
    const id = modelId.trim();
    const normalized = prefix && id.startsWith(prefix + "/") ? id.slice(prefix.length + 1) : id;
    const separator = normalized.indexOf("/");
    const namespace = separator > 0 ? normalized.slice(0, separator).trim().toLowerCase() : "";
    // API 服务不会使用实例里保留的混合路由，同名渠道也不能覆盖平台来源。
    if (service || !routingEnabled) {
      if ((namespace === "antigravity" || namespace === "workbuddy") && normalized.slice(separator + 1).trim()) {
        return { label: getPlatformLabel(namespace, t), platform: namespace, kind: "api", managed: false };
      }
      if (service) {
        const key = normalized.toLowerCase();
        if (service.has(key) || separator >= 0 || !/^(gpt-|codex-)/.test(key)) {
          return { label: service.get(key) || t("codex.localAccess.title"), kind: "api", managed: false };
        }
      } else if (separator >= 0) {
        return { label: t("codex.api.provider.custom"), kind: "api", managed: false };
      }
    }
    if (separator < 0) {
      return {
        label: t("instances.form.modelRouting.chatgptSubscription"),
        platform: "codex",
        kind: "subscription",
        managed: false,
      };
    }
    const route = routes.find(
      (item) => item.namespace.trim().toLowerCase() === namespace,
    );
    if (!route) {
      return {
        label: t("instances.form.modelRouting.missingSource"),
        kind: "missing",
        managed: false,
      };
    }
    if (!route.enabled) {
      return {
        label: t("instances.form.modelRouting.disabledSource"),
        kind: "missing",
        managed: true,
      };
    }
    const provider = accounts.find(
      (account) => account.id === route.providerAccountId,
    );
    if (!provider) {
      return {
        label: t("instances.form.modelRouting.unavailableSource"),
        kind: "missing",
        managed: true,
      };
    }
    const upstreamModel = normalized.slice(separator + 1).trim();
    const modelAvailable = (provider.api_model_catalog ?? []).some(
      (model) => model.trim().toLowerCase() === upstreamModel.toLowerCase(),
    );
    if (
      !modelAvailable &&
      (route.extraModels ?? []).every(
        (m) => m.toLowerCase() !== upstreamModel.toLowerCase(),
      )
    ) {
      return {
        label: t("instances.form.modelRouting.modelUnavailable"),
        kind: "missing",
        managed: true,
      };
    }
    return {
      label:
        provider.api_provider_name?.trim() ||
        getAccountDisplayText?.(provider) ||
        provider.email ||
        route.namespace,
      kind: "api",
      managed: true,
    };
  };
}

// Mixed routing is a view, not a destructive edit of the service catalog.
// Keep the base outside the projection even when the two sources share a slug.
export function projectRoutingCatalog(
  base: CodexRoutingCatalog,
  mixed: CodexRoutingCatalog | undefined,
  routes: CodexInstanceApiRoute[],
  accounts: CodexModelRoutingAccount[],
  enabled: boolean,
): CodexRoutingCatalog {
  if (!enabled) return base;
  const { models: currentModels, defaultModelId } = mixed ?? base;
  const providerAccounts = eligibleCodexModelRoutingAccounts(accounts);
  const additions = new Map<string, CodexExperimentalModelDefinition>();

  for (const route of routes) {
    if (!route.enabled) continue;
    const namespace = route.namespace.trim();
    if (!namespace) continue;

    const provider = providerAccounts.find(
      (a) => a.id === route.providerAccountId,
    );
    const allUpstream = collectRouteUpstreamModels(route, provider);
    const selected = route.selectedModels ?? allUpstream;

    for (const upstream of selected) {
      const up = upstream.trim();
      if (!up) continue;
      const fullId = `${namespace}/${up}`;
      additions.set(fullId.toLowerCase(), {
        model_id: fullId,
        display_name: `${namespace} / ${up}`,
      });
    }
  }

  const models = currentModels.filter((model) => {
    const id = model.model_id.trim().toLowerCase();
    return !id.includes("/") || additions.delete(id);
  });
  for (const model of additions.values()) models.push(model);
  return {
    models,
    defaultModelId: models.some((model) => model.model_id === defaultModelId) ? defaultModelId : null,
  };
}

export function toggleRouteModelInRoutes(
  routes: CodexInstanceApiRoute[],
  fullModelId: string,
  accounts: CodexModelRoutingAccount[],
  action: "remove" | "add",
  discoveredRouteId?: string,
): CodexInstanceApiRoute[] {
  const norm = fullModelId.trim();
  const sep = norm.indexOf("/");
  if (sep <= 0) return routes;

  const targetNs = norm.slice(0, sep).toLowerCase();
  const targetUpstream = norm.slice(sep + 1).trim();
  const providerAccounts = eligibleCodexModelRoutingAccounts(accounts);

  return routes.map((route) => {
    if (route.namespace.trim().toLowerCase() !== targetNs ||
      (discoveredRouteId && route.id !== discoveredRouteId)) return route;

    const provider = providerAccounts.find((a) => a.id === route.providerAccountId);
    const allUpstream = collectRouteUpstreamModels(route, provider);
    const currentSelected = route.selectedModels ?? allUpstream;

    if (action === "remove") {
      const nextSelected = currentSelected.filter(
        (m) => m.trim().toLowerCase() !== targetUpstream.toLowerCase(),
      );
      return {
        ...route,
        selectedModels: nextSelected,
      };
    } else {
      const alreadyHas = currentSelected.some(
        (m) => m.trim().toLowerCase() === targetUpstream.toLowerCase(),
      );
      const registerDiscovered = discoveredRouteId && !allUpstream.some(
        (model) => model.toLowerCase() === targetUpstream.toLowerCase(),
      );
      if (alreadyHas && !registerDiscovered) return route;
      return {
        ...route,
        ...(registerDiscovered ? { extraModels: [...(route.extraModels ?? []), targetUpstream] } : {}),
        selectedModels: alreadyHas ? currentSelected : [...currentSelected, targetUpstream],
      };
    }
  });
}

interface CodexModelRoutingModalProps {
  open: boolean;
  disabled?: boolean;
  errorMessage?: string | null;
  enabled?: boolean;
  routes: CodexInstanceApiRoute[];
  accounts: CodexModelRoutingAccount[];
  onClose: () => void;
  onEnabledChange?: (enabled: boolean) => void;
  onRoutesChange: (routes: CodexInstanceApiRoute[]) => void;
  onAccountsRefresh?: () => Promise<void> | void;
  getAccountDisplayText?: (account: CodexModelRoutingAccount) => string;
}

interface CodexModelRoutingFieldsProps {
  disabled?: boolean;
  errorMessage?: string | null;
  enabled: boolean;
  routes: CodexInstanceApiRoute[];
  accounts: CodexModelRoutingAccount[];
  hint?: string;
  variant?: "card" | "row";
  mode?: "summary" | "inline";
  running?: boolean;
  onEnabledChange: (enabled: boolean) => void;
  onRoutesChange: (routes: CodexInstanceApiRoute[]) => void;
  onAccountsRefresh?: () => Promise<void> | void;
  getAccountDisplayText?: (account: CodexModelRoutingAccount) => string;
}

interface CodexModelRoutingEditorProps {
  disabled?: boolean;
  routes: CodexInstanceApiRoute[];
  accounts: CodexModelRoutingAccount[];
  onRoutesChange: (routes: CodexInstanceApiRoute[]) => void;
  onAccountsRefresh?: () => Promise<void> | void;
  getAccountDisplayText?: (account: CodexModelRoutingAccount) => string;
}

export function CodexModelRoutingEditor({
  disabled = false,
  routes,
  accounts,
  onRoutesChange: reportRoutesChange,
  onAccountsRefresh,
  getAccountDisplayText,
}: CodexModelRoutingEditorProps) {
  const { t } = useTranslation();
  const [fetchingAccountId, setFetchingAccountId] = useState<string | null>(null);
  const [routeActionError, setRouteActionError] = useState<string | null>(null);
  const [manualDraftByRoute, setManualDraftByRoute] = useState<Record<string, string>>({});
  const [addingManualRouteId, setAddingManualRouteId] = useState<string | null>(null);
  const disabledRef = useRef(disabled);
  disabledRef.current = disabled;
  const fetchRevisionRef = useRef(0);

  useEffect(() => {
    if (disabled) setFetchingAccountId(null);
    return () => {
      // An in-flight catalog read must not write after this editor is blocked or closed.
      fetchRevisionRef.current += 1;
    };
  }, [disabled]);

  const onRoutesChange = (nextRoutes: CodexInstanceApiRoute[]) => {
    if (disabledRef.current) return;
    reportRoutesChange(nextRoutes);
  };

  const providerAccounts = useMemo(
    () => eligibleCodexModelRoutingAccounts(accounts),
    [accounts],
  );

  const providerOptions = useMemo(
    () =>
      providerAccounts.map((account) => {
        const name = getAccountDisplayText?.(account) ||
          resolveCodexAccountDisplayName(account, t("common.apiKeyAccount"));
        const catalogCount = account.api_model_catalog?.length ?? 0;
        const count = catalogCount > 0
          ? t("codex.api.modelCatalog.count", { count: catalogCount })
          : t("common.noData");
        return {
          value: account.id,
          label: `${name} · ${count}`,
          badge: <CodexAccountPlanBadge account={account as CodexAccount} />,
        };
      }),
    [getAccountDisplayText, providerAccounts, t],
  );

  const addManualModels = (routeId: string) => {
    if (disabledRef.current) return;
    const draft = (manualDraftByRoute[routeId] ?? "")
      .split(/[\n,，\s]+/)
      .map((item) => item.trim())
      .filter(Boolean);
    if (draft.length === 0) return;
    onRoutesChange(
      routes.map((item) => {
        if (item.id !== routeId) return item;
        const seen = new Set(
          (item.extraModels ?? []).map((model) => model.toLowerCase()),
        );
        const extraModels = [...(item.extraModels ?? [])];
        const selectedModels = item.selectedModels
          ? [...item.selectedModels]
          : undefined;
        const selectedSeen = new Set(
          selectedModels?.map((model) => model.toLowerCase()) ?? [],
        );
        for (const model of draft) {
          const normalized = model.toLowerCase();
          if (seen.add(normalized)) extraModels.push(model);
          if (selectedModels && selectedSeen.add(normalized)) {
            selectedModels.push(model);
          }
        }
        return { ...item, extraModels, selectedModels };
      }),
    );
    setManualDraftByRoute((current) => ({ ...current, [routeId]: "" }));
    setRouteActionError(null);
  };

  const removeManualModel = (routeId: string, modelToRemove: string) => {
    onRoutesChange(
      routes.map((item) => {
        if (item.id !== routeId) return item;
        const extraModels = (item.extraModels ?? []).filter(
          (model) => model.toLowerCase() !== modelToRemove.toLowerCase(),
        );
        const selectedModels = item.selectedModels?.filter(
          (model) => model.toLowerCase() !== modelToRemove.toLowerCase(),
        );
        return { ...item, extraModels, selectedModels };
      }),
    );
  };

  const fetchAccountCatalog = async (account: CodexModelRoutingAccount) => {
    if (disabledRef.current || fetchingAccountId) return;
    const apiKey = account.openai_api_key?.trim();
    const baseUrl = account.api_base_url?.trim();
    if (!apiKey || !baseUrl) {
      setRouteActionError(
        t("instances.form.modelRouting.fetchCredentialsRequired"),
      );
      return;
    }
    setFetchingAccountId(account.id);
    setRouteActionError(null);
    const requestRevision = ++fetchRevisionRef.current;
    const isCurrentRequest = () =>
      !disabledRef.current && fetchRevisionRef.current === requestRevision;
    try {
      const result = await listModelProviderModels({
        baseUrl, apiKey,
        wireApi: account.api_wire_api ?? undefined,
        authScheme: account.api_auth_scheme ?? undefined,
      });
      if (!isCurrentRequest()) return;
      const models = Array.from(
        new Set(
          result.models
            .map((model) => model.id.trim())
            .filter(Boolean),
        ),
      );
      if (models.length === 0) {
        setRouteActionError(
          t("instances.form.modelRouting.fetchEmpty"),
        );
        return;
      }
      await updateCodexApiKeyCredentials(
        account.id,
        apiKey,
        baseUrl,
        (account.api_provider_mode as CodexApiProviderMode | undefined) ??
          "custom",
        account.api_provider_id ?? undefined,
        account.api_provider_name ?? undefined,
        models,
        undefined,
        undefined,
        undefined,
        (account.api_wire_api as CodexProviderWireApi | undefined) ?? undefined,
      );
      if (!isCurrentRequest()) return;
      await onAccountsRefresh?.();
    } catch (error) {
      if (!isCurrentRequest()) return;
      setRouteActionError(
        t("codex.api.modelCatalog.fetchFailed", {
          error: String(error).replace(/^Error:\s*/, ""),
        }),
      );
    } finally {
      if (isCurrentRequest()) setFetchingAccountId(null);
    }
  };

  const [searchQueryByRoute, setSearchQueryByRoute] = useState<Record<string, string>>({});

  const toggleModelSelection = (routeId: string, modelToToggle: string, allModels: string[]) => {
    onRoutesChange(
      routes.map((item) => {
        if (item.id !== routeId) return item;
        const currentSelected = item.selectedModels ?? allModels;
        const isSelected = currentSelected.some(
          (m) => m.toLowerCase() === modelToToggle.toLowerCase(),
        );
        const nextSelected = isSelected
          ? currentSelected.filter(
              (m) => m.toLowerCase() !== modelToToggle.toLowerCase(),
            )
          : [...currentSelected, modelToToggle];
        return {
          ...item,
          selectedModels:
            nextSelected.length === allModels.length ? undefined : nextSelected,
        };
      }),
    );
  };

  const selectAllModels = (routeId: string) => {
    onRoutesChange(
      routes.map((item) =>
        item.id === routeId ? { ...item, selectedModels: undefined } : item,
      ),
    );
  };

  const clearAllModels = (routeId: string) => {
    onRoutesChange(
      routes.map((item) =>
        item.id === routeId ? { ...item, selectedModels: [] } : item,
      ),
    );
  };

  if (providerAccounts.length === 0) {
    return (
      <div className="codex-model-routing-empty-accounts">
        <p>
          {t("instances.form.modelRouting.noProviderAccounts")}
        </p>
      </div>
    );
  }

  return (
    <div className="codex-model-routing-editor">
      <div className="codex-model-routing-channels">
        {routes.map((route) => {
          const provider = providerAccounts.find(
            (account) => account.id === route.providerAccountId,
          );
          const models = collectRouteUpstreamModels(route, provider);
          const showManual = addingManualRouteId === route.id;
          const extraSet = new Set(
            (route.extraModels ?? []).map((m) => m.toLowerCase()),
          );
          const currentSelected = route.selectedModels ?? models;
          const selectedSet = new Set(
            currentSelected.map((m) => m.toLowerCase()),
          );
          const query = (searchQueryByRoute[route.id] ?? "").trim().toLowerCase();
          const filteredModels = query
            ? models.filter((m) => m.toLowerCase().includes(query))
            : models;

          return (
            <div className="codex-model-routing-card" key={route.id}>
              <div className="codex-model-routing-card__header">
                <div className="codex-model-routing-card__provider">
                  <SingleSelectDropdown
                    disabled={disabled}
                    value={route.providerAccountId}
                    onChange={(providerAccountId) =>
                      onRoutesChange(
                        routes.map((item) => {
                          if (item.id !== route.id) return item;
                          const nextProvider =
                            providerAccounts.find(
                              (account) => account.id === providerAccountId,
                            ) ?? null;
                          const nextLabel = nextProvider
                            ? shortCodexRouteAccountLabel(
                                nextProvider,
                                getAccountDisplayText?.(nextProvider) ||
                                  nextProvider.email,
                              )
                            : "";
                          const nextNamespace = suggestCodexRouteNamespace(
                            nextProvider,
                            nextLabel,
                          );
                          return {
                            ...item,
                            providerAccountId,
                            namespace: nextNamespace || item.namespace,
                            selectedModels: undefined,
                          };
                        }),
                      )
                    }
                    options={providerOptions}
                    placeholder={t("instances.form.modelRouting.provider")}
                    ariaLabel={t("instances.form.modelRouting.provider")}
                  />
                </div>
                <div className="codex-model-routing-card__namespace-wrap">
                  <input
                    className="codex-model-routing-card__namespace-input"
                    disabled={disabled}
                    value={route.namespace}
                    onChange={(event) => {
                      const namespace = event.target.value
                        .toLowerCase()
                        .replace(/[^a-z0-9_-]/g, "");
                      onRoutesChange(
                        routes.map((item) =>
                          item.id === route.id ? { ...item, namespace } : item,
                        ),
                      );
                    }}
                    placeholder={t("instances.form.modelRouting.namespacePlaceholder")}
                    maxLength={32}
                  />
                  <span className="codex-model-routing-card__namespace-suffix">/</span>
                </div>
                <button
                  type="button"
                  className="codex-model-routing-card__delete"
                  disabled={disabled}
                  onClick={() =>
                    onRoutesChange(routes.filter((item) => item.id !== route.id))
                  }
                  title={t("instances.form.modelRouting.deleteRoute")}
                >
                  <Trash2 size={14} />
                </button>
              </div>

              <div className="codex-model-routing-card__models-section">
                <div className="codex-model-routing-card__models-bar">
                  <span className="codex-model-routing-card__models-label">
                    {t("instances.form.modelRouting.loadedModels")}
                    <span className="codex-model-routing-summary__count-badge" title={t("instances.form.modelRouting.enabledTotal")}>
                      {route.selectedModels ? `${route.selectedModels.length}/${models.length}` : models.length}
                    </span>
                  </span>
                  <div className="codex-model-routing-card__models-actions">
                    {models.length > 5 && (
                      <div className="codex-model-routing-card__filter-wrap">
                        <input
                          type="text"
                          className="codex-model-routing-card__filter-input"
                          value={searchQueryByRoute[route.id] ?? ""}
                          onChange={(e) =>
                            setSearchQueryByRoute((prev) => ({
                              ...prev,
                              [route.id]: e.target.value,
                            }))
                          }
                          placeholder={t("common.shared.filterLabel")}
                        />
                      </div>
                    )}
                    {models.length > 0 && (
                      <>
                        <button
                          type="button"
                          className="codex-model-routing-card__action-btn"
                          disabled={disabled}
                          onClick={() => selectAllModels(route.id)}
                          title={t("common.selectAll")}
                        >
                          {t("common.selectAll", "全选")}
                        </button>
                        <button
                          type="button"
                          className="codex-model-routing-card__action-btn"
                          disabled={disabled}
                          onClick={() => clearAllModels(route.id)}
                          title={t("common.clearAll")}
                        >
                          {t("common.clearAll")}
                        </button>
                      </>
                    )}
                    <button
                      type="button"
                      className="codex-model-routing-card__action-btn"
                      onClick={() => {
                        if (provider) void fetchAccountCatalog(provider);
                      }}
                      disabled={disabled || !provider || fetchingAccountId !== null}
                    >
                      <RefreshCw
                        size={12}
                        className={
                          fetchingAccountId === provider?.id
                            ? "loading-spinner"
                            : undefined
                        }
                      />
                      {fetchingAccountId === provider?.id
                        ? t("common.loading", "获取中...")
                        : t("instances.form.modelRouting.fetchModels")}
                    </button>
                    {!showManual && (
                      <button
                        type="button"
                        className="codex-model-routing-card__action-btn"
                        disabled={disabled}
                        onClick={() => setAddingManualRouteId(route.id)}
                      >
                        <Plus size={12} />
                        {t("codex.experimentalModelCatalog.models.add")}
                      </button>
                    )}
                  </div>
                </div>

                {showManual && (
                  <div className="codex-model-routing-card__manual-input-row">
                    <input
                      className="codex-model-routing-card__manual-input"
                      disabled={disabled}
                      value={manualDraftByRoute[route.id] ?? ""}
                      autoFocus
                      onChange={(event) =>
                        setManualDraftByRoute((current) => ({
                          ...current,
                          [route.id]: event.target.value,
                        }))
                      }
                      onKeyDown={(event) => {
                        if (event.key === "Enter") {
                          event.preventDefault();
                          addManualModels(route.id);
                          setAddingManualRouteId(null);
                        }
                        if (event.key === "Escape") {
                          setAddingManualRouteId(null);
                        }
                      }}
                      placeholder={t("instances.form.modelRouting.manualPlaceholder")}
                    />
                    <button
                      type="button"
                      className="btn btn-primary btn-xs"
                      disabled={disabled}
                      onClick={() => {
                        addManualModels(route.id);
                        setAddingManualRouteId(null);
                      }}
                    >
                      {t("common.add", "添加")}
                    </button>
                    <button
                      type="button"
                      className="btn btn-secondary btn-xs"
                      onClick={() => setAddingManualRouteId(null)}
                    >
                      {t("common.cancel", "取消")}
                    </button>
                  </div>
                )}

                {models.length === 0 ? (
                  <p className="codex-model-routing-card__empty-models">
                    {t("instances.form.modelRouting.noCatalog")}
                  </p>
                ) : (
                  <div className="codex-model-routing-card__pills">
                    {filteredModels.map((model) => {
                      const isExtra = extraSet.has(model.toLowerCase());
                      const isSelected = selectedSet.has(model.toLowerCase());
                      const formatted = route.namespace
                        ? `${route.namespace}/${model}`
                        : model;
                      return (
                        <span
                          className={`codex-model-routing-card__pill${
                            isSelected ? " is-selected" : ""
                          }`}
                          aria-disabled={disabled}
                          key={model}
                        >
                          <button
                            type="button"
                            className="codex-model-routing-card__pill-toggle"
                            disabled={disabled}
                            aria-pressed={isSelected}
                            onClick={() => toggleModelSelection(route.id, model, models)}
                            title={`${isSelected ? t("instances.form.modelRouting.deselectModel") : t("instances.form.modelRouting.selectModel")} · ${formatted}`}
                          >
                            <span className="codex-model-routing-card__pill-checkbox" aria-hidden="true">
                              {isSelected ? "✓" : ""}
                            </span>
                            <span className="codex-model-routing-card__pill-name">{formatted}</span>
                          </button>
                          {isExtra && (
                            <button
                              type="button"
                              className="codex-model-routing-card__pill-remove"
                              disabled={disabled}
                              onClick={() => removeManualModel(route.id, model)}
                              aria-label={`${t("common.delete")} · ${formatted}`}
                              title={t("common.delete", "删除")}
                            >
                              <X size={10} />
                            </button>
                          )}
                        </span>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          );
        })}
      </div>

      <button
        type="button"
        className="btn btn-outline btn-sm codex-model-routing-modal__add-channel-btn"
        disabled={disabled}
        onClick={() => {
          const used = new Set(routes.map((route) => route.providerAccountId));
          const nextAccount =
            providerAccounts.find((account) => !used.has(account.id)) ??
            providerAccounts[0];
          const label = nextAccount
            ? shortCodexRouteAccountLabel(
                nextAccount,
                getAccountDisplayText?.(nextAccount) || nextAccount.email,
              )
            : "";
          onRoutesChange([
            ...routes,
            createCodexModelRoute(nextAccount ?? null, label),
          ]);
        }}
      >
        <Plus size={14} />
        {t("instances.form.modelRouting.addRoute")}
      </button>

      {routeActionError && (
        <p className="form-hint warning">{routeActionError}</p>
      )}
    </div>
  );
}


async function confirmRoutingToggle(
  nextEnabled: boolean,
  t: TFunction,
): Promise<boolean> {
  const title = nextEnabled
    ? t("instances.form.modelRouting.confirmEnableTitle", "开启第三方 API 路由？")
    : t("instances.form.modelRouting.confirmDisableTitle", "关闭第三方 API 路由？");
  const message = nextEnabled
    ? t(
        "instances.form.modelRouting.confirmEnableMessage",
        "开启后，Codex 的模型请求将通过 Cockpit Tools 本地服务分流。服务未运行时，官方订阅和第三方模型都可能无法使用。\n\n确认开启吗？",
      )
    : t(
        "instances.form.modelRouting.confirmDisableMessage",
        "关闭后将停止本地网关并恢复为 100% 官方原生直连，所有第三方模型将不可用。\n\n确认关闭吗？",
      );
  const okLabel = nextEnabled
    ? t("instances.form.modelRouting.confirmEnableAction", "确认开启")
    : t("instances.form.modelRouting.confirmDisableAction", "确认关闭");
  const cancelLabel = t("common.cancel", "取消");

  let confirmed: boolean;
  try {
    confirmed = await confirmDialog(message, {
      title,
      okLabel,
      cancelLabel,
      kind: nextEnabled ? "info" : "warning",
    });
  } catch {
    confirmed = window.confirm(message);
  }
  return confirmed;
}

export function CodexModelRoutingModal({
  open,
  disabled = false,
  errorMessage,
  enabled = true,
  onEnabledChange,
  routes,
  accounts,
  onClose,
  onRoutesChange,
  onAccountsRefresh,
  getAccountDisplayText,
}: CodexModelRoutingModalProps) {
  const { t } = useTranslation();
  const [draftRoutes, setDraftRoutes] = useState<CodexInstanceApiRoute[]>([]);
  const currentStateRef = useRef({ disabled, open, enabled, onEnabledChange });
  currentStateRef.current = { disabled, open, enabled, onEnabledChange };
  const sourceRoutesKey = JSON.stringify(routes);

  const handleModalToggle = async (nextEnabled: boolean) => {
    if (disabled || !onEnabledChange || nextEnabled === enabled) return;
    const confirmed = await confirmRoutingToggle(nextEnabled, t);
    const current = currentStateRef.current;
    if (!confirmed || current.disabled || !current.open || nextEnabled === current.enabled) return;
    current.onEnabledChange?.(nextEnabled);
  };

  useEffect(() => {
    if (!open) return;
    setDraftRoutes(
      routes.map((r) => ({
        ...r,
        extraModels: r.extraModels ? [...r.extraModels] : [],
      })),
    );
  }, [open, sourceRoutesKey]);

  const dialog = useRef<HTMLDivElement>(null);
  useEscCloseTopmost(open, onClose, dialog);
  useModalFocusTrap(dialog, open);

  const handleApply = useCallback(() => {
    if (currentStateRef.current.disabled || !currentStateRef.current.open) return;
    onRoutesChange(draftRoutes);
    onClose();
  }, [draftRoutes, onClose, onRoutesChange]);

  if (!open) return null;

  return createPortal(
    <div className="modal-overlay codex-model-routing-overlay">
      <div
        ref={dialog}
        className="modal codex-model-routing-modal"
        role="dialog"
        aria-modal="true"
        aria-label={t("instances.form.modelRouting.title")}
        tabIndex={-1}
      >
        <div className="modal-header">
          <div>
            <h2>{t("instances.form.modelRouting.title")}</h2>
            <p>
              {t("instances.form.modelRouting.modalDescription")}
            </p>
          </div>
          <div className="codex-model-routing-modal__header-actions">
            {onEnabledChange && (
              <div className="codex-model-routing-modal__switch-wrap">
                <span className="codex-model-routing-modal__switch-label">
                  {enabled ? t("common.enabled", "已开启") : t("common.disabled", "已关闭")}
                </span>
                <label
                  className="codex-model-routing__switch"
                  title={enabled ? t("common.disable") : t("common.enable")}
                  onClick={(e) => {
                    e.preventDefault();
                    void handleModalToggle(!enabled);
                  }}
                >
                  <input
                    type="checkbox"
                    disabled={disabled}
                    checked={enabled}
                    onChange={() => {}}
                  />
                  <span className="codex-model-routing__switch-track" aria-hidden="true" />
                </label>
              </div>
            )}
            <button
              type="button"
              className="modal-close"
              onClick={onClose}
              aria-label={t("common.close", "关闭")}
            >
              <X size={16} />
            </button>
          </div>
        </div>

        <div className="modal-body">
          <ModalErrorMessage message={errorMessage} />
          <div className="codex-model-routing-modal__tip">
            <Info size={16} className="codex-model-routing-modal__tip-icon" />
            <span>
              {t(
                "instances.form.modelRouting.modalTip",
                "开启后，官方订阅和第三方模型都会经过本地分流服务。请保持 Cockpit Tools 后台运行；服务异常时会自动恢复，连续失败则回退官方配置。",
              )}
            </span>
          </div>

          <CodexModelRoutingEditor
            disabled={disabled}
            routes={draftRoutes}
            accounts={accounts}
            onRoutesChange={setDraftRoutes}
            onAccountsRefresh={onAccountsRefresh}
            getAccountDisplayText={getAccountDisplayText}
          />
        </div>

        <div className="modal-footer">
          <button type="button" className="btn btn-secondary" onClick={onClose}>
            {t("common.cancel", "取消")}
          </button>
          <button type="button" className="btn btn-primary" disabled={disabled} onClick={handleApply}>
            {t("common.save", "保存")}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}

export function CodexModelRoutingSummary({
  disabled = false,
  routes,
  accounts,
  onRoutesChange,
  onAccountsRefresh,
  getAccountDisplayText,
}: {
  disabled?: boolean;
  routes: CodexInstanceApiRoute[];
  accounts: CodexModelRoutingAccount[];
  onRoutesChange: (routes: CodexInstanceApiRoute[]) => void;
  onAccountsRefresh?: () => Promise<void> | void;
  getAccountDisplayText?: (account: CodexModelRoutingAccount) => string;
}) {
  const { t } = useTranslation();
  const [modalOpen, setModalOpen] = useState(false);
  const providerAccounts = useMemo(
    () => eligibleCodexModelRoutingAccounts(accounts),
    [accounts],
  );

  return (
    <>
      <div className="codex-model-routing-summary">
        <div className="codex-model-routing-summary__header">
          <span className="codex-model-routing-summary__title">
            {t("instances.form.modelRouting.channelsSummary")}
            <span className="codex-model-routing-summary__count-badge">
              {routes.length}
            </span>
          </span>
          <button
            type="button"
            className="codex-model-routing-summary__manage-btn"
            disabled={disabled}
            onClick={() => setModalOpen(true)}
          >
            <SlidersHorizontal size={13} />
            {t("instances.form.modelRouting.manageChannels")}
          </button>
        </div>

        {routes.length === 0 ? (
          <div className="codex-model-routing-summary__empty">
            <span>{t("instances.form.modelRouting.noChannels")}</span>
            <button
              type="button"
              className="btn btn-outline btn-xs"
              disabled={disabled}
              onClick={() => {
                if (disabled) return;
                if (providerAccounts.length > 0) {
                  const acc = providerAccounts[0];
                  const label = shortCodexRouteAccountLabel(
                    acc,
                    getAccountDisplayText?.(acc) || acc.email,
                  );
                  onRoutesChange([createCodexModelRoute(acc, label)]);
                }
                setModalOpen(true);
              }}
            >
              <Plus size={11} />
              {t("instances.form.modelRouting.addRoute")}
            </button>
          </div>
        ) : (
          <div className="codex-model-routing-summary__list">
            {routes.map((route) => {
              const provider = providerAccounts.find(
                (account) => account.id === route.providerAccountId,
              );
              const accountName = provider ? getAccountDisplayText?.(provider) ||
                resolveCodexAccountDisplayName(provider, t("common.apiKeyAccount")) : "";
              const modelsCount = collectRouteUpstreamModels(route, provider).length;
              return (
                <button
                  type="button"
                  className="codex-model-routing-summary__row"
                  key={route.id}
                  disabled={disabled}
                  onClick={() => setModalOpen(true)}
                  title={t("common.edit")}
                >
                  <span className="codex-model-routing-summary__row-left">
                    <code className="codex-model-routing-summary__namespace" title={route.namespace}>
                      {route.namespace ? `${route.namespace}/` : "—"}
                    </code>
                    <span className="codex-model-routing-summary__account-name" title={accountName}>
                      {accountName || t("instances.form.modelRouting.unnamedAccount")}
                    </span>
                    {provider && <CodexAccountPlanBadge account={provider as CodexAccount} />}
                  </span>
                  <span className="codex-model-routing-summary__row-right">
                    <span className="codex-model-routing-summary__models-count">
                      {t("codex.api.modelCatalog.count", { count: modelsCount })}
                    </span>
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>

      <CodexModelRoutingModal
        open={modalOpen}
        disabled={disabled}
        enabled={true}
        routes={routes}
        accounts={accounts}
        onClose={() => setModalOpen(false)}
        onRoutesChange={onRoutesChange}
        onAccountsRefresh={onAccountsRefresh}
        getAccountDisplayText={getAccountDisplayText}
      />
    </>
  );
}

export function CodexModelRoutingFields({
  disabled = false,
  errorMessage,
  enabled,
  routes,
  accounts,
  hint,
  variant = "card",
  mode = "summary",
  onEnabledChange,
  onRoutesChange,
  onAccountsRefresh,
  getAccountDisplayText,
}: CodexModelRoutingFieldsProps) {
  const { t } = useTranslation();
  const [modalOpen, setModalOpen] = useState(false);

  const providerAccounts = useMemo(
    () => eligibleCodexModelRoutingAccounts(accounts),
    [accounts],
  );

  const totalModelsCount = useMemo(() => {
    let count = 0;
    for (const route of routes) {
      const provider = providerAccounts.find(
        (acc) => acc.id === route.providerAccountId,
      );
      count += collectRouteUpstreamModels(route, provider).length;
    }
    return count;
  }, [providerAccounts, routes]);
  const currentStateRef = useRef({
    disabled, enabled, routes, providerAccounts, onEnabledChange, onRoutesChange,
  });
  currentStateRef.current = {
    disabled, enabled, routes, providerAccounts, onEnabledChange, onRoutesChange,
  };

  const enableWithDefaultRoute = (nextEnabled: boolean) => {
    const current = currentStateRef.current;
    if (current.disabled) return;
    current.onEnabledChange(nextEnabled);
    if (nextEnabled && current.routes.length === 0) {
      current.onRoutesChange([createCodexModelRoute(current.providerAccounts[0] ?? null)]);
    }
  };

  const handleToggle = async (nextEnabled: boolean) => {
    if (disabled || nextEnabled === enabled) return;
    const confirmed = await confirmRoutingToggle(nextEnabled, t);
    if (!confirmed || currentStateRef.current.disabled || nextEnabled === currentStateRef.current.enabled) return;
    enableWithDefaultRoute(nextEnabled);
  };

  const switchControl = (
    <label
      className="codex-model-routing__switch"
      title={enabled ? t("common.disable") : t("common.enable")}
      onClick={(event) => {
        event.preventDefault();
        void handleToggle(!enabled);
      }}
    >
      <input
        id="codex-model-routing-enabled"
        type="checkbox"
        disabled={disabled}
        checked={enabled}
        onChange={() => {}}
        aria-checked={enabled}
      />
      <span className="codex-model-routing__switch-track" aria-hidden="true" />
    </label>
  );

  if (variant === "row") {
    return (
      <>
        <section className="codex-launch-preview-tool-row codex-model-routing-row">
          <div className="codex-launch-preview-tool-icon">
            <GitBranch size={16} />
          </div>
          <div className="codex-launch-preview-tool-copy">
            <div className="codex-model-routing-row__title-row">
              <h3>{t("instances.form.modelRouting.title")}</h3>
              {switchControl}
            </div>
            <p>
              {t(
                "instances.form.modelRouting.rowSummary",
                "普通模型使用当前订阅；带前缀模型（如 cpa/gpt-5.6-sol）转发到第三方 API。两者都依赖本地分流服务。",
              )}
            </p>
            <div className="codex-launch-preview-tool-meta">
              <span className={enabled ? "is-enabled" : ""}>
                {enabled
                  ? t("common.enabled", "已启用")
                  : t("common.disabled", "未启用")}
              </span>
              {enabled && routes.length > 0 && (
                <>
                  <span>
                    {t("instances.form.modelRouting.routesCount", {
                      count: routes.length,
                    })}
                  </span>
                  {totalModelsCount > 0 && (
                    <span>
                      {t("codex.api.modelCatalog.count", {
                        count: totalModelsCount,
                      })}
                    </span>
                  )}
                </>
              )}
            </div>
          </div>
          <button
            type="button"
            className="btn btn-outline btn-sm codex-launch-preview-tool-action"
            disabled={disabled}
            onClick={() => {
              if (disabled) return;
              if (!enabled) {
                enableWithDefaultRoute(false);
              }
              setModalOpen(true);
            }}
          >
            {enabled
              ? t("instances.form.modelRouting.manageAction")
              : t("instances.form.modelRouting.manageChannels")}
          </button>
        </section>

        <CodexModelRoutingModal
          open={modalOpen}
          disabled={disabled}
          errorMessage={errorMessage}
          enabled={enabled}
          routes={routes}
          accounts={accounts}
          onClose={() => setModalOpen(false)}
          onEnabledChange={onEnabledChange}
          onRoutesChange={onRoutesChange}
          onAccountsRefresh={onAccountsRefresh}
          getAccountDisplayText={getAccountDisplayText}
        />
      </>
    );
  }

  return (
    <div className="codex-model-routing">
      <div className="codex-model-routing__header">
        <div>
          <label htmlFor="codex-model-routing-enabled">
            {t("instances.form.modelRouting.title")}
          </label>
          <p className="form-hint">
            {t(
              "instances.form.modelRouting.summary",
              "普通模型使用当前订阅；带前缀模型（如 cpa/gpt-5.6-sol）转发到第三方 API。两者都依赖本地分流服务。",
            )}
          </p>
        </div>
        {switchControl}
      </div>
      {hint && <p className="form-hint">{hint}</p>}
      {enabled && (
        mode === "inline" ? (
          <CodexModelRoutingEditor
            disabled={disabled}
            routes={routes}
            accounts={accounts}
            onRoutesChange={onRoutesChange}
            onAccountsRefresh={onAccountsRefresh}
            getAccountDisplayText={getAccountDisplayText}
          />
        ) : (
          <CodexModelRoutingSummary
            disabled={disabled}
            routes={routes}
            accounts={accounts}
            onRoutesChange={onRoutesChange}
            onAccountsRefresh={onAccountsRefresh}
            getAccountDisplayText={getAccountDisplayText}
          />
        )
      )}
    </div>
  );
}
