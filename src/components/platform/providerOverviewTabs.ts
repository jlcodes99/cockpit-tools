import type { PlatformId } from '../../types/platform';

// Tabs used by the standard account pages and their task shortcuts. Codex uses
// its configurable page registry. Antigravity has independent page routes.
const accounts = ['overview'] as const;
const instances = ['overview', 'instances'] as const;
const sessions = ['overview', 'sessions', 'instances'] as const;
const usage = ['overview', 'usage'] as const;

export function providerOverviewTabs(id: PlatformId) {
  switch (id) {
    case 'workbuddy':
    case 'codebuddy':
    case 'codebuddy_cn':
    case 'codebuddy_cli':
      return sessions;
    case 't3code':
    case 'orca':
      return usage;
    case 'github-copilot':
    case 'windsurf':
    case 'kiro':
    case 'cursor':
    case 'grok':
    case 'qoder':
    case 'zcode':
    case 'trae':
    case 'trae_solo':
    case 'trae_cn':
    case 'trae_solo_cn':
    case 'minimaxcode':
      return instances;
    default:
      return accounts;
  }
}
