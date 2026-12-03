import type { Account } from '../../types/account';
import { antigravityProxyApi } from '../../services/antigravityProxyService';
import { useAntigravityProxyStore } from '../../stores/useAntigravityProxyStore';
import { PlatformAccountProxyDialog } from '../codex/PlatformAccountProxyDialog';
import { useCodexProxyAccountName } from '../codex/useCodexProxyExitEditor';

export function AntigravityProxyAccountDialog({
  account, onClose, onGoResources,
}: { account: Account; onClose(): void; onGoResources?(): void }) {
  const displayName = useCodexProxyAccountName();
  const accept = useAntigravityProxyStore((state) => state.accept);
  return <PlatformAccountProxyDialog accountId={account.id}
    accountName={displayName({ id: account.id, email: account.email, account_name: account.name })}
    api={antigravityProxyApi} onSaved={accept} onClose={onClose} onGoResources={onGoResources} antigravity />;
}
