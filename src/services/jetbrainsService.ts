// JetBrains IDE 内 CodeBuddy 插件账号注入服务。
import { invoke } from "@tauri-apps/api/core";
import type { InjectOutcome } from "./injectOutcome";

export interface JetBrainsTarget {
  name: string;
  configDir: string;
  pluginInstalled: boolean;
  loggedIn: boolean;
}

export async function jetbrainsListTargets(): Promise<JetBrainsTarget[]> {
  return await invoke("jetbrains_list_targets");
}

export async function injectCodebuddyCnToJetBrains(accountId: string): Promise<InjectOutcome> {
  // 先申请一次性令牌（后端要求，单次消费 + 120s TTL）。
  const confirmToken = await invoke<string>("issue_inject_confirm_token", { target: "jetbrains" });
  return await invoke("inject_codebuddy_cn_to_jetbrains", { accountId, confirmToken });
}