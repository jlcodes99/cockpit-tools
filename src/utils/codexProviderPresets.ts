import defaultModels from "./codexProviderDefaultModels.json";
import opencodeGoCatalog from "./opencodeGoCatalog.json";
export { opencodeGoCatalog };

export interface CodexApiProviderPreset {
  id: string;
  name: string;
  baseUrls: string[];
  modelCatalog?: string[];
  /**
   * Models from `modelCatalog` that accept image input. Models that are left out
   * fall back to the provider-level default, so a preset can describe a catalog
   * that mixes vision-capable and text-only models.
   */
  visionModelCatalog?: string[];
  website?: string;
  apiKeyUrl?: string;
  isOfficial?: boolean;
  isPartner?: boolean;
  isService?: boolean;
}

export const CODEX_API_PROVIDER_CUSTOM_ID = "custom";
export const COCKPIT_API_PROVIDER_ID = "cockpit_api";
export const COCKPIT_API_PROVIDER_NAME = "Cockpit Api";
export const COCKPIT_API_BASE_URL = "https://chongcodex.cn/v1";
export const DEEPSEEK_API_PROVIDER_ID = "deepseek";
export const DEEPSEEK_API_BASE_URL = "https://api.deepseek.com";
export const DEEPSEEK_CODEX_MODEL_CATALOG = [
  "deepseek-flash",
  "deepseek-v4-pro",
] as const;
/**
 * DeepSeek's image-capable models. `deepseek-v4-flash` 与官方新名 `deepseek-flash`
 * 都由 V4.1 Flash 承接并支持识图，Pro 仍为纯文本。用户可在模型列表里逐条开关。
 */
export const DEEPSEEK_CODEX_VISION_MODEL_CATALOG = [
  "deepseek-flash",
  "deepseek-v4-flash",
  "deepseek-v4-flash-vision-exp",
] as const;
export const OPENCODE_GO_API_PROVIDER_ID = "opencode_go";
export const OPENCODE_GO_API_BASE_URL = opencodeGoCatalog.baseUrls[0];
export const OLLAMA_LOCAL_API_PROVIDER_ID = "ollama_local";
const OLLAMA_LOCAL_BASE_URLS = ["http://127.0.0.1:11434/v1", "http://localhost:11434/v1", "http://[::1]:11434/v1"];
export const OLLAMA_CLOUD_API_PROVIDER_ID = "ollama_cloud";
export const MINIMAX_API_PROVIDER_ID = "minimax";
export const MINIMAX_EN_API_PROVIDER_ID = "minimax_en";
export const MINIMAX_CODEX_MODEL_CATALOG = [
  "MiniMax-M3",
  "MiniMax-M3.1-Flash",
  "MiniMax-M4",
  "MiniMax-M2.7",
] as const;
/** MiniMax models whose published input modalities include images. */
export const MINIMAX_CODEX_VISION_MODEL_CATALOG = ["MiniMax-M3", "MiniMax-M3.1-Flash", "MiniMax-M4"] as const;
/** OpenCode Go models exposed through its OpenAI-compatible chat completions API. */
export const OPENCODE_GO_CODEX_MODEL_CATALOG = [...opencodeGoCatalog.legacyModels, opencodeGoCatalog.imageModel];

const COCKPIT_API_HIDDEN_BASE_URLS = [COCKPIT_API_BASE_URL] as const;

export const CODEX_API_PROVIDER_PRESETS: readonly CodexApiProviderPreset[] = [
  {
    id: "openai_official",
    name: "OpenAI Official",
    baseUrls: ["https://api.openai.com/v1"],
    website: "https://chatgpt.com/codex",
    apiKeyUrl: "https://platform.openai.com/api-keys",
    isOfficial: true,
  },
  {
    id: "azure_openai",
    name: "Azure OpenAI",
    baseUrls: ["https://YOUR_RESOURCE_NAME.openai.azure.com/openai"],
    website:
      "https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/codex",
    isOfficial: true,
  },
  {
    id: OLLAMA_LOCAL_API_PROVIDER_ID,
    name: "Ollama",
    baseUrls: OLLAMA_LOCAL_BASE_URLS,
    website: "https://docs.ollama.com/api/openai-compatibility",
  },
  {
    id: OLLAMA_CLOUD_API_PROVIDER_ID,
    name: "Ollama Cloud",
    baseUrls: ["https://ollama.com/v1"],
    website: "https://docs.ollama.com/cloud",
    apiKeyUrl: "https://ollama.com/settings/keys",
  },
  {
    id: DEEPSEEK_API_PROVIDER_ID,
    name: "DeepSeek",
    baseUrls: [DEEPSEEK_API_BASE_URL, `${DEEPSEEK_API_BASE_URL}/v1`],
    modelCatalog: [...DEEPSEEK_CODEX_MODEL_CATALOG],
    visionModelCatalog: [...DEEPSEEK_CODEX_VISION_MODEL_CATALOG],
    website: "https://platform.deepseek.com/",
    apiKeyUrl: "https://platform.deepseek.com/api_keys",
  },
  {
    id: "packycode",
    name: "PackyCode",
    baseUrls: [
      "https://www.packyapi.com/v1",
      "https://api-slb.packyapi.com/v1",
    ],
    website: "https://www.packyapi.com",
    apiKeyUrl: "https://www.packyapi.com/register?aff=cc-switch",
    isPartner: true,
  },
  {
    id: "cubence",
    name: "Cubence",
    baseUrls: [
      "https://api.cubence.com/v1",
      "https://api-cf.cubence.com/v1",
      "https://api-dmit.cubence.com/v1",
      "https://api-bwg.cubence.com/v1",
    ],
    website: "https://cubence.com",
    apiKeyUrl: "https://cubence.com/signup?code=CCSWITCH&source=ccs",
    isPartner: true,
  },
  {
    id: "aigocode",
    name: "AIGoCode",
    baseUrls: ["https://api.aigocode.com"],
    website: "https://aigocode.com",
    apiKeyUrl: "https://aigocode.com/invite/CC-SWITCH",
    isPartner: true,
  },
  {
    id: "rightcode",
    name: "RightCode",
    baseUrls: ["https://right.codes/codex/v1"],
    website: "https://www.right.codes",
    apiKeyUrl: "https://www.right.codes/register?aff=CCSWITCH",
    isPartner: true,
  },
  {
    id: "sssaicode",
    name: "SSSAiCode",
    baseUrls: [
      "https://node-hk.sssaicode.com/api/v1",
      "https://claude2.sssaicode.com/api/v1",
      "https://anti.sssaicode.com/api/v1",
    ],
    website: "https://www.sssaicode.com",
    apiKeyUrl: "https://www.sssaicode.com/register?ref=DCP0SM",
    isPartner: true,
  },
  {
    id: "micu",
    name: "Micu",
    baseUrls: ["https://www.openclaudecode.cn/v1"],
    website: "https://www.openclaudecode.cn",
    apiKeyUrl: "https://www.openclaudecode.cn/register?aff=aOYQ",
    isPartner: true,
  },
  {
    id: "x_code_api",
    name: "X-Code API",
    baseUrls: ["https://x-code.cc/v1"],
    website: "https://x-code.cc",
    apiKeyUrl: "https://x-code.cc",
    isPartner: true,
  },
  {
    id: "ctok_ai",
    name: "CTok.ai",
    baseUrls: ["https://api.ctok.ai/v1"],
    website: "https://ctok.ai",
    apiKeyUrl: "https://ctok.ai",
    isPartner: true,
  },
  {
    id: "aihubmix",
    name: "AiHubMix",
    baseUrls: ["https://aihubmix.com/v1", "https://api.aihubmix.com/v1"],
    website: "https://aihubmix.com",
  },
  {
    id: "dmxapi",
    name: "DMXAPI",
    baseUrls: ["https://www.dmxapi.cn/v1"],
    website: "https://www.dmxapi.cn",
    isPartner: true,
  },
  {
    id: "compshare",
    name: "优云智算",
    baseUrls: ["https://api.modelverse.cn/v1"],
    website: "https://www.compshare.cn",
    apiKeyUrl:
      "https://www.compshare.cn/coding-plan?ytag=GPU_YY_YX_git_cc-switch",
    isPartner: true,
  },
  {
    id: "openrouter",
    name: "OpenRouter",
    baseUrls: ["https://openrouter.ai/api/v1"],
    modelCatalog: ["openai/gpt-5.6-luna-pro"],
    website: "https://openrouter.ai/",
    apiKeyUrl: "https://openrouter.ai/keys",
  },
  {
    id: OPENCODE_GO_API_PROVIDER_ID,
    name: "OpenCode Go",
    baseUrls: [...opencodeGoCatalog.baseUrls],
    modelCatalog: [...OPENCODE_GO_CODEX_MODEL_CATALOG],
    visionModelCatalog: [opencodeGoCatalog.imageModel],
    website: "https://opencode.ai/",
    apiKeyUrl: "https://opencode.ai/auth",
  },
  {
    id: "requesty",
    name: "Requesty",
    baseUrls: ["https://router.requesty.ai/v1"],
    modelCatalog: ["openai/gpt-6.1-terra", "openai/gpt-5.4"],
    website: "https://www.requesty.ai/",
    apiKeyUrl: "https://app.requesty.ai/api-keys",
  },
  {
    id: "teamorouter",
    name: "TeamoRouter",
    baseUrls: ["https://api.teamorouter.com/v1"],
    modelCatalog: ["gpt-6.2-astra", "gpt-6.2-sol"],
    website: "https://teamorouter.com/",
    apiKeyUrl: "https://teamorouter.com/dashboard?tab=api-keys",
  },
  {
    id: "aicodemirror",
    name: "AICodeMirror",
    baseUrls: [
      "https://api.aicodemirror.com/api/codex/backend-api/codex",
      "https://api.claudecode.net.cn/api/codex/backend-api/codex",
    ],
    website: "https://www.aicodemirror.com",
    apiKeyUrl: "https://www.aicodemirror.com/register?invitecode=9915W3",
    isPartner: true,
  },
  {
    id: "aicoding",
    name: "AICoding",
    baseUrls: ["https://api.aicoding.sh"],
    website: "https://aicoding.sh",
    apiKeyUrl: "https://aicoding.sh/i/CCSWITCH",
    isPartner: true,
  },
  {
    id: "crazyrouter",
    name: "CrazyRouter",
    baseUrls: ["https://crazyrouter.com/v1"],
    website: "https://www.crazyrouter.com",
    apiKeyUrl: "https://www.crazyrouter.com/register?aff=OZcm&ref=cc-switch",
    isPartner: true,
  },
  {
    id: "moonshot",
    name: "Moonshot",
    baseUrls: ["https://api.moonshot.cn/v1"],
    modelCatalog: ["kimi-k2.6"],
    website: "https://platform.moonshot.cn/",
  },
  {
    id: "siliconflow",
    name: "SiliconFlow",
    baseUrls: ["https://api.siliconflow.cn/v1"],
    website: "https://cloud.siliconflow.cn/",
  },
  {
    id: "siliconflow_en",
    name: "SiliconFlow en",
    baseUrls: ["https://api.siliconflow.com/v1"],
    website: "https://siliconflow.com/",
  },
  {
    id: "zhipu_glm",
    name: "Zhipu GLM",
    baseUrls: ["https://open.bigmodel.cn/api/coding/paas/v4"],
    modelCatalog: ["glm-5.1"],
    website: "https://open.bigmodel.cn",
    apiKeyUrl: "https://www.bigmodel.cn/claude-code?ic=RRVJPB5SII",
  },
  {
    id: "zhipu_glm_en",
    name: "Zhipu GLM en",
    baseUrls: ["https://api.z.ai/api/coding/paas/v4"],
    modelCatalog: ["glm-5.1"],
    website: "https://z.ai",
    apiKeyUrl: "https://z.ai/subscribe?ic=8JVLJQFSKB",
  },
  {
    id: "volcengine_agentplan",
    name: "火山 Agent Plan",
    baseUrls: ["https://ark.cn-beijing.volces.com/api/plan/v3"],
    modelCatalog: defaultModels["https://ark.cn-beijing.volces.com/api/plan/v3"],
    website: "https://ark.volcengine.com/region:cn-beijing/subscription/agent-plan",
  },
  {
    id: "volcengine_codingplan",
    name: "火山 Coding Plan",
    baseUrls: ["https://ark.cn-beijing.volces.com/api/coding/v3"],
    modelCatalog: defaultModels["https://ark.cn-beijing.volces.com/api/coding/v3"],
    website: "https://www.volcengine.com/product/ark",
  },
  {
    id: "byteplus",
    name: "BytePlus",
    baseUrls: ["https://ark.ap-southeast.bytepluses.com/api/coding/v3"],
    website: "https://www.byteplus.com/en/product/ark",
  },
  {
    id: "doubaoseed",
    name: "DouBaoSeed",
    baseUrls: ["https://ark.cn-beijing.volces.com/api/v3"],
    modelCatalog: defaultModels["https://ark.cn-beijing.volces.com/api/v3"],
    website: "https://www.volcengine.com/product/ark",
  },
  {
    id: "qianfan_coding",
    name: "Baidu Qianfan Coding Plan",
    baseUrls: ["https://qianfan.baidubce.com/v2/coding"],
    website: "https://qianfan.cloud.baidu.com/",
  },
  {
    id: "bailian",
    name: "Bailian",
    baseUrls: ["https://dashscope.aliyuncs.com/compatible-mode/v1"],
    website: "https://bailian.console.aliyun.com/",
  },
  {
    id: "stepfun",
    name: "StepFun",
    baseUrls: ["https://api.stepfun.com/step_plan/v1"],
    website: "https://platform.stepfun.com/",
  },
  {
    id: "stepfun_en",
    name: "StepFun en",
    baseUrls: ["https://api.stepfun.ai/step_plan/v1"],
    website: "https://platform.stepfun.ai/",
  },
  {
    id: "modelscope",
    name: "ModelScope",
    baseUrls: ["https://api-inference.modelscope.cn/v1"],
    website: "https://modelscope.cn/",
  },
  {
    id: "longcat",
    name: "Longcat",
    baseUrls: ["https://api.longcat.chat/openai/v1"],
    website: "https://longcat.chat/",
  },
  {
    id: MINIMAX_API_PROVIDER_ID,
    name: "MiniMax",
    baseUrls: ["https://api.minimaxi.com/v1", "https://api.minimax.cn/v1"],
    modelCatalog: [...MINIMAX_CODEX_MODEL_CATALOG],
    visionModelCatalog: [...MINIMAX_CODEX_VISION_MODEL_CATALOG],
    website: "https://platform.minimaxi.com/docs",
  },
  {
    id: MINIMAX_EN_API_PROVIDER_ID,
    name: "MiniMax en",
    baseUrls: ["https://api.minimax.io/v1"],
    modelCatalog: [...MINIMAX_CODEX_MODEL_CATALOG],
    visionModelCatalog: [...MINIMAX_CODEX_VISION_MODEL_CATALOG],
    website: "https://platform.minimax.io/docs",
  },
  {
    id: "bailing",
    name: "BaiLing",
    baseUrls: ["https://api.tbox.cn/api/llm/v1"],
    website: "https://www.tbox.cn/",
  },
  {
    id: "xiaomi_mimo",
    name: "Xiaomi MiMo",
    baseUrls: ["https://api.xiaomimimo.com/v1"],
    modelCatalog: defaultModels["https://api.xiaomimimo.com/v1"],
    website: "https://www.xiaomimimo.com/",
  },
  {
    id: "xiaomi_mimo_token_plan",
    name: "Xiaomi MiMo Token Plan",
    baseUrls: ["https://token-plan-cn.xiaomimimo.com/v1"],
    modelCatalog: defaultModels["https://token-plan-cn.xiaomimimo.com/v1"],
    website: "https://www.xiaomimimo.com/",
  },
  {
    id: "novita",
    name: "Novita AI",
    baseUrls: ["https://api.novita.ai/openai/v1"],
    website: "https://novita.ai/",
  },
  {
    id: "nvidia",
    name: "Nvidia",
    baseUrls: ["https://integrate.api.nvidia.com/v1"],
    website: "https://build.nvidia.com/",
  },
  {
    id: "runapi",
    name: "RunAPI",
    baseUrls: ["https://runapi.co/v1"],
    website: "https://runapi.co/",
  },
  {
    id: "relaxycode",
    name: "RelaxyCode",
    baseUrls: ["https://www.relaxycode.com/v1"],
    website: "https://www.relaxycode.com/",
  },
  {
    id: "compshare_coding",
    name: "Compshare Coding Plan",
    baseUrls: ["https://cp.compshare.cn/v1"],
    website: "https://www.compshare.cn",
    apiKeyUrl:
      "https://www.compshare.cn/coding-plan?ytag=GPU_YY_YX_git_cc-switch",
  },
  {
    id: "lemondata",
    name: "E-FlowCode",
    baseUrls: ["https://api.lemondata.cc/v1", "https://e-flowcode.cc/v1"],
    website: "https://e-flowcode.cc/",
  },
  {
    id: "pipellm",
    name: "PIPELLM",
    baseUrls: ["https://cc-api.pipellm.ai/v1"],
    website: "https://code.pipellm.ai/",
  },
  {
    id: "therouter",
    name: "TheRouter",
    baseUrls: ["https://api.therouter.ai/v1"],
    website: "https://therouter.ai/",
  },
  {
    id: "atlascloud",
    name: "Atlas Cloud",
    baseUrls: ["https://api.atlascloud.ai/v1"],
    modelCatalog: ["openai/gpt-6.1-terra", "deepseek-ai/deepseek-v4-flash"],
    website: "https://www.atlascloud.ai/",
    apiKeyUrl: "https://console.atlascloud.ai/api-keys",
  },
  {
    id: "trustedrouter",
    name: "TrustedRouter",
    baseUrls: ["https://api.trustedrouter.com/v1"],
    modelCatalog: ["openai/gpt-6.1-terra", "deepseek/deepseek-v4-flash"],
    website: "https://trustedrouter.com/",
    apiKeyUrl: "https://trustedrouter.com/console/api-keys",
  },
  {
    id: "aigrow",
    name: "AIGROW",
    baseUrls: ["https://aigrow.gg/v1"],
    modelCatalog: [
      "gpt-6.2-sol",
      "gpt-6.3-astra",
      "gpt-6.2-astra",
      "gpt-6-astra",
      "gpt-6.1-sol",
      "gpt-6.1-terra",
      "gpt-6-luna",
    ],
    website: "https://aigrow.gg/ai-api",
    apiKeyUrl: "https://aigrow.gg/dashboard/api",
  },
  {
    id: "lazu",
    name: "Lazu",
    baseUrls: ["https://api.lazu.ai/v1"],
    modelCatalog: ["gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-terra"],
    website: "https://lazu.ai/",
    apiKeyUrl: "https://lazu.ai/console/token",
  },
  {
    id: "worldrouter",
    name: "WorldRouter",
    baseUrls: ["https://inference-api.worldrouter.ai/v1"],
    modelCatalog: ["gpt-5.4", "gpt-6.2-astra"],
    website: "https://www.worldrouter.ai/",
    apiKeyUrl: "https://www.worldrouter.ai/dashboard/api-keys",
  },
  {
    id: "onomeo",
    name: "onomeo",
    baseUrls: ["https://onomeo.com/v1"],
    modelCatalog: ["gpt-6.2-sol", "gpt-6.2-astra"],
    website: "https://onomeo.com/",
    apiKeyUrl: "https://onomeo.com/dashboard",
  },
  {
    id: "llmtr",
    name: "LLMTR",
    baseUrls: ["https://llmtr.com/v1"],
    modelCatalog: [
      "openai/gpt-6.2-sol",
      "openai/gpt-6.2-astra",
      "openai/gpt-6.1-terra",
      "openai/gpt-6-luna",
    ],
    website: "https://llmtr.com/",
    apiKeyUrl: "https://llmtr.com/dashboard/keys",
  },
  {
    id: "morse",
    name: "Morse",
    baseUrls: ["https://inference.trymorse.ai/v1"],
    modelCatalog: [
      "deepseek/deepseek-v4.1-flash",
      "z-ai/glm-5.3-uncensored",
      "z-ai/glm-5.3",
      "deepseek/deepseek-v4-pro-0813",
      "qwen/qwen3-coder",
    ],
    website: "https://trymorse.ai/inference",
    apiKeyUrl: "https://console.trymorse.ai",
  },
  {
    id: "impact-relay",
    name: "Impact Relay",
    baseUrls: ["https://api.impact-relay.com/v1"],
    modelCatalog: ["gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-terra"],
    website: "https://impact-relay.com",
    apiKeyUrl: "https://impact-relay.com/api-keys",
  },
  {
    id: "topxai",
    name: "TopxAI",
    baseUrls: ["https://api.topxai.xyz/v1"],
    modelCatalog: ["topx-arc", "topx-orb", "topx-pip"],
    website: "https://api.topxai.xyz/",
    apiKeyUrl: "https://api.topxai.xyz/keys",
  },
  {
    id: "ruapi",
    name: "RuAPI",
    baseUrls: ["https://www.ruapi.ai/v1"],
    modelCatalog: ["gpt-6-luna", "gpt-6.2-sol"],
    website: "https://www.ruapi.ai/",
    apiKeyUrl: "https://www.ruapi.ai/register?lng=en",
  },
  {
    id: "infer",
    name: "Infer by Flow7",
    baseUrls: ["https://infer.flow7.org/v1"],
    modelCatalog: [
      "infer/gpt-6.2-sol:low-cost",
      "infer/gpt-6.2-astra:low-cost",
      "infer/gpt-6.1-terra:low-cost",
    ],
    website: "https://infer.flow7.org",
    apiKeyUrl: "https://infer.flow7.org/app#/keys",
  },
  {
    id: "brocoding",
    name: "Brocoding",
    baseUrls: ["https://brocod.ing/v1"],
    modelCatalog: ["gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-terra"],
    website: "https://brocod.ing",
    apiKeyUrl: "https://brocod.ing/keys",
  },
  {
    id: "zorixai",
    name: "ZorixAI",
    baseUrls: ["https://api.zorixai.cn/v1", "https://zorixai.cn/v1"],
    modelCatalog: ["gpt-6.1-sol", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.3-astra"],
    website: "https://zorixai.cn",
    apiKeyUrl: "https://zorixai.cn/keys",
  },
];

function normalizeCodexProviderBaseUrl(value: string): string | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:")
      return null;
    return `${parsed.origin}${parsed.pathname}`
      .replace(/\/+$/, "")
      .toLowerCase();
  } catch {
    return null;
  }
}

export function findCodexApiProviderPresetById(
  id: string,
): CodexApiProviderPreset | null {
  return CODEX_API_PROVIDER_PRESETS.find((preset) => preset.id === id) ?? null;
}

export function findCodexApiProviderPresetByBaseUrl(
  rawBaseUrl: string,
): CodexApiProviderPreset | null {
  const normalized = normalizeCodexProviderBaseUrl(rawBaseUrl);
  if (!normalized) return null;

  return (
    CODEX_API_PROVIDER_PRESETS.find((preset) =>
      preset.baseUrls.some(
        (baseUrl) => normalizeCodexProviderBaseUrl(baseUrl) === normalized,
      ),
    ) ?? null
  );
}

export function resolveOllamaLocalPlaceholderKey(rawBaseUrl: string): string {
  const baseUrl = normalizeCodexProviderBaseUrl(rawBaseUrl);
  if (!baseUrl || !OLLAMA_LOCAL_BASE_URLS.includes(baseUrl)) return "";
  // Ollama ignores the token. Keep the placeholder specific to the endpoint because Codex accounts are keyed by token.
  return `cockpit-ollama-local-${new URL(baseUrl).hostname.replace(/[^a-z0-9.]+/g, "-")}`;
}

export function isCockpitApiProviderBaseUrl(rawBaseUrl: string): boolean {
  const normalized = normalizeCodexProviderBaseUrl(rawBaseUrl);
  if (!normalized) return false;
  return COCKPIT_API_HIDDEN_BASE_URLS.some(
    (baseUrl) => normalizeCodexProviderBaseUrl(baseUrl) === normalized,
  );
}

export function resolveCodexApiProviderPresetId(rawBaseUrl: string): string {
  return (
    findCodexApiProviderPresetByBaseUrl(rawBaseUrl)?.id ??
    CODEX_API_PROVIDER_CUSTOM_ID
  );
}

/**
 * Per-model image input support declared by a preset, keyed the same way the
 * stored provider and account capability maps are keyed (trimmed, lowercased).
 */
export function codexApiProviderPresetVisionSupport(
  preset: CodexApiProviderPreset | null | undefined,
): Record<string, boolean> {
  const support: Record<string, boolean> = {};
  (preset?.visionModelCatalog ?? []).forEach((model) => {
    const key = model.trim().toLowerCase();
    if (key) support[key] = true;
  });
  return support;
}
