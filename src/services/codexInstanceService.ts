import { withCliLaunchPath } from '../utils/cliLaunchPath';
import { invoke } from "@tauri-apps/api/core";
import { confirm as confirmDialog } from "@tauri-apps/plugin-dialog";
import { t } from "i18next";
import { CODEX_PATH_RECOVERY_CANCELLED, codexPathRecoveryKey, withCodexPathRecovery } from "../stores/useCodexPathRecoveryStore";
import { withProxyEnginePrerequisite } from "../utils/codexProxyEnginePrerequisite";
import { createPlatformInstanceService } from "./platform/createPlatformInstanceService";
import type {
  CodexSessionVisibilityRepairInstanceList,
  CodexSessionVisibilityRepairProviderList,
  CodexSessionVisibilityRepairRequestOptions,
  CodexSessionVisibilityRepairSummary,
  CodexInstanceThreadSyncSummary,
  CodexInstanceTargetThreadSyncSummary,
  CodexSessionRecord,
  CodexSessionSearchOptions,
  CodexSessionTokenStats,
  CodexSessionUsageCursor,
  CodexSessionUsagePage,
  CodexSessionUsageQuery,
  CodexSessionUsageReport,
  CodexSessionUsageSyncResult,
  CodexSessionTrashSummary,
  CodexTrashedSessionRecord,
  CodexSessionRestoreSummary,
  CodexSessionTrashDeleteSummary,
  CodexSessionExportPreview,
  CodexSessionExportSummary,
  CodexSessionImportPreview,
  CodexSessionImportSummary,
  CodexQuickConfig,
  CodexExperimentalModelDefinition,
  CodexAppSpeed,
} from "../types/codex";
import type {
  CodexInstanceModelRouting,
  InstanceLaunchMode,
  InstanceProfile,
} from "../types/instance";

const service = createPlatformInstanceService("codex");

export const getInstanceDefaults = service.getInstanceDefaults;
export const listInstances = service.listInstances;
/** Fresh launch reconciliation; failed native probes must not reuse cached status. */
let launchConfirmationRead: Promise<InstanceProfile[]> | undefined;
export function listInstancesForLaunchConfirmation(): Promise<InstanceProfile[]> {
  return launchConfirmationRead ??= invoke<InstanceProfile[]>("codex_list_instances", { fresh: true })
    .finally(() => { launchConfirmationRead = undefined; });
}
export const deleteInstance = service.deleteInstance;
export interface PendingCodexSwitch {
  bindAccountId: string;
  appSpeed?: CodexAppSpeed;
  launchMode?: InstanceLaunchMode;
  workingDir?: string;
  modelRouting?: CodexInstanceModelRouting;
}

export type CodexMaintenanceAction = 'reset' | 'undo' | { websocket: { provider: string; enabled: boolean } };

export async function startInstance(
  instanceId: string,
  options?: {
    maintenance?: CodexMaintenanceAction;
    transferConflictingAccount?: boolean;
    skipFailedStep?: string;
    expectedSwitchBinding?: string;
    pendingSwitch?: PendingCodexSwitch;
  },
): Promise<InstanceProfile> {
  const startedAt = performance.now();
  console.info("[Codex Start][Service] invoke codex_start_instance started", {
    instanceId,
  });
  let attempted = false;
  try {
    const args = {
      instanceId,
      ...(options?.maintenance && { maintenance: options.maintenance }),
      transferConflictingAccount:
        options?.transferConflictingAccount === true ? true : null,
      skipFailedStep: options?.skipFailedStep ?? null,
      ...(options?.pendingSwitch && { pendingSwitch: options.pendingSwitch }),
      ...(options?.expectedSwitchBinding === undefined
        ? {}
        : { expectedSwitchBinding: options.expectedSwitchBinding }),
    };
    return await withCodexPathRecovery(
      async () => {
        attempted = true;
        try {
          return await withProxyEnginePrerequisite(invoke<InstanceProfile>("codex_start_instance", args));
        } catch (error) {
          // This signal is emitted only before the old client is stopped or a profile is written.
          if (String(error).replace(/^Error:\s*/, "") !== "CODEX_API_SERVICE_ENABLE_REQUIRED") throw error;
          const enable = await confirmDialog(t("codex.localAccess.enableBeforeActivateMessage"), {
            title: t("codex.localAccess.enableBeforeActivateTitle"),
            kind: "warning",
            okLabel: t("codex.localAccess.enableAndActivateAction"),
            cancelLabel: t("common.cancel"),
          });
          if (!enable) throw new Error("CODEX_START_CANCELLED");
          return withProxyEnginePrerequisite(invoke<InstanceProfile>("codex_start_instance", {
            ...args, enableApiService: true,
          }));
        }
      },
      { key: codexPathRecoveryKey("codex_start_instance", args) },
    );
  } catch (error) {
    if (attempted && String(error).replace(/^Error:\s*/, "") === CODEX_PATH_RECOVERY_CANCELLED) {
      window.dispatchEvent(new CustomEvent("codex:instance-launch-progress", { detail: {
        type: "cancelled", cancelled: true, instanceId,
        isDefault: instanceId === "__default__", operation: "instance-launch", canRetry: false,
      } }));
    }
    throw error;
  } finally {
    console.info(
      "[Codex Start][Service] invoke codex_start_instance finished",
      {
        instanceId,
        elapsedMs: Math.round(performance.now() - startedAt),
      },
    );
  }
}

/** 请求后端停止目标实例的启动事务；弹框是否关闭由调用方决定。 */
export async function cancelInstanceStart(instanceId: string): Promise<void> {
  await invoke("codex_cancel_instance_start", { instanceId });
}
export const stopInstance = service.stopInstance;
export async function switchInstanceAccount(
  instanceId: string,
  bindAccountId: string,
  appSpeed?: CodexAppSpeed,
  launchMode?: InstanceLaunchMode,
  workingDir?: string,
  modelRouting?: CodexInstanceModelRouting,
): Promise<boolean> {
  const args = {
    instanceId, bindAccountId, appSpeed: appSpeed ?? null, launchMode, workingDir,
    ...(modelRouting && { modelRouting }),
  };
  return withCodexPathRecovery(
    () => withProxyEnginePrerequisite(invoke<boolean>("codex_switch_instance_account", args)),
    { key: codexPathRecoveryKey("codex_switch_instance_account", args) },
  );
}

export const closeAllInstances = service.closeAllInstances;
export async function openInstanceWindow(instanceId: string): Promise<void> {
  return withCodexPathRecovery(
    () => service.openInstanceWindow(instanceId),
    { key: codexPathRecoveryKey("codex_open_instance_window", { instanceId }) },
  );
}

export async function createInstance(payload: {
  name: string;
  userDataDir: string;
  workingDir?: string | null;
  extraArgs?: string;
  bindAccountId?: string | null;
  modelRouting?: CodexInstanceModelRouting | null;
  launchMode?: InstanceLaunchMode;
  appSpeed?: CodexAppSpeed;
  copySourceInstanceId: string;
  copyTimeoutSeconds?: number;
  initMode?: "copy" | "empty" | "existingDir" | "cliConfig";
}): Promise<InstanceProfile> {
  return await invoke("codex_create_instance", {
    name: payload.name,
    userDataDir: payload.userDataDir,
    workingDir: payload.workingDir ?? null,
    extraArgs: payload.extraArgs ?? "",
    bindAccountId: payload.bindAccountId ?? null,
    modelRouting: payload.modelRouting ?? null,
    launchMode: payload.launchMode ?? "app",
    appSpeed: payload.appSpeed ?? "standard",
    copySourceInstanceId: payload.copySourceInstanceId,
    copyTimeoutSeconds: payload.copyTimeoutSeconds ?? null,
    initMode: payload.initMode ?? "copy",
  });
}

export async function updateInstance(payload: {
  instanceId: string;
  name?: string;
  workingDir?: string | null;
  extraArgs?: string;
  bindAccountId?: string | null;
  modelRouting?: CodexInstanceModelRouting | null;
  followLocalAccount?: boolean;
  launchMode?: InstanceLaunchMode;
  appSpeed?: CodexAppSpeed;
  autoSyncThreads?: boolean;
  deferBindAccountApplication?: boolean;
}): Promise<InstanceProfile> {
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
  if (payload.modelRouting !== undefined) {
    body.modelRouting = payload.modelRouting;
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
  if (payload.deferBindAccountApplication !== undefined) {
    body.deferBindAccountApplication = payload.deferBindAccountApplication;
  }
  return await withCodexPathRecovery(
    () => invoke<InstanceProfile>("codex_update_instance", body),
    { key: codexPathRecoveryKey("codex_update_instance", body) },
  );
}

export async function getCodexInstanceQuickConfig(
  instanceId: string,
  apiServicePreview = false,
): Promise<CodexQuickConfig> {
  return await invoke("codex_get_instance_quick_config", {
    instanceId,
    apiServicePreview,
  });
}

export async function saveCodexInstanceContextManagement(
  instanceId: string,
  experimentalMode: boolean,
): Promise<CodexQuickConfig> {
  return await invoke("codex_save_instance_context_management", {
    instanceId,
    experimentalMode,
  });
}

export async function saveCodexInstanceQuickConfig(
  instanceId: string,
  modelContextWindow?: number,
  autoCompactTokenLimit?: number,
  experimentalModelCatalogEnabled?: boolean,
  experimentalModelCatalogModels?: CodexExperimentalModelDefinition[],
  experimentalModelCatalogDefaultModelId?: string | null,
): Promise<CodexQuickConfig> {
  return await invoke("codex_save_instance_quick_config", {
    instanceId,
    modelContextWindow: modelContextWindow ?? null,
    autoCompactTokenLimit: autoCompactTokenLimit ?? null,
    experimentalModelCatalogEnabled: experimentalModelCatalogEnabled ?? null,
    experimentalModelCatalogModels: experimentalModelCatalogModels ?? null,
    experimentalModelCatalogDefaultModelId:
      experimentalModelCatalogDefaultModelId ?? null,
  });
}

export async function saveCodexInstanceModelCatalog(
  instanceId: string,
  experimentalModelCatalogEnabled: boolean,
  experimentalModelCatalogModels: CodexExperimentalModelDefinition[],
  experimentalModelCatalogDefaultModelId?: string | null,
): Promise<CodexQuickConfig> {
  return await invoke("codex_save_instance_model_catalog", {
    instanceId,
    experimentalModelCatalogEnabled,
    experimentalModelCatalogModels,
    experimentalModelCatalogDefaultModelId:
      experimentalModelCatalogDefaultModelId ?? null,
  });
}

export async function saveCodexInstanceConfiguration(payload: {
  instanceId: string;
  name?: string;
  workingDir?: string | null;
  extraArgs?: string;
  bindAccountId?: string | null;
  modelRouting?: CodexInstanceModelRouting | null;
  followLocalAccount?: boolean;
  launchMode?: InstanceLaunchMode;
  appSpeed?: CodexAppSpeed;
  autoSyncThreads?: boolean;
  deferBindAccountApplication?: boolean;
  updateContextOverride?: boolean;
  modelContextWindow?: number | null;
  autoCompactTokenLimit?: number | null;
  experimentalModelCatalogEnabled: boolean;
  experimentalModelCatalogModels: CodexExperimentalModelDefinition[];
  experimentalModelCatalogDefaultModelId?: string | null;
}): Promise<{ instance: InstanceProfile; quickConfig: CodexQuickConfig }> {
  const body: Record<string, unknown> = {
    instanceId: payload.instanceId,
    experimentalModelCatalogEnabled:
      payload.experimentalModelCatalogEnabled,
    experimentalModelCatalogModels: payload.experimentalModelCatalogModels,
    experimentalModelCatalogDefaultModelId:
      payload.experimentalModelCatalogDefaultModelId ?? null,
  };
  for (const [key, value] of Object.entries({
    name: payload.name,
    workingDir: payload.workingDir,
    extraArgs: payload.extraArgs,
    bindAccountId: payload.bindAccountId,
    modelRouting: payload.modelRouting,
    followLocalAccount: payload.followLocalAccount,
    launchMode: payload.launchMode,
    appSpeed: payload.appSpeed,
    autoSyncThreads: payload.autoSyncThreads,
    deferBindAccountApplication: payload.deferBindAccountApplication,
    updateContextOverride: payload.updateContextOverride,
    modelContextWindow: payload.modelContextWindow,
    autoCompactTokenLimit: payload.autoCompactTokenLimit,
  })) {
    if (value !== undefined) body[key] = value;
  }
  return await invoke("codex_save_instance_configuration", body);
}

export async function openCodexInstanceConfigToml(
  instanceId: string,
): Promise<void> {
  return await invoke("codex_open_instance_config_toml", {
    instanceId,
  });
}

export interface CodexInstanceLaunchInfo {
  instanceId: string;
  userDataDir: string;
  launchCommand: string;
  terminalCommand: string;
  terminal: string;
}

export interface CodexInstanceLaunchPreviewInfo {
  userDataDir: string;
  launchCommand: string;
  terminalCommand: string;
  terminal: string;
}

export async function previewCodexInstanceLaunchCommand(payload: {
  userDataDir: string;
  workingDir?: string | null;
  extraArgs?: string;
  terminal?: string;
  launchCommand?: string | null;
}): Promise<CodexInstanceLaunchPreviewInfo> {
  const args = {
    userDataDir: payload.userDataDir,
    workingDir: payload.workingDir ?? null,
    extraArgs: payload.extraArgs ?? "",
    terminal: payload.terminal ?? null,
    launchCommand: payload.launchCommand ?? null,
  };
  return withCodexPathRecovery(
    () => invoke<CodexInstanceLaunchPreviewInfo>("codex_preview_instance_launch_command", args),
    { key: codexPathRecoveryKey("codex_preview_instance_launch_command", args) },
  );
}

export async function getCodexInstanceLaunchCommand(
  instanceId: string,
  terminal?: string,
  customCommand?: string,
): Promise<CodexInstanceLaunchInfo> {
  const args = { instanceId, terminal: terminal ?? null, ...(customCommand?.trim() ? { customCommand } : {}) };
  return withCodexPathRecovery(
    () => withCliLaunchPath("codex_cli", () => invoke<CodexInstanceLaunchInfo>("codex_get_instance_launch_command", args)),
    { key: codexPathRecoveryKey("codex_get_instance_launch_command", args) },
  );
}

export async function executeCodexInstanceLaunchCommand(
  instanceId: string,
  terminal?: string,
  customCommand?: string,
  options?: { afterSwitch: boolean },
): Promise<string | null> {
  const args = {
    instanceId, terminal: terminal ?? null,
    ...(customCommand?.trim() ? { customCommand } : {}),
    ...(options?.afterSwitch ? { afterSwitch: true } : {}),
  };
  return withCodexPathRecovery(
    () => withCliLaunchPath("codex_cli", () => invoke<string | null>("codex_execute_instance_launch_command", args)),
    { key: codexPathRecoveryKey("codex_execute_instance_launch_command", args) },
  );
}

export async function syncThreadsAcrossInstances(): Promise<CodexInstanceThreadSyncSummary> {
  return await invoke("codex_sync_threads_across_instances");
}

export async function syncSessionsToInstance(
  sessionIds: string[],
  targetInstanceId: string,
): Promise<CodexInstanceTargetThreadSyncSummary> {
  return await invoke("codex_sync_sessions_to_instance", {
    sessionIds,
    targetInstanceId,
  });
}

export async function repairSessionVisibilityAcrossInstances(
  runId?: string,
  options?: CodexSessionVisibilityRepairRequestOptions,
): Promise<CodexSessionVisibilityRepairSummary> {
  return await invoke("codex_repair_session_visibility_across_instances", {
    mode: options?.mode ?? "quick",
    runId: runId ?? null,
    dryRun: options?.dryRun ?? false,
    targetProvider: options?.targetProvider ?? null,
    targetInstanceId: options?.targetInstanceId ?? null,
    repairInstanceIds: options?.repairInstanceIds ?? null,
    sessionIds: options?.sessionIds ?? null,
  });
}

export async function listSessionVisibilityRepairInstances(): Promise<CodexSessionVisibilityRepairInstanceList> {
  return await invoke("codex_list_session_visibility_repair_instances");
}

export async function listSessionVisibilityRepairProviders(): Promise<CodexSessionVisibilityRepairProviderList> {
  return await invoke("codex_list_session_visibility_repair_providers");
}

export async function listSessionsAcrossInstances(
  options: CodexSessionSearchOptions = {},
): Promise<CodexSessionRecord[]> {
  return await invoke("codex_list_sessions_across_instances", {
    titleQuery: options.titleQuery?.trim() || null,
    contentQuery: options.contentQuery?.trim() || null,
  });
}

export async function getSessionTokenStatsAcrossInstances(
  sessionIds: string[],
): Promise<CodexSessionTokenStats[]> {
  return await invoke("codex_get_session_token_stats_across_instances", {
    sessionIds,
  });
}

export async function querySessionUsage(
  query: CodexSessionUsageQuery = {},
): Promise<CodexSessionUsageReport> {
  return await invoke("codex_query_session_usage", { query });
}

export async function querySessionUsageRequests(
  query: CodexSessionUsageQuery,
  cursor: CodexSessionUsageCursor | null,
): Promise<CodexSessionUsagePage> {
  return await invoke("codex_query_session_usage_requests", { query, cursor });
}

const sessionUsageScopeFields = [
  "fromTimestamp", "toTimestamp", "instanceId", "model", "projectKey", "sessionId",
] as const;

let sessionUsageScan: {
  query: CodexSessionUsageQuery;
  promise: Promise<CodexSessionUsageSyncResult>;
} | undefined;

export async function syncSessionUsage(
  options: { rebuild?: boolean; query?: CodexSessionUsageQuery } = {},
): Promise<CodexSessionUsageSyncResult> {
  const { rebuild = false, query = {} } = options;
  const active = sessionUsageScan;
  if (active && !rebuild) {
    const result = await active.promise;
    if (
      sessionUsageScopeFields.every((field) => (active.query[field] ?? null) === (query[field] ?? null))
      && Boolean(active.query.includeProjects) === Boolean(query.includeProjects)
    ) {
      return result;
    }
    return { ...result, report: await querySessionUsage(query) };
  }

  const promise = invoke<CodexSessionUsageSyncResult>("codex_sync_session_usage", { rebuild, query });
  // An explicit rebuild still goes through the backend's exclusive scan lock.
  if (active) return await promise;
  sessionUsageScan = { query, promise };
  try {
    return await promise;
  } finally {
    sessionUsageScan = undefined;
  }
}

export async function moveSessionsToTrashAcrossInstances(
  sessionIds: string[],
): Promise<CodexSessionTrashSummary> {
  return await invoke("codex_move_sessions_to_trash_across_instances", {
    sessionIds,
  });
}

export async function listTrashedSessionsAcrossInstances(): Promise<
  CodexTrashedSessionRecord[]
> {
  return await invoke("codex_list_trashed_sessions_across_instances");
}

export async function restoreSessionsFromTrashAcrossInstances(
  sessionIds: string[],
): Promise<CodexSessionRestoreSummary> {
  return await invoke("codex_restore_sessions_from_trash_across_instances", {
    sessionIds,
  });
}

export async function deleteTrashedSessionsAcrossInstances(
  sessionIds: string[],
): Promise<CodexSessionTrashDeleteSummary> {
  return await invoke("codex_delete_trashed_sessions_across_instances", {
    sessionIds,
  });
}

export async function emptySessionTrashAcrossInstances(): Promise<CodexSessionTrashDeleteSummary> {
  return await invoke("codex_empty_session_trash_across_instances");
}

export async function previewSessionExport(
  sessionIds: string[],
): Promise<CodexSessionExportPreview> {
  return await invoke("codex_preview_session_export", {
    sessionIds,
  });
}

export async function exportSessions(
  sessionIds: string[],
  exportPath: string,
  transferId?: string | null,
): Promise<CodexSessionExportSummary> {
  return await invoke("codex_export_sessions", {
    sessionIds,
    exportPath,
    transferId: transferId ?? null,
  });
}

export async function previewSessionImport(
  importFilePath: string,
  targetInstanceId?: string | null,
): Promise<CodexSessionImportPreview> {
  return await invoke("codex_preview_session_import", {
    importFilePath,
    targetInstanceId: targetInstanceId ?? null,
  });
}

export async function importSessions(
  importFilePath: string,
  targetInstanceId: string,
  sessionIds: string[],
  cwdMappings: Record<string, string>,
  transferId?: string | null,
): Promise<CodexSessionImportSummary> {
  return await invoke("codex_import_sessions", {
    importFilePath,
    targetInstanceId,
    sessionIds,
    cwdMappings,
    transferId: transferId ?? null,
  });
}

export async function validateSessionImportPaths(cwdMappings: Record<string, string>): Promise<Record<string, string>> {
  return await invoke('codex_validate_session_import_paths', { cwdMappings });
}

export async function openSessionLocation(
  sessionId: string,
  instanceId?: string | null,
): Promise<void> {
  return await invoke("codex_open_session_location", {
    instanceId: instanceId ?? null,
    sessionId,
  });
}

export type CodexSessionResumeTarget =
  | "recentActivity" | "lastCreated" | "previousDesktopSession" | "specific" | "allRunning";

export interface CodexSessionResumeSettings {
  onQuotaReset?: boolean;
  enabled: boolean;
  target: CodexSessionResumeTarget;
  waitSeconds: 25 | 60 | 120;
  threadId: string | null;
  prompt: string;
  resumeAfterQuotaReset: boolean;
  resumeAfterQuotaSwitch?: boolean;
}

export function getCodexSessionResumeSettings(instanceId: string) {
  return invoke<CodexSessionResumeSettings>("codex_get_session_resume_settings", { instanceId });
}

export function saveCodexSessionResumeSettings(instanceId: string, settings: CodexSessionResumeSettings) {
  return invoke<void>("codex_save_session_resume_settings", { instanceId, settings });
}

/** Open rollout JSONL with the OS default app (#1510). */
export async function openSessionRollout(
  sessionId: string,
  instanceId?: string | null,
): Promise<void> {
  return await invoke("codex_open_session_rollout", {
    instanceId: instanceId ?? null,
    sessionId,
  });
}

export function quotaResumeQueue(instanceId: string, cancel?: string) {
  return invoke<{ thread: string; turn: string; time: number; reset: number | null }[]>(
    "codex_quota_resume_queue", { instanceId, cancel },
  );
}
