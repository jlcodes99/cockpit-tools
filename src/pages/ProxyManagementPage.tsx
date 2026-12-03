import { useEffect } from 'react';
import { CodexProxyWorkspace } from '../components/codex/CodexProxyWorkspace';
import { CodexProxyWorkspaceProvider } from '../components/codex/CodexProxyWorkspaceContext';
import { useCodexAccountStore } from '../stores/useCodexAccountStore';
import { useProxyManagementNavigation } from '../utils/proxyManagementNavigation';

export default function ProxyManagementPage() {
  const { request, revision } = useProxyManagementNavigation();
  const accounts = useCodexAccountStore((state) => state.accounts);
  const fetchAccounts = useCodexAccountStore((state) => state.fetchAccounts);
  useEffect(() => { void fetchAccounts(); }, [fetchAccounts]);

  return (
    <CodexProxyWorkspaceProvider key={revision} accounts={accounts}
      accountId={request.platform === 'codex' ? request.accountId : undefined}
      initialSection={request.section}>
      <CodexProxyWorkspace platform={request.platform} accountId={request.accountId} />
    </CodexProxyWorkspaceProvider>
  );
}
