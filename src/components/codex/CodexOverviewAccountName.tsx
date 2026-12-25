import { isCodexApiKeyAccount, type CodexAccount } from '../../types/codex';

interface Props {
  account: CodexAccount;
  displayName: string;
  mask: (value: string) => string;
  className: string;
  onDoubleClick?: () => void;
}

export function CodexOverviewAccountName({ account, displayName, mask, className, onDoubleClick }: Props) {
  const name = mask(displayName);
  const email = isCodexApiKeyAccount(account) ? '' : account.email?.trim();
  const address = email && email.toLowerCase() !== displayName.trim().toLowerCase() ? mask(email) : '';
  const paired = address && address !== name;
  return (
    <span className={paired ? `${className} codex-overview-identity` : className}
      title={paired ? `${name} · ${address}` : name} onDoubleClick={onDoubleClick}>
      {paired ? <><span className="codex-overview-alias">{name}</span>
        <span className="codex-overview-email">{address}</span></> : name}
    </span>
  );
}
