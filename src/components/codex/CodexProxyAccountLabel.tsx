import type { CodexAccount } from '../../types/codex';
import { CodexAccountPlanBadge } from './CodexAccountPlanBadge';

/** Both visible text and the tooltip use the privacy-formatted account label. */
export function CodexProxyAccountLabel({ account, name }: { account: CodexAccount; name: string }) {
  return (
    <span className="codex-proxy-accounts-identity">
      <span className="codex-proxy-accounts-name" title={name}>{name}</span>
      {account.id !== '__api_service__' && <CodexAccountPlanBadge account={account} />}
    </span>
  );
}
