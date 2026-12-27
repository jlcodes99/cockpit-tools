import type { TFunction } from 'i18next';
import { Activity, Image, KeyRound, Users } from 'lucide-react';
import { CodexIcon } from '../icons/CodexIcon';

export type ServiceTab = "overview" | "keys" | "accounts" | "models" | "logs";

export function serviceTabRegistry(t: TFunction) {
  return [
    {
      key: "overview",
      label: t("codex.apiService.tabs.overview", "服务总览"),
      icon: <CodexIcon className="tab-icon" />,
    },
    {
      key: "keys",
      label: t("codex.apiService.tabs.keys", "客户端 Key"),
      icon: <KeyRound className="tab-icon" />,
    },
    {
      key: "accounts",
      label: t("codex.apiService.tabs.accounts", "账号池"),
      icon: <Users className="tab-icon" />,
    },
    {
      key: "models",
      label: t("codex.apiService.tabs.models", "模型与能力"),
      icon: <Image className="tab-icon" />,
    },
    {
      key: "logs",
      label: t("codex.apiService.tabs.logs", "统计与日志"),
      icon: <Activity className="tab-icon" />,
    },
  ] as const;
}
