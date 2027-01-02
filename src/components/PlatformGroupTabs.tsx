import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from 'react';
import { useTranslation } from 'react-i18next';
import { Plus } from 'lucide-react';
import { orderGroupsByIds, type AccountGroup } from '../services/platformGroupService';

const DRAG_THRESHOLD_PX = 5;

export interface GroupTabSlot {
  id: string;
  left: number;
  width: number;
  centerX: number;
}

/**
 * Resolves the target slot index while dragging a tab horizontally across static start slots.
 * Comparing the dragged center against unshifted slot centers prevents oscillation across uneven widths.
 */
export function computeGroupTabTargetIndex(
  slots: readonly GroupTabSlot[],
  sourceIndex: number,
  draggedCenterX: number,
): number {
  if (sourceIndex < 0 || sourceIndex >= slots.length || slots.length < 2) {
    return sourceIndex;
  }
  let target = sourceIndex;
  while (target > 0 && draggedCenterX < slots[target - 1].centerX) {
    target -= 1;
  }
  while (target < slots.length - 1 && draggedCenterX > slots[target + 1].centerX) {
    target += 1;
  }
  return target;
}

/** Computes the CSS horizontal translate offset (px) for each non-dragged tab during preview. */
export function computeGroupTabShiftPx(
  slotIndex: number,
  sourceIndex: number,
  targetIndex: number,
  sourceSpanPx: number,
): number {
  if (sourceIndex === targetIndex || slotIndex === sourceIndex || sourceSpanPx <= 0) {
    return 0;
  }
  if (sourceIndex < targetIndex && slotIndex > sourceIndex && slotIndex <= targetIndex) {
    return -sourceSpanPx;
  }
  if (targetIndex < sourceIndex && slotIndex >= targetIndex && slotIndex < sourceIndex) {
    return sourceSpanPx;
  }
  return 0;
}

/** Returns a new ordered ID array after moving `sourceId` to `targetIndex`. */
export function reorderGroupTabIds(
  orderedIds: readonly string[],
  sourceId: string,
  targetIndex: number,
): string[] {
  const sourceIndex = orderedIds.indexOf(sourceId);
  if (
    sourceIndex < 0
    || targetIndex < 0
    || targetIndex >= orderedIds.length
    || sourceIndex === targetIndex
  ) {
    return [...orderedIds];
  }
  const next = [...orderedIds];
  const [moved] = next.splice(sourceIndex, 1);
  next.splice(targetIndex, 0, moved);
  return next;
}

function doesGroupOrderMatch<T extends { id: string }>(
  groups: readonly T[],
  orderIds: readonly string[],
): boolean {
  return (
    groups.length === orderIds.length
    && groups.every((group, index) => group.id === orderIds[index])
  );
}

interface DragSlot extends GroupTabSlot {
  element: HTMLElement;
}

interface TabDragSession {
  pointerId: number;
  sourceId: string;
  source: HTMLElement;
  tablist: HTMLElement;
  startX: number;
  startY: number;
  tablistOriginLeft: number;
  active: boolean;
  slots: DragSlot[];
  sourceIndex: number;
  targetIndex: number;
  gapPx: number;
  orderedIds: string[];
}

export interface PlatformGroupTabsProps {
  groups: AccountGroup[];
  activeGroupId: string | null;
  onSelectGroup: (groupId: string | null) => void;
  onOpenManage: () => void;
  onReorderGroups?: (orderedGroupIds: string[]) => void | Promise<void>;
  /** 账号列表，用于计算各分组实际账号匹配数量 */
  accounts?: Array<{ id: string }>;
  totalCount?: number;
  showUngrouped?: boolean;
}

export function PlatformGroupTabs({
  groups,
  activeGroupId,
  onSelectGroup,
  onOpenManage,
  onReorderGroups,
  accounts,
  showUngrouped = false,
  totalCount,
}: PlatformGroupTabsProps) {
  const { t } = useTranslation();
  const [optimisticOrderIds, setOptimisticOrderIds] = useState<string[] | null>(null);
  const [draggingGroupId, setDraggingGroupId] = useState<string | null>(null);
  const tablistRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<TabDragSession | null>(null);
  const suppressClickRef = useRef(false);
  const clickResetTimerRef = useRef<number | undefined>(undefined);
  const onReorderRef = useRef(onReorderGroups);
  onReorderRef.current = onReorderGroups;

  const syncedOptimisticOrderIds = useMemo(() => {
    if (!optimisticOrderIds) return null;
    if (doesGroupOrderMatch(groups, optimisticOrderIds)) return null;
    return optimisticOrderIds;
  }, [groups, optimisticOrderIds]);

  const orderedGroups = useMemo(
    () => (syncedOptimisticOrderIds ? orderGroupsByIds(groups, syncedOptimisticOrderIds) : groups),
    [groups, syncedOptimisticOrderIds],
  );
  const orderedIds = useMemo(() => orderedGroups.map((group) => group.id), [orderedGroups]);
  const orderKey = orderedIds.join('\u0000');
  const reorderEnabled = Boolean(onReorderGroups) && orderedGroups.length > 1;

  useEffect(() => {
    if (!syncedOptimisticOrderIds && optimisticOrderIds !== null) {
      setOptimisticOrderIds(null);
    }
  }, [syncedOptimisticOrderIds, optimisticOrderIds]);

  useEffect(() => {
    let rafId: number | null = null;
    let latestClientX = 0;

    const resetVisuals = (session: TabDragSession) => {
      for (const slot of session.slots) {
        slot.element.style.removeProperty('transform');
      }
      session.source.style.removeProperty('transform');
      session.tablist.classList.remove('is-sorting');
      if (session.active) {
        // Flush layout synchronously so clearing preview transforms never animates back on drop.
        session.tablist.getBoundingClientRect();
      }
      try {
        if (session.source.hasPointerCapture?.(session.pointerId)) {
          session.source.releasePointerCapture(session.pointerId);
        }
      } catch {
        /* Capture may already be released. */
      }
    };

    const finishSession = (shouldSuppressClick: boolean) => {
      const session = dragRef.current;
      dragRef.current = null;
      if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
      if (!session) return;
      resetVisuals(session);
      setDraggingGroupId(null);
      if (shouldSuppressClick) {
        suppressClickRef.current = true;
        window.clearTimeout(clickResetTimerRef.current);
        clickResetTimerRef.current = window.setTimeout(() => {
          suppressClickRef.current = false;
        }, 0);
      }
    };

    const applyDragFrame = () => {
      rafId = null;
      const session = dragRef.current;
      if (!session?.active) return;

      const sourceSlot = session.slots[session.sourceIndex];
      const firstSlot = session.slots[0];
      const lastSlot = session.slots[session.slots.length - 1];
      if (!sourceSlot || !firstSlot || !lastSlot) return;

      const listRect = session.tablist.getBoundingClientRect();
      const rawDx = latestClientX - session.startX + session.tablistOriginLeft - listRect.left;
      const minDx = firstSlot.left - sourceSlot.left;
      const maxDx = lastSlot.left + lastSlot.width - (sourceSlot.left + sourceSlot.width);
      const clampedDx = Math.max(minDx, Math.min(maxDx, rawDx));

      session.source.style.transform = `translate3d(${clampedDx}px, 0, 0) scale(1.03)`;

      const draggedCenterX = sourceSlot.centerX + clampedDx;
      const nextTarget = computeGroupTabTargetIndex(
        session.slots,
        session.sourceIndex,
        draggedCenterX,
      );
      if (nextTarget !== session.targetIndex) {
        session.targetIndex = nextTarget;
        const spanPx = sourceSlot.width + session.gapPx;
        for (let i = 0; i < session.slots.length; i += 1) {
          if (i === session.sourceIndex) continue;
          const shiftPx = computeGroupTabShiftPx(
            i,
            session.sourceIndex,
            nextTarget,
            spanPx,
          );
          if (shiftPx !== 0) {
            session.slots[i].element.style.transform = `translate3d(${shiftPx}px, 0, 0)`;
          } else {
            session.slots[i].element.style.removeProperty('transform');
          }
        }
      }
    };

    const handlePointerMove = (event: PointerEvent) => {
      const session = dragRef.current;
      if (!session || event.pointerId !== session.pointerId) return;
      if (event.buttons === 0) {
        finishSession(session.active);
        return;
      }

      if (!session.active) {
        const moved = Math.hypot(event.clientX - session.startX, event.clientY - session.startY);
        if (moved < DRAG_THRESHOLD_PX) return;

        const listRect = session.tablist.getBoundingClientRect();
        const tabElements = new Map(
          Array.from(session.tablist.querySelectorAll<HTMLElement>('[data-group-tab-id]')).map(
            (el) => [el.dataset.groupTabId, el],
          ),
        );
        const slots: DragSlot[] = [];
        for (const id of session.orderedIds) {
          const element = tabElements.get(id);
          if (!element) continue;
          const rect = element.getBoundingClientRect();
          const left = rect.left - listRect.left;
          slots.push({
            id,
            element,
            left,
            width: rect.width,
            centerX: left + rect.width / 2,
          });
        }
        const sourceIndex = slots.findIndex((slot) => slot.id === session.sourceId);
        if (slots.length < 2 || sourceIndex < 0) {
          finishSession(false);
          return;
        }
        session.active = true;
        session.slots = slots;
        session.sourceIndex = sourceIndex;
        session.targetIndex = sourceIndex;
        session.gapPx = slots.length >= 2
          ? Math.max(0, slots[1].left - (slots[0].left + slots[0].width))
          : 4;
        session.tablistOriginLeft = listRect.left;
        session.tablist.classList.add('is-sorting');
        setDraggingGroupId(session.sourceId);
        try {
          session.source.setPointerCapture?.(session.pointerId);
        } catch {
          /* Pointer capture is optional in tests. */
        }
      }

      event.preventDefault();
      latestClientX = event.clientX;
      if (rafId === null) {
        rafId = window.requestAnimationFrame(applyDragFrame);
      }
    };

    const handlePointerUp = (event: PointerEvent) => {
      const session = dragRef.current;
      if (!session || event.pointerId !== session.pointerId) return;
      const wasActive = session.active;
      const sourceId = session.sourceId;
      const sourceIndex = session.sourceIndex;
      const targetIndex = session.targetIndex;
      const baseIds = session.orderedIds;

      finishSession(wasActive);

      if (wasActive && targetIndex !== sourceIndex) {
        const nextOrderedIds = reorderGroupTabIds(baseIds, sourceId, targetIndex);
        setOptimisticOrderIds(nextOrderedIds);
        Promise.resolve(onReorderRef.current?.(nextOrderedIds)).catch(() => {
          setOptimisticOrderIds(null);
        });
      }
    };

    const handlePointerCancel = (event: PointerEvent) => {
      const session = dragRef.current;
      if (!session || event.pointerId !== session.pointerId) return;
      finishSession(false);
    };

    const handleBlur = () => {
      if (dragRef.current) finishSession(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && dragRef.current) {
        event.preventDefault();
        finishSession(false);
      }
    };

    window.addEventListener('pointermove', handlePointerMove, { passive: false });
    window.addEventListener('pointerup', handlePointerUp);
    window.addEventListener('pointercancel', handlePointerCancel);
    window.addEventListener('blur', handleBlur);
    window.addEventListener('keydown', handleKeyDown);
    return () => {
      finishSession(false);
      window.removeEventListener('pointermove', handlePointerMove);
      window.removeEventListener('pointerup', handlePointerUp);
      window.removeEventListener('pointercancel', handlePointerCancel);
      window.removeEventListener('blur', handleBlur);
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [orderKey]);

  useEffect(() => {
    return () => {
      window.clearTimeout(clickResetTimerRef.current);
    };
  }, []);

  const handleGroupPointerDown = (
    event: ReactPointerEvent<HTMLButtonElement>,
    groupId: string,
  ) => {
    if (
      !reorderEnabled
      || event.button !== 0
      || !event.isPrimary
      || event.pointerType === 'touch'
    ) {
      return;
    }
    const tablist = tablistRef.current;
    if (!tablist) return;

    dragRef.current = {
      pointerId: event.pointerId,
      sourceId: groupId,
      source: event.currentTarget,
      tablist,
      startX: event.clientX,
      startY: event.clientY,
      tablistOriginLeft: 0,
      active: false,
      slots: [],
      sourceIndex: -1,
      targetIndex: -1,
      gapPx: 4,
      orderedIds,
    };
  };

  const allCount = totalCount !== undefined ? totalCount : (accounts ? accounts.length : 0);

  const allLabel = t('accounts.filters.all', '全部');
  const { groupOptions, ungrouped } = useMemo(() => {
    const live = accounts && new Set(accounts.map(account => account.id));
    const remaining = showUngrouped && live ? new Set(live) : undefined;
    const groupOptions = orderedGroups.map(group => {
      const ids = new Set(group.accountIds);
      let count = 0;
      for (const id of ids) {
        if (!live || live.has(id)) count++;
        remaining?.delete(id);
      }
      return { value: group.id, label: group.name, count };
    });
    return { groupOptions, ungrouped: remaining?.size ?? 0 };
  }, [accounts, orderedGroups, showUngrouped]);
  const ungroupedActive = activeGroupId === '__ungrouped__';

  return (
    <div className="account-group-tabs-container">
      <div className="account-group-tabs" role="tablist" ref={tablistRef}>
        <button
          type="button"
          role="tab"
          aria-selected={activeGroupId === null}
          className={`account-group-tab ${activeGroupId === null ? 'active' : ''}`}
          onClick={() => onSelectGroup(null)}
        >
          <span className="account-group-tab-name">{allLabel}</span>
          <span className="account-group-tab-badge">{allCount}</span>
        </button>

        {showUngrouped && (ungroupedActive || (groupOptions.length > 0 && ungrouped > 0)) && (
          <button
            type="button"
            role="tab"
            aria-selected={ungroupedActive}
            className={`account-group-tab ${ungroupedActive ? 'active' : ''}`}
            onClick={() => onSelectGroup('__ungrouped__')}
            title={t('accounts.groups.ungrouped')}
          >
            <span className="account-group-tab-name">{t('accounts.groups.ungrouped')}</span>
            <span className="account-group-tab-badge">{ungrouped}</span>
          </button>
        )}

        {groupOptions.map(({ value, label, count }) => {
          const isActive = activeGroupId === value;
          const isDragging = draggingGroupId === value;
          return (
            <button
              key={value}
              type="button"
              role="tab"
              aria-selected={isActive}
              data-group-tab-id={value}
              className={`account-group-tab ${isActive ? 'active' : ''} ${isDragging ? 'is-dragging' : ''}`}
              onPointerDown={(event) => handleGroupPointerDown(event, value)}
              onClick={() => {
                if (suppressClickRef.current) {
                  suppressClickRef.current = false;
                  return;
                }
                onSelectGroup(value);
              }}
              title={label}
            >
              <span className="account-group-tab-name">{label}</span>
              <span className="account-group-tab-badge">{count}</span>
            </button>
          );
        })}
      </div>
      <button
        type="button"
        className="account-group-tab-manage-btn"
        onClick={onOpenManage}
        title={t('accounts.groups.manageTitle', '分组管理')}
        aria-label={t('accounts.groups.manageTitle', '分组管理')}
      >
        <Plus size={14} />
      </button>
    </div>
  );
}
