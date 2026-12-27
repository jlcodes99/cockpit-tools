import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowUpRight, Search, Users, X } from 'lucide-react';
import { rankWorkspaceTargets, recordWorkspaceVisit, workspaceVisits, type VisitScope } from './workspaceVisits';

export interface JumpTarget {
  id: string;
  label: string;
  icon: ReactNode;
  group: string;
  terms?: string[];
  searchOnly?: boolean;
  currentPage?: boolean;
  active?: boolean;
  open: () => void;
}

interface JumpProps {
  targets: JumpTarget[];
  scope?: VisitScope;
  prefix?: string;
  title?: string;
  onClose: () => void;
  onSearch?: (text: string) => void;
}

export function WorkspaceJump({ targets, onClose, onSearch, title, scope, prefix = '' }: JumpProps) {
  const { t } = useTranslation();
  const id = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  // Keep ranking stable for the lifetime of the open dialog, even when the clock or usage changes.
  const [snapshot] = useState(() => ({
    visits: scope && !prefix ? workspaceVisits(scope) : new Map(),
    time: Date.now(),
    order: targets.map(item => item.id),
  }));
  const available = new Map(targets.map(item => [item.id, item]));
  const { results, headings } = rankWorkspaceTargets(
    snapshot.order.flatMap(key => available.get(key) ?? []), query, snapshot.visits, snapshot.time,
  );
  const hint = title ?? t(onSearch ? 'workspaceUi.jumpHint' : 'workspaceUi.remoteJumpHint');
  if (onSearch && query.trim()) {
    results.push({
      id: 'search-accounts', label: t('workspaceUi.searchInWorkspace'), group: t('workspaceUi.library'),
      icon: <Users size={17} />, open: () => onSearch(query.trim()),
    });
  }
  const current = Math.min(index, results.length - 1);

  useModalFocusTrap(dialog, true, false);
  useEscCloseTopmost(true, onClose, dialog);
  useLayoutEffect(() => {
    const el = dialog.current!;
    el.showModal();
    input.current?.focus();
    return () => el.close();
  }, []);
  useEffect(() => {
    if (current >= 0) document.getElementById(`${id}-${current}`)?.scrollIntoView({ block: 'nearest' });
  }, [id, current, query]);

  function select(target: JumpTarget) {
    dialog.current?.close();
    onClose();
    target.open();
    if (scope && !target.active) recordWorkspaceVisit(scope, prefix + target.id);
  }
  function navigate(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || !results.length) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      setIndex((current + (event.key === 'ArrowDown' ? 1 : -1) + results.length) % results.length);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      select(results[current]);
    }
  }

  return (
    <dialog className="modal workspace-jump" ref={dialog} aria-modal="true" aria-label={title ?? t('workspaceUi.jump')}
      onCancel={event => { event.preventDefault(); onClose(); }}>
      <div className="workspace-jump-head">
        <Search size={19} aria-hidden />
        <input ref={input} type="text" role="combobox" aria-expanded="true" aria-controls={id}
          aria-autocomplete="list" aria-activedescendant={current >= 0 ? `${id}-${current}` : undefined}
          placeholder={hint} aria-label={hint} autoComplete="off"
          value={query} onChange={event => { setQuery(event.target.value); setIndex(0); }} onKeyDown={navigate} />
        <button type="button" className="workspace-icon-btn" onClick={onClose}
          aria-label={t('common.close')} title={t('common.close')}><X size={17} /></button>
      </div>
      <div id={id} className="modal-body workspace-jump-results" role="listbox" aria-label={title ?? t('workspaceUi.jump')}>
        {results.map((item, i) => (
          <Fragment key={item.id}>
            {headings.has(item.id) && (
              <div className="workspace-jump-section" role="presentation">{t('workspaceUi.' + headings.get(item.id))}</div>
            )}
            <button id={`${id}-${i}`} type="button" className="workspace-jump-item"
              role="option" aria-selected={current === i} aria-current={item.active ? 'page' : undefined}
              tabIndex={-1} aria-label={item.label + (item.group ? ' · ' + item.group : '')}
              onClick={() => select(item)} onMouseMove={() => { if (i !== current) setIndex(i); }}>
              {item.icon}
              <span className="workspace-truncate" onMouseEnter={event => {
                const label = event.currentTarget;
                label.title = label.scrollWidth > label.clientWidth ? item.label : '';
              }}>{item.label}</span>
              <span className="workspace-truncate workspace-jump-group" title={item.group}>{item.group}</span>
              <ArrowUpRight size={15} />
            </button>
          </Fragment>
        ))}
        {!results.length && <p role="status" className="workspace-jump-empty">{t('workspaceUi.noMatches')}</p>}
      </div>
    </dialog>
  );
}
