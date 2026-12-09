import type { CodexProviderQuotaDisplay } from '../utils/codexProviderPoolQuota';
import type {
  T3CodeAntigravityQuotaGroup,
  T3CodeBindableAccountView,
  T3CodeDriverKind,
  T3CodeQuotaWindowView,
} from './t3code';

export type OrcaDriverKind = Exclude<T3CodeDriverKind, 'workbuddy' | 'workbuddy_ai'>;

export interface OrcaCodexSwitchConsent {
  accountId: string;
  remember: boolean;
}

export type OrcaIntegrationMode =
  | 'native_chat'
  | 'acp_chat'
  | 'terminal_cli';

export interface OrcaEnvVar {
  name: string;
  value: string;
}

export interface OrcaAgentRuntimeOverrideView {
  driver: OrcaDriverKind;
  orcaAgentId: string;
  commandOverride: string;
  extraArgs: string;
  extraEnv: OrcaEnvVar[];
}

export interface OrcaProviderBindingView {
  bindingId: string;
  driver: OrcaDriverKind;
  orcaAgentId: string;
  integrationMode: OrcaIntegrationMode | string;
  sharedSlotGroup?: string;
  displayName: string;
  isActiveDefault: boolean;
  boundAccountId: string;
  boundAccountEmail: string;
  boundAccountDisplayName?: string;
  boundAccountPlan: string;
  boundIsApiService: boolean;
  boundAccountWorkspaceId?: string;
  boundUpdatedAt: number;
  appliedLive: boolean;
  orcaAccountId?: string;
  homePath?: string;
  wrapperPath?: string;
  cliInstalled: boolean;
  statusMessage?: string;
  windows: T3CodeQuotaWindowView[];
  quotaSummaryGroups?: T3CodeAntigravityQuotaGroup[];
  providerQuota?: CodexProviderQuotaDisplay;
}

export interface OrcaNativeSettingsView {
  agentDefaultSurface: 'chat' | 'terminal' | string;
  defaultTuiAgent?: string | null;
  uiLanguage?: string | null;
  runtimeConnected: boolean;
  orcaRunning: boolean;
  orcaInstalled: boolean;
  orcaExecutablePath?: string | null;
  userDataDir: string;
}

export interface OrcaNativeSettingsPatch {
  agentDefaultSurface?: 'chat' | 'terminal';
  defaultTuiAgent?: string | null;
  uiLanguage?: string;
}

export interface OrcaWorkspaceView {
  userDataDir: string;
  orcaRunning: boolean;
  runtimeConnected: boolean;
  orcaInstalled: boolean;
  orcaExecutablePath?: string | null;
  bindings: OrcaProviderBindingView[];
  runtimeOverrides: Record<string, OrcaAgentRuntimeOverrideView>;
  codexAccounts: T3CodeBindableAccountView[];
  codexUnverifiedCount: number;
  antigravityAccounts: T3CodeBindableAccountView[];
  claudeAccounts: T3CodeBindableAccountView[];
  extraAccounts: Record<string, T3CodeBindableAccountView[]>;
}

export interface OrcaSwitchView {
  workspace: OrcaWorkspaceView;
  appliedLive: boolean;
  restartRequired: boolean;
  message: string;
}

export interface OrcaLocalImportResult {
  importedCodexCount: number;
  skippedCodexCount: number;
  importedClaudeCount: number;
  skippedClaudeCount: number;
  errors: string[];
}
