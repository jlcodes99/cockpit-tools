import type { Page } from '../../types/navigation';
import type {
  OrcaDriverKind,
  OrcaIntegrationMode,
  OrcaWorkspaceView,
} from '../../types/orca';
import type { PlatformId } from '../../types/platform';
import type { T3CodeBindableAccountView } from '../../types/t3code';

export interface OrcaPlatformSpec {
  driver: OrcaDriverKind;
  orcaAgentId: string;
  integrationMode: OrcaIntegrationMode;
  sharedSlotGroup?: string;
  label: string;
  platformId: PlatformId;
  navPage: Page;
  getAccounts: (workspace: OrcaWorkspaceView | null) => T3CodeBindableAccountView[];
}

export const ORCA_PLATFORM_SPECS: readonly OrcaPlatformSpec[] = [
  {
    driver: 'antigravity',
    orcaAgentId: 'antigravity',
    integrationMode: 'acp_chat',
    label: 'Antigravity',
    platformId: 'antigravity',
    navPage: 'overview',
    getAccounts: (workspace) => workspace?.antigravityAccounts ?? [],
  },
  {
    driver: 'codex',
    orcaAgentId: 'codex',
    integrationMode: 'native_chat',
    label: 'Codex',
    platformId: 'codex',
    navPage: 'codex',
    getAccounts: (workspace) => workspace?.codexAccounts ?? [],
  },
  {
    driver: 'claudeAgent',
    orcaAgentId: 'claude',
    integrationMode: 'native_chat',
    label: 'Claude Code',
    platformId: 'claude_manager',
    navPage: 'claude-cli',
    getAccounts: (workspace) => workspace?.claudeAccounts ?? [],
  },
  {
    driver: 'codebuddy',
    orcaAgentId: 'codebuddy',
    integrationMode: 'acp_chat',
    sharedSlotGroup: 'codebuddy',
    label: 'CodeBuddy',
    platformId: 'codebuddy',
    navPage: 'codebuddy',
    getAccounts: (workspace) => workspace?.extraAccounts?.codebuddy ?? [],
  },
  {
    driver: 'codebuddy_cn',
    orcaAgentId: 'codebuddy',
    integrationMode: 'acp_chat',
    sharedSlotGroup: 'codebuddy',
    label: 'WorkBuddy Code CN',
    platformId: 'codebuddy_cn',
    navPage: 'codebuddy-cn',
    getAccounts: (workspace) => workspace?.extraAccounts?.codebuddy_cn ?? [],
  },
  {
    driver: 'grok',
    orcaAgentId: 'grok',
    integrationMode: 'acp_chat',
    label: 'Grok',
    platformId: 'grok',
    navPage: 'grok',
    getAccounts: (workspace) => workspace?.extraAccounts?.grok ?? [],
  },
  {
    driver: 'minimaxcode',
    orcaAgentId: 'minimax-code',
    integrationMode: 'terminal_cli',
    label: 'MiniMax Code',
    platformId: 'minimaxcode',
    navPage: 'minimaxcode',
    getAccounts: (workspace) => workspace?.extraAccounts?.minimaxcode ?? [],
  },
  {
    driver: 'qoder',
    orcaAgentId: 'qoder',
    integrationMode: 'terminal_cli',
    label: 'Qoder',
    platformId: 'qoder',
    navPage: 'qoder',
    getAccounts: (workspace) => workspace?.extraAccounts?.qoder ?? [],
  },
  {
    driver: 'qoder_cn',
    orcaAgentId: 'qoder-cn',
    integrationMode: 'acp_chat',
    label: 'Qoder CN',
    platformId: 'qoder_cn',
    navPage: 'qoder-cn',
    getAccounts: (workspace) => workspace?.extraAccounts?.qoder_cn ?? [],
  },
];

const SPEC_MAP = new Map<OrcaDriverKind, OrcaPlatformSpec>(
  ORCA_PLATFORM_SPECS.map((spec) => [spec.driver, spec]),
);

export function getOrcaPlatformSpec(driver: OrcaDriverKind): OrcaPlatformSpec {
  return SPEC_MAP.get(driver) ?? ORCA_PLATFORM_SPECS[0];
}

export function getOrderedOrcaPlatforms(savedOrder: string | null): readonly OrcaPlatformSpec[] {
  if (!savedOrder) return ORCA_PLATFORM_SPECS;
  let parsed: unknown;
  try {
    parsed = JSON.parse(savedOrder);
  } catch {
    return ORCA_PLATFORM_SPECS;
  }
  if (!Array.isArray(parsed)) return ORCA_PLATFORM_SPECS;

  const remaining = new Map<string, OrcaPlatformSpec>(SPEC_MAP);
  const ordered: OrcaPlatformSpec[] = [];
  for (const driver of parsed) {
    if (typeof driver !== 'string') continue;
    const spec = remaining.get(driver);
    if (!spec) continue;
    ordered.push(spec);
    remaining.delete(driver);
  }
  return [...ordered, ...remaining.values()];
}

export function getAvailableOrcaAccounts(
  workspace: OrcaWorkspaceView | null,
  driver: OrcaDriverKind,
  excludeAccountId?: string,
): T3CodeBindableAccountView[] {
  const assigned = new Set(
    (workspace?.bindings ?? [])
      .filter((binding) => binding.driver === driver && binding.boundAccountId !== excludeAccountId)
      .map((binding) => binding.boundAccountId),
  );
  return getOrcaPlatformSpec(driver)
    .getAccounts(workspace)
    .filter((account) => !assigned.has(account.id));
}
