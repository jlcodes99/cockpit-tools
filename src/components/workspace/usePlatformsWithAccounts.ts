import { useMemo } from 'react';
import type { PlatformId } from '../../types/platform';
import { getTraeAccountPlatformId } from '../../types/trae';
import { useTraeAccountStore } from '../../stores/useTraeAccountStore';
import { useAccountStore } from '../../stores/useAccountStore';
import { useGeminiAccountStore } from '../../stores/useGeminiAccountStore';
import { useCodexAccountStore } from '../../stores/useCodexAccountStore';
import { useClaudeAccountStore } from '../../stores/useClaudeAccountStore';
import { useZedAccountStore } from '../../stores/useZedAccountStore';
import { useGitHubCopilotAccountStore } from '../../stores/useGitHubCopilotAccountStore';
import { useWindsurfAccountStore } from '../../stores/useWindsurfAccountStore';
import { useKiroAccountStore } from '../../stores/useKiroAccountStore';
import { useCursorAccountStore } from '../../stores/useCursorAccountStore';
import { useGrokAccountStore } from '../../stores/useGrokAccountStore';
import { useCodebuddyAccountStore } from '../../stores/useCodebuddyAccountStore';
import { useCodebuddyCliLoginStore } from '../../stores/useCodebuddyCliLoginStore';
import { useCodebuddyCnAccountStore } from '../../stores/useCodebuddyCnAccountStore';
import { useQoderAccountStore } from '../../stores/useQoderAccountStore';
import { useQoderCnAccountStore } from '../../stores/useQoderCnAccountStore';
import { useZcodeAccountStore } from '../../stores/useZcodeAccountStore';
import { useT3codeAccountStore } from '../../stores/useT3codeAccountStore';
import { useWorkbuddyAccountStore } from '../../stores/useWorkbuddyAccountStore';
import { useWorkbuddyAiAccountStore } from '../../stores/useWorkbuddyAiAccountStore';
import { useMinimaxCodeAccountStore } from '../../stores/useMinimaxCodeAccountStore';

// Subscribe only to presence. Quota refreshes and account edits don't rebuild navigation.
const hasAccounts = (state: { accounts: readonly unknown[] }) => state.accounts.length > 0;

export function usePlatformsWithAccounts(): ReadonlySet<PlatformId> {
  const trae = useTraeAccountStore(state => state.accounts);
  const variants = useMemo(() => new Set(trae.map(getTraeAccountPlatformId)), [trae]);
  const available = new Set<PlatformId>(variants);
  if (useAccountStore(hasAccounts)) available.add('antigravity');
  if (useGeminiAccountStore(hasAccounts)) available.add('gemini_desktop');
  if (useCodexAccountStore(hasAccounts)) available.add('codex');
  if (useClaudeAccountStore(hasAccounts)) available.add('claude_manager');
  if (useZedAccountStore(hasAccounts)) available.add('zed');
  if (useGitHubCopilotAccountStore(hasAccounts)) available.add('github-copilot');
  if (useWindsurfAccountStore(hasAccounts)) available.add('windsurf');
  if (useKiroAccountStore(hasAccounts)) available.add('kiro');
  if (useCursorAccountStore(hasAccounts)) available.add('cursor');
  if (useGrokAccountStore(hasAccounts)) available.add('grok');
  if (useCodebuddyAccountStore(hasAccounts)) available.add('codebuddy');
  if (useCodebuddyCliLoginStore(hasAccounts)) available.add('codebuddy_cli');
  if (useCodebuddyCnAccountStore(hasAccounts)) available.add('codebuddy_cn');
  if (useQoderAccountStore(hasAccounts)) available.add('qoder');
  if (useQoderCnAccountStore(hasAccounts)) available.add('qoder_cn');
  if (useZcodeAccountStore(hasAccounts)) available.add('zcode');
  if (useT3codeAccountStore(hasAccounts)) available.add('t3code');
  if (useWorkbuddyAccountStore(hasAccounts)) available.add('workbuddy');
  if (useWorkbuddyAiAccountStore(hasAccounts)) available.add('workbuddy_ai');
  if (useMinimaxCodeAccountStore(hasAccounts)) available.add('minimaxcode');
  if (available.has('antigravity')) available.add('antigravity_ide');
  return available;
}
