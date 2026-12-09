import { invoke } from '@tauri-apps/api/core';
import type {
  OrcaCodexSwitchConsent,
  OrcaDriverKind,
  OrcaEnvVar,
  OrcaLocalImportResult,
  OrcaNativeSettingsPatch,
  OrcaNativeSettingsView,
  OrcaSwitchView,
  OrcaWorkspaceView,
} from '../types/orca';
import type { T3CodeQuotaWindowView } from '../types/t3code';
import type {
  T3CodeUsageQuery,
  T3CodeUsageRangeDays,
  T3CodeUsageResponse,
} from '../types/t3codeUsage';

const orcaUsageMemoryCache = new Map<number, T3CodeUsageResponse>();

type OrcaSettingsListener = (settings: OrcaNativeSettingsView) => void;
const settingsListeners = new Set<OrcaSettingsListener>();

export function subscribeOrcaNativeSettings(listener: OrcaSettingsListener): () => void {
  settingsListeners.add(listener);
  return () => {
    settingsListeners.delete(listener);
  };
}

function notifyOrcaNativeSettings(settings: OrcaNativeSettingsView) {
  settingsListeners.forEach((listener) => listener(settings));
}

export async function getOrcaWorkspace(): Promise<OrcaWorkspaceView> {
  return await invoke('get_orca_workspace');
}

export async function getOrcaApiServiceQuota(): Promise<T3CodeQuotaWindowView[] | null> {
  return await invoke('get_orca_api_service_quota');
}

export async function addOrcaProviderAccount(params: {
  driver: OrcaDriverKind;
  cockpitAccountId: string;
  codexConsent?: OrcaCodexSwitchConsent;
}): Promise<OrcaSwitchView> {
  return await invoke('add_orca_provider_account', params);
}

export async function activateOrcaProviderBinding(
  bindingId: string,
  codexConsent?: OrcaCodexSwitchConsent,
): Promise<OrcaSwitchView> {
  return await invoke('activate_orca_provider_binding', { bindingId, codexConsent });
}

export async function switchOrcaProviderBindingAccount(params: {
  bindingId: string;
  cockpitAccountId: string;
  codexConsent?: OrcaCodexSwitchConsent;
}): Promise<OrcaSwitchView> {
  return await invoke('switch_orca_provider_binding_account', params);
}

export async function removeOrcaProviderBinding(bindingId: string): Promise<OrcaSwitchView> {
  return await invoke('remove_orca_provider_binding', { bindingId });
}

export async function updateOrcaAgentRuntime(params: {
  driver: OrcaDriverKind;
  commandOverride: string;
  extraArgs: string;
  extraEnv: OrcaEnvVar[];
}): Promise<OrcaSwitchView> {
  return await invoke('update_orca_agent_runtime', params);
}

export async function refreshOrcaBindingQuota(bindingId: string): Promise<OrcaWorkspaceView> {
  return await invoke('refresh_orca_binding_quota', { bindingId });
}

export async function getOrcaNativeSettings(): Promise<OrcaNativeSettingsView> {
  return await invoke('get_orca_native_settings');
}

export async function updateOrcaNativeSettings(
  patch: OrcaNativeSettingsPatch,
): Promise<OrcaNativeSettingsView> {
  const updated = await invoke<OrcaNativeSettingsView>('update_orca_native_settings', { patch });
  notifyOrcaNativeSettings(updated);
  return updated;
}

export async function startOrRestartOrca(restartIfRunning = true): Promise<OrcaWorkspaceView> {
  return await invoke('orca_start_or_restart', { restartIfRunning });
}

export async function importAccountsFromLocalOrca(): Promise<OrcaLocalImportResult> {
  return await invoke('import_accounts_from_local_orca');
}

export function peekOrcaUsageCache(rangeDays: T3CodeUsageRangeDays): T3CodeUsageResponse | null {
  return orcaUsageMemoryCache.get(rangeDays) ?? null;
}

export async function getOrcaUsageSummary(query: T3CodeUsageQuery): Promise<T3CodeUsageResponse> {
  const response = await invoke<T3CodeUsageResponse>('get_orca_usage_summary', { query });
  if (response.summary) {
    orcaUsageMemoryCache.set(query.rangeDays, response);
  }
  return response;
}
