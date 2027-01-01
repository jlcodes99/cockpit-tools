import type { ReactNode } from 'react';
import { Building2, ChevronRight, FilePenLine, KeyRound, Link2, Link2Off, Plus, RefreshCw, UserRound } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { CodexAccount } from '../../types/codex';
import { canUseCodexAccountProxy } from '../../utils/codexAccountProxy';
import { workspaceMessage } from '../workspace/workspaceAccountModel';
import { CodexAccountProxyButton } from './CodexAccountProxyButton';
import { CodexCardPopover } from './CodexCardPopover';
import { CodexCardInlineValues } from './CodexCardInlineValues';

interface Props {
  account: CodexAccount;
  name: string;
  plan: ReactNode;
  summary: string;
  apiKey: boolean;
  mask: (text: string) => string;
  tags: string[];
  member: boolean;
  canJoin: boolean;
  busyAccountId: string | null;
  join: () => void;
  remove: () => void;
  hasNote: boolean;
  editNote: () => void;
  reset: ReactNode;
  classic?: boolean;
  note?: ReactNode;
  children: ReactNode;
}

export function CodexCardHeading({
  account, name, plan, summary, apiKey, mask, tags, member, canJoin,
  busyAccountId, join, remove, hasNote, editNote, reset, classic, note, children,
}: Props) {
  const { t } = useTranslation();
  const context = workspaceMessage(summary, mask) || t('codex.card.profile');
  const Icon = apiKey ? KeyRound : summary === t('codex.account.personal') ? UserRound : Building2;
  const noteTitle = t(hasNote ? 'codex.accountNote.short' : 'codex.accountNote.emptyTitle');
  const busy = busyAccountId === account.id;
  const showProxy = canUseCodexAccountProxy(account);
  const poolIcon = busy ? <RefreshCw size={15} className="loading-spinner" /> : member
    ? <Link2 size={15} /> : <Plus size={15} />;
  const poolText = t(member ? 'codex.card.joined' : 'codex.card.join');
  const poolLabel = member ? poolText + ' · ' + t('workspaceUi.serviceAccounts') : t('codex.localAccess.entryAction');
  if (classic) return <>
    <div className="account-sub-line">
      {!apiKey && context && <span className="codex-login-subline" title={context}>{context}</span>}
      {(member || canJoin) && <button type="button"
        className={'group-account-badge ' + (member ? 'codex-local-access-inline-remove' : 'codex-local-access-inline-add')}
        onClick={event => { event.stopPropagation(); if (member) remove(); else join(); }}
        disabled={busyAccountId !== null}>
        {busy ? <RefreshCw size={11} className="loading-spinner" /> : <Link2 size={11} />}
        {t(member ? 'codex.localAccess.removeAction' : 'codex.localAccess.entryAction')}
      </button>}
      {note}
      {reset}
      {showProxy && <CodexAccountProxyButton account={account} />}
    </div>
    {children}
    {tags.length > 0 && <div className="card-tags">
      {tags.slice(0, 8).map((tag, i) => <span key={i} className="tag-pill" title={tag}>{tag}</span>)}
      {tags.length > 8 && <span className="tag-pill more" title={tags.slice(8).join(' · ')}>+{tags.length - 8}</span>}
    </div>}
  </>;
  return <div className="codex-card-heading">
    <div className="codex-card-context">
      <CodexCardPopover className="codex-card-identity" heading={mask(name)} badge={plan}
        label={context + ' · ' + t('codex.card.profile')}
        trigger={<>
          <Icon size={15} /><span>{context}</span><ChevronRight className="codex-card-chevron" size={13} />
          {tags.length > 0 && <CodexCardInlineValues kind="tags" values={tags} />}
        </>}>
        <strong className="codex-card-context-name" title={context}>{context}</strong>
        {tags.length > 0 && <div className="workspace-detail-tags">
          {tags.map((tag, i) => <span key={i} className="tag-pill" title={tag}>{tag}</span>)}
        </div>}
        {children}
      </CodexCardPopover>
    </div>
    {(member || canJoin || showProxy || !apiKey || reset) && (
      <div className="codex-card-shortcuts">
        {member ? (
          <CodexCardPopover className="codex-card-shortcut is-active" heading={mask(name)} badge={plan}
            label={poolLabel} disabled={busyAccountId !== null}
            trigger={<>{poolIcon}<span>{poolText}</span></>}>
            <button type="button" className="codex-card-pool-remove" onClick={remove} disabled={busyAccountId !== null}>
              <Link2Off size={15} />{t('codex.card.leave')}
            </button>
          </CodexCardPopover>
        ) : canJoin && (
          <button type="button" className="codex-card-shortcut" title={poolLabel} aria-label={poolLabel}
            disabled={busyAccountId !== null} onClick={join}>
            {poolIcon}<span>{poolText}</span>
          </button>
        )}
        {showProxy && <CodexAccountProxyButton account={account} cardShortcut />}
        {!apiKey && (
          <button type="button" className={`codex-card-shortcut${hasNote ? ' is-active' : ''}`}
            onClick={editNote} title={noteTitle} aria-label={noteTitle}>
            <FilePenLine size={15} /><span>{t('codex.accountNote.otherNoteShort')}</span>
          </button>
        )}
        {reset}
      </div>
    )}
  </div>;
}
