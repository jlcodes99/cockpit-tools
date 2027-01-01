import { Pin, Snowflake } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { isCodexApiKeyAccount, type CodexAccount } from '../../types/codex';

export function CodexPinnedIndicator() {
  const { t } = useTranslation();
  const label = t('common.quickActions.pinned');
  return <span className="codex-pinned-indicator" title={label} role="img" aria-label={label}>
    <Pin size={12} aria-hidden="true" />
  </span>;
}

export function CodexFrozenIndicator() {
  const { t } = useTranslation();
  const label = t('codex.freeze.badge');
  const tooltip = t('codex.freeze.tooltip');
  return <span className="codex-frozen-indicator" title={tooltip} role="img" aria-label={label}>
    <Snowflake size={12} aria-hidden="true" />
  </span>;
}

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
      {account.pinned && <CodexPinnedIndicator />}
      {account.frozen && <CodexFrozenIndicator />}
      {paired ? <><span className="codex-overview-alias">{name}</span>
        <span className="codex-overview-email">{address}</span></> : name}
    </span>
  );
}
