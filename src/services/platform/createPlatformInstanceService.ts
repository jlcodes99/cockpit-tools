import { invoke } from "@tauri-apps/api/core";
import i18n from "../../i18n";
import {
  InstanceDefaults,
  InstanceInitMode,
  InstanceLaunchMode,
  InstanceProfile,
} from "../../types/instance";
import type { CodexAppSpeed } from "../../types/codex";

type PlatformInstanceCommandPrefix =
  | ""
  | "antigravity_legacy"
  | "codex"
  | "claude"
  | "github_copilot"
  | "windsurf"
  | "kiro"
  | "cursor"
  | "grok"
  | "codebuddy"
  | "codebuddy_cn"
  | "qoder"
  | "trae"
  | "workbuddy"
  | "minimax_code"
  | "zcode"
  | "t3code";

type InstancePayload = {
  name: string;
  userDataDir: string;
  workingDir?: string | null;
  extraArgs?: string;
  bindAccountId?: string | null;
  launchMode?: InstanceLaunchMode;
  appSpeed?: CodexAppSpeed;
  copySourceInstanceId: string;
  initMode?: InstanceInitMode;
};

type UpdateInstancePayload = {
  instanceId: string;
  name?: string;
  workingDir?: string | null;
  extraArgs?: string;
  bindAccountId?: string | null;
  followLocalAccount?: boolean;
  launchMode?: InstanceLaunchMode;
  appSpeed?: CodexAppSpeed;
  autoSyncThreads?: boolean;
};

export type PlatformInstanceService = {
  getInstanceDefaults: () => Promise<InstanceDefaults>;
  listInstances: () => Promise<InstanceProfile[]>;
  createInstance: (payload: InstancePayload) => Promise<InstanceProfile>;
  updateInstance: (payload: UpdateInstancePayload) => Promise<InstanceProfile>;
  deleteInstance: (instanceId: string) => Promise<void>;
  startInstance: (instanceId: string) => Promise<InstanceProfile>;
  stopInstance: (instanceId: string) => Promise<InstanceProfile>;
  closeAllInstances: () => Promise<void>;
  openInstanceWindow: (instanceId: string) => Promise<void>;
};

const commandFor = (prefix: PlatformInstanceCommandPrefix, command: string) =>
  prefix ? `${prefix}_${command}` : command;

export async function readInstanceList(
  prefix: PlatformInstanceCommandPrefix,
  args?: { platformId: string },
): Promise<InstanceProfile[]> {
  try {
    return await invoke(commandFor(prefix, "list_instances"), args);
  } catch (error) {
    if (error === "INSTANCE_LIST_TIMEOUT") throw i18n.t("instances.readTimeout");
    throw error;
  }
}

export function createPlatformInstanceService(
  prefix: PlatformInstanceCommandPrefix,
): PlatformInstanceService {
  return {
    getInstanceDefaults: async () => {
      return await invoke(commandFor(prefix, "get_instance_defaults"));
    },

    listInstances: () => readInstanceList(prefix),

    createInstance: async (payload) => {
      return await invoke(commandFor(prefix, "create_instance"), {
        name: payload.name,
        userDataDir: payload.userDataDir,
        workingDir: payload.workingDir ?? null,
        extraArgs: payload.extraArgs ?? "",
        bindAccountId: payload.bindAccountId ?? null,
        launchMode: payload.launchMode ?? null,
        appSpeed: payload.appSpeed ?? "standard",
        copySourceInstanceId: payload.copySourceInstanceId,
        initMode: payload.initMode ?? "copy",
      });
    },

    updateInstance: async (payload) => {
      const body: Record<string, unknown> = {
        instanceId: payload.instanceId,
      };
      if (payload.name !== undefined) {
        body.name = payload.name;
      }
      if (payload.workingDir !== undefined) {
        body.workingDir = payload.workingDir;
      }
      if (payload.extraArgs !== undefined) {
        body.extraArgs = payload.extraArgs;
      }
      if (payload.bindAccountId !== undefined) {
        body.bindAccountId = payload.bindAccountId;
      }
      if (payload.followLocalAccount !== undefined) {
        body.followLocalAccount = payload.followLocalAccount;
      }
      if (payload.launchMode !== undefined) {
        body.launchMode = payload.launchMode;
      }
      if (payload.appSpeed !== undefined) {
        body.appSpeed = payload.appSpeed;
      }
      if (payload.autoSyncThreads !== undefined) {
        body.autoSyncThreads = payload.autoSyncThreads;
      }
      return await invoke(commandFor(prefix, "update_instance"), body);
    },

    deleteInstance: async (instanceId) => {
      return await invoke(commandFor(prefix, "delete_instance"), {
        instanceId,
      });
    },

    startInstance: async (instanceId) => {
      return await invoke(commandFor(prefix, "start_instance"), { instanceId });
    },

    stopInstance: async (instanceId) => {
      return await invoke(commandFor(prefix, "stop_instance"), { instanceId });
    },

    closeAllInstances: async () => {
      return await invoke(commandFor(prefix, "close_all_instances"));
    },

    openInstanceWindow: async (instanceId) => {
      return await invoke(commandFor(prefix, "open_instance_window"), {
        instanceId,
      });
    },
  };
}
