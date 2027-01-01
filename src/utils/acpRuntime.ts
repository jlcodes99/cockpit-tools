import type { AcpCodexPlatform } from '../services/acpCodexService';
import type { CodexLocalAccessState } from '../types/codexLocalAccess';

export function acpRuntimeIssue(error: unknown): AcpCodexPlatform | undefined {
  switch (String(error).replace(/^Error:\s*/, '')) {
    case 'workbuddy_cli_unavailable':
    case 'workbuddy_delegate_unsupported': return 'workbuddy';
    case 'antigravity_acp_cli_missing':
    case 'antigravity_acp_cli_unavailable':
    case 'antigravity_acp_http_required': return 'antigravity';
  }
}

export function acpRuntimeMembers(
  ids: Iterable<string>,
  paused: readonly string[] = [],
  workbuddyCli?: CodexLocalAccessState['workbuddyCli'],
) {
  const platforms = new Set<AcpCodexPlatform>();
  const excluded = new Set(paused);
  for (const id of ids) {
    if (excluded.has(id)) continue;
    if (!workbuddyCli && id.startsWith('workbuddy-oauth:')) platforms.add('workbuddy');
    if (id.startsWith('antigravity-oauth:')) platforms.add('antigravity');
  }
  return Array.from(platforms);
}

export function configureAcpRuntime(platform: AcpCodexPlatform) {
  window.dispatchEvent(new CustomEvent('app-path-missing', { detail: {
    app: platform === 'workbuddy' ? 'workbuddy' : 'antigravity_cli',
    retry: { kind: 'configure' }, acpRuntime: platform,
  }}));
}
