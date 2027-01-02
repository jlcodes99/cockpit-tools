import { invoke } from '@tauri-apps/api/core';
import type { TFunction } from 'i18next';
import type { CodexAccount } from '../types/codex';
import { acpRuntimeIssue } from '../utils/acpRuntime';

export type AcpCodexPlatform = 'workbuddy' | 'antigravity';
export interface AcpModel {
  id: string;
  name: string;
  reasoningEfforts: string[];
  defaultReasoningEffort?: string | null;
}
export interface AcpSettings {
  workingDir?: string | null;
  modelId: string | null;
  visibleModelIds?: string[] | null;
  reasoningEffort: string | null;
  oauthAccountId: string | null;
  imageAccountIds: string[];
  imageAccountModels: Record<string, string>;
}
export interface AcpSource { platform: AcpCodexPlatform; sourceId: string }
export function acpSource(account?: CodexAccount | null): AcpSource | undefined {
  const sourceId = account?.api_credential_ref;
  if (!sourceId) return;
  if (account.api_credential_kind === 'workbuddy_acp') return { platform: 'workbuddy', sourceId };
  if (account.api_credential_kind === 'antigravity_acp') return { platform: 'antigravity', sourceId };
}
export function getAcpPreview(source: AcpSource, instanceId: string) {
  return invoke<{ settings: AcpSettings; models: AcpModel[] }>('codex_acp_preview', { ...source, instanceId });
}
export function refreshAcpModels(source: AcpSource) {
  return invoke<AcpModel[]>('codex_refresh_acp_models', { ...source });
}
export function saveAcpLaunch(source: AcpSource, instanceId: string, settings: AcpSettings, launchCli: boolean) {
  return invoke<CodexAccount>('codex_save_acp_launch', { ...source, instanceId, settings, launchCli });
}

export function formatAcpCodexError(t: TFunction, error: unknown): string {
  const runtime = acpRuntimeIssue(error);
  if (runtime) return t(`acpRuntime.${runtime}`);
  const message = String(error).replace(/^Error:\s*/, '');
  switch (message) {
    case 'workbuddy_cli_unavailable':
    case 'workbuddy_delegate_unsupported':
    case 'workbuddy_standalone_cli_missing': return t('codebuddyCliLogin.runtime');
    case 'workbuddy_cli_config_invalid': return t('codebuddyCliLogin.readFailed');
    case 'workbuddy_cli_identity_unverified': return t('codex.apiService.workbuddyCli.identityUnverified');
    case 'workbuddy_cli_member_cooldown': return t('codex.apiService.workbuddyCli.cooldown');
    case 'workbuddy_cli_source_changed': return t('codebuddyCliLogin.changed');
    case 'WORKBUDDY_CLI_NOT_BOUND':
    case 'workbuddy_cli_login_required':
    case 'workbuddy_cli_identity_mismatch':
    case 'workbuddy_cli_account_unavailable':
    case 'workbuddy_cli_profile_missing':
    case 'workbuddy_cli_auth_required':
      return [t('common.shared.oauth.reauthorizationRequired'), t('nav.codebuddyCli')].join(' · ');
    case 'WORKBUDDY_DELEGATE_ENTERPRISE_UNSUPPORTED': return t('workbuddy.nativeCodex.enterpriseUnsupported');
    case 'WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE': return t('workbuddy.nativeCodex.sourceUnavailable');
    case 'WORKBUDDY_DELEGATE_CATALOG_UNAVAILABLE': return t('workbuddy.modelProbe.catalogUnavailable');
    case 'WORKBUDDY_DELEGATE_SCOPE_UNAVAILABLE':
    case 'ACP_LAUNCH_PROFILE_OUTDATED': return t('codex.acpLaunch.profileOutdated');
    case 'ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE': return t('wakeup.errorUi.acpAuthRequired');
    case 'ANTIGRAVITY_ACP_MODEL_DISCOVERY_TIMEOUT': return t('wakeup.errorUi.acpProbeTimeout');
    case 'ANTIGRAVITY_ACP_NO_MODELS': return t('codex.localAccess.antigravityNoModels');
    case 'ACP_LAUNCH_INVALID_DIRECTORY': return t('antigravityLaunch.invalidDirectory');
    case 'ACP_LAUNCH_INSTANCE_UNAVAILABLE': return t('codex.acpLaunch.instanceUnavailable');
    case 'ACP_LAUNCH_NO_MODELS':
    case 'ACP_LAUNCH_MODEL_CHANGED': return t('codex.acpLaunch.modelUnavailable');
    case 'WORKBUDDY_DELEGATE_CATALOG_INVALID': return t('workbuddy.modelProbe.catalogUnavailable');
    default: return message;
  }
}
