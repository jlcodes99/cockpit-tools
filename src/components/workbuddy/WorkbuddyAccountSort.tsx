import { DialogSurface } from '../DialogFrame';
import { useEffect, useMemo, useRef, useState } from 'react';
import { ArrowDown, ArrowDownWideNarrow, ArrowUp, GripVertical, ListOrdered, X } from 'lucide-react';
import type { UseProviderAccountsPageReturn } from '../../hooks/useProviderAccountsPage';
import type { WorkbuddyAccount } from '../../types/codebuddy-suite';
import { getAccountDisplayEmail } from '../../utils/codebuddy-suite/quota-model';
import { getCodebuddySuitePlanBadge } from '../../presentation/codebuddyPlanBadge';
import { saveDurableUiSetting, readDurableUiSetting } from '../../utils/durableUiSettings';
import { readUserMemoryList, restoreUserMemoryList, subscribeUserMemory, USER_MEMORY_LISTS } from '../../utils/userMemory';
import { moveWorkbuddyAccount, sortWorkbuddyAccounts, workbuddySortValue } from '../../utils/workbuddyAccountSort';
import { SingleSelectFilterDropdown } from '../SingleSelectFilterDropdown';
import { SortableLayoutItem, SortableLayoutList } from '../SortableLayoutList';
import { ModalErrorMessage } from '../ModalErrorMessage';
import './WorkbuddyAccountSort.css';

const ACTIVE = 'agtools.workbuddy.accounts.custom_sort_active.v1';
const ORDER = USER_MEMORY_LISTS.workbuddyCustomSort;
export function workbuddyDefaultSort() {
  return readDurableUiSetting(ACTIVE) === '1' ? 'custom' : 'created_at';
}

export function useWorkbuddySort(page: UseProviderAccountsPageReturn, source: WorkbuddyAccount[], currentId: string | null) {
  const { t, sortBy, sortDirection, setSortBy, setSortDirection, maskAccountText } = page;
  const [order, setOrder] = useState(() => readUserMemoryList(ORDER));
  const [open, setOpen] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [activationFailure, setActivationFailure] = useState<{ value: string; reason: string } | null>(null);
  const [orderFailure, setOrderFailure] = useState<{ value: string[]; reason: string } | null>(null);
  const activationRevision = useRef(0);
  const error = [
    activationFailure && t('workbuddy.sort.activationFailed') + ' ' + activationFailure.reason,
    orderFailure && t('workbuddy.sort.orderFailed') + ' ' + orderFailure.reason,
  ].filter(Boolean).join(' ');
  const revision = useRef(0);
  const pending = useRef(false);
  const custom = sortBy === 'custom';

  useEffect(() => {
    const sync = () => {
      if (!pending.current) setOrder(readUserMemoryList(ORDER));
    };
    sync();
    return subscribeUserMemory(sync);
  }, []);

  const accounts = useMemo(() => sortWorkbuddyAccounts(source, sortBy, sortDirection, currentId, order),
    [source, sortBy, sortDirection, currentId, order]);
  const ids = useMemo(() => accounts.map(account => account.id), [accounts]);

  function save(next: string[]) {
    if (!next.length || next === ids) return;
    const request = ++revision.current;
    pending.current = true;
    setOrderFailure(null);
    setOrder(next);
    void restoreUserMemoryList(ORDER, next).catch(reason => {
      if (request !== revision.current) return;
      setOrder(readUserMemoryList(ORDER));
      setOrderFailure({ value: next, reason: String(reason) });
    }).finally(() => {
      if (request === revision.current) pending.current = false;
    });
  }

  function saveActivation(value: string) {
    const request = ++activationRevision.current;
    setActivationFailure(null);
    void saveDurableUiSetting(ACTIVE, value, true).catch(reason => {
      if (request === activationRevision.current) {
        setActivationFailure({ value, reason: String(reason) });
      }
    });
  }

  function retryFailed() {
    if (activationFailure) saveActivation(activationFailure.value);
    if (orderFailure) save(orderFailure.value);
  }

  useEffect(() => {
    if (!open && error) page.setMessage({ tone: 'error', text: error });
  }, [open, error, page.setMessage]);

  const move = (from: string, to: string, visible = ids) => save(moveWorkbuddyAccount(ids, visible, from, to));
  const settings = t('common.shared.sort.customSettingsTooltip');
  const drag = t('common.shared.sort.dragToReorder');
  const controls = (
    <>
      <SingleSelectFilterDropdown
        value={sortBy}
        ariaLabel={t('common.shared.sortLabel')}
        icon={<ArrowDownWideNarrow size={14} />}
        options={[
          { value: 'created_at', label: t('common.shared.sort.createdAt') },
          { value: 'credits', label: t('workbuddy.credits.total') },
          { value: 'planBase', label: t('workbuddy.credits.planBase') },
          { value: 'planBonus', label: t('workbuddy.credits.planBonus') },
          { value: 'benefit', label: t('workbuddy.credits.benefit') },
          { value: 'addon', label: t('workbuddy.credits.addon') },
          { value: 'name', label: t('common.shared.sort.name') },
          { value: 'switched', label: t('accounts.lastSwitchTime') },
          { value: 'refreshed', label: t('accounts.refreshTime') },
          { value: 'custom', label: t('common.shared.sort.custom') },
        ]}
        onChange={(field) => {
          setSortBy(field);
          saveActivation(field === 'custom' ? '1' : '0');
          if (field === 'custom') setOpen(true);
        }}
      />
      <button type="button" className="btn btn-secondary icon-only sort-direction-btn"
        title={custom ? settings : sortDirection === 'desc' ? t('common.shared.sort.descTooltip') : t('common.shared.sort.ascTooltip')}
        aria-label={custom ? settings : t('common.shared.sort.toggleDirection')}
        onClick={() => custom ? setOpen(true) : setSortDirection(prev => prev === 'desc' ? 'asc' : 'desc')}>
        {custom ? <ListOrdered size={15} /> : sortDirection === 'desc' ? <ArrowDown size={15} /> : <ArrowUp size={15} />}
      </button>
      {!open && error && <button type="button" className="btn btn-secondary btn-sm"
        title={error} onClick={retryFailed}>{t('common.retry')}</button>}
    </>
  );

  const dialog = open && (
    <div className="modal-overlay">
      <DialogSurface onDismiss={dragging ? undefined : () => setOpen(false)} className="modal workbuddy-sort-modal" role="dialog" aria-modal="true" aria-label={t('common.shared.sort.customModalTitle')}>
        <div className="modal-header">
          <div>
            <h2>{t('common.shared.sort.customModalTitle')}</h2>
            <p>{t('common.shared.sort.customModalDesc')}</p>
          </div>
          <button className="modal-close" title={t('common.close')} onClick={() => setOpen(false)}><X size={18} /></button>
        </div>
        <div className="modal-body">
          {!ids.length && <p>{t('workbuddy.noAccounts')}</p>}
          <SortableLayoutList items={ids} onReorder={move} onSortingChange={setDragging}>
            {accounts.map((account, index) => {
              const name = maskAccountText(getAccountDisplayEmail(account));
              const plan = getCodebuddySuitePlanBadge('workbuddy', account);
              const credits = workbuddySortValue(account, 'credits');
              return (
                <SortableLayoutItem id={account.id} key={account.id} className="workbuddy-sort-row">
                  {handle => (
                    <>
                      <button {...handle} className="btn btn-secondary icon-only workbuddy-sort-grip" title={drag} aria-label={drag}>
                        <GripVertical size={15} />
                      </button>
                      <span>{index + 1}</span>
                      <div className="workbuddy-sort-info">
                        <div>
                          <strong title={name}>{name}</strong>
                          {account.id === currentId && <span className="workbuddy-sort-current">{t('accounts.status.current')}</span>}
                          <span className={`tier-badge account-picker-plan ${plan.className}`} title={plan.label}>{plan.label}</span>
                        </div>
                        <small>{t('workbuddy.credits.total')} · {credits?.toLocaleString(undefined, { maximumFractionDigits: 2 }) ?? '—'}</small>
                      </div>
                      <button className="btn btn-secondary icon-only" title={t('common.shared.sort.moveUp')}
                        disabled={!index} onClick={() => move(account.id, ids[index - 1])}><ArrowUp size={14} /></button>
                      <button className="btn btn-secondary icon-only" title={t('common.shared.sort.moveDown')}
                        disabled={index === ids.length - 1} onClick={() => move(account.id, ids[index + 1])}><ArrowDown size={14} /></button>
                    </>
                  )}
                </SortableLayoutItem>
              );
            })}
          </SortableLayoutList>
        </div>
        <ModalErrorMessage className="workbuddy-sort-error" message={error} />
        <div className="modal-footer">
          <button className="btn btn-secondary" disabled={!ids.length}
            onClick={() => save(sortWorkbuddyAccounts(source, 'custom', 'desc', currentId, []).map(item => item.id))}>
            {t('common.shared.sort.customReset')}
          </button>
          <button className="btn btn-primary" onClick={() => setOpen(false)}>{t('common.done')}</button>
          {error && <button type="button" className="btn btn-secondary" onClick={retryFailed}>{t('common.retry')}</button>}
        </div>
      </DialogSurface>
    </div>
  );

  const dragHandle = custom ? (id: string, items: WorkbuddyAccount[]) => (
    <WorkbuddyDragHandle title={drag} onEdit={() => setOpen(true)}
      onDropId={target => move(id, target, items.map(item => item.id))} />
  ) : undefined;
  return { accounts, controls, dialog, dragHandle };
}

function WorkbuddyDragHandle({ title, onEdit, onDropId }: {
  title: string; onEdit: () => void; onDropId: (target: string) => void;
}) {
  const target = useRef<HTMLElement | null>(null);
  const pointer = useRef<number | null>(null);
  function clear() {
    target.current?.classList.remove('workbuddy-sort-target');
    target.current = null;
  }
  useEffect(() => clear, []);
  return (
    <button type="button" className="btn btn-secondary icon-only workbuddy-sort-grip"
      title={title} aria-label={title}
      onClick={event => { if (event.detail === 0) onEdit(); }}
      onKeyDown={event => {
        if (event.key === 'Escape' && pointer.current != null) {
          event.currentTarget.releasePointerCapture(pointer.current);
          clear();
        }
      }}
      onPointerDown={event => {
        if (!event.isPrimary || event.button !== 0) return;
        pointer.current = event.pointerId;
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={event => {
        if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
        const element = document.elementFromPoint(event.clientX, event.clientY);
        const row = element?.closest<HTMLElement>('[data-reorder-id]');
        clear();
        if (row && !row.contains(event.currentTarget)) {
          target.current = row;
          row.classList.add('workbuddy-sort-target');
        }
      }}
      onPointerUp={event => {
        if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
        const id = target.current?.dataset.reorderId;
        clear();
        if (id) onDropId(id);
      }}
      onLostPointerCapture={() => { pointer.current = null; clear(); }}
      onPointerCancel={clear}>
      <GripVertical size={15} />
    </button>
  );
}
