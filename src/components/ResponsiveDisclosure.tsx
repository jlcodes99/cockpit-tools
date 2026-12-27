import { Children, isValidElement, useContext, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { Ellipsis, ListFilter } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { containsWithScrollbar } from '../utils/scrollbarContainment';
import { AccountToolbarActionLimit } from './AccountOverviewToolbar';

interface ResponsiveDisclosureProps {
  children: ReactNode;
  variant?: 'actions' | 'filters' | 'settings' | 'card' | 'row';
  label?: string;
  icon?: ReactNode;
  showLabel?: boolean;
  closeOnAction?: boolean;
}

export function ResponsiveDisclosure({
  children,
  variant = 'actions',
  label,
  icon,
  showLabel = false,
  closeOnAction = false,
}: ResponsiveDisclosureProps) {
  const { t } = useTranslation();
  const toolbarActionLimit = useContext(AccountToolbarActionLimit);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const id = useId();
  const internalPointer = useRef<PointerEvent | null>(null);
  const [open, setOpen] = useState(false);
  const name = label ?? t('common.moreActions');
  const toolbarActions = toolbarActionLimit !== null && variant === 'actions';
  const actionItems = toolbarActions ? Children.toArray(children).map((child, index) => (
    <div className="account-toolbar-action" data-action-index={index} key={isValidElement(child) ? child.key : index}>{child}</div>
  )) : [];
  const overflow = toolbarActions && actionItems.length > toolbarActionLimit;
  const panelOpen = open && (!toolbarActions || overflow);

  useEscCloseTopmost(panelOpen, () => {
    setOpen(false);
    trigger.current?.focus();
  }, variant === 'row' ? panel : root);

  useEffect(() => {
    if (!panelOpen) return;
    const closeOutside = (event: PointerEvent) => {
      if (event !== internalPointer.current && event.target instanceof Node
        && !containsWithScrollbar(root.current, event.target)
        && !containsWithScrollbar(panel.current, event.target)) {
        setOpen(false);
      }
    };
    const closeOnMove = (event: Event) => {
      if (event.target instanceof Node && containsWithScrollbar(panel.current, event.target)) return;
      setOpen(false);
    };
    document.addEventListener('pointerdown', closeOutside);
    if (variant === 'row') {
      window.addEventListener('resize', closeOnMove);
      window.addEventListener('scroll', closeOnMove, true);
      panel.current?.querySelector<HTMLButtonElement>('button:not([disabled])')?.focus({ preventScroll: true });
    }
    return () => {
      document.removeEventListener('pointerdown', closeOutside);
      if (variant === 'row') {
        window.removeEventListener('resize', closeOnMove);
        window.removeEventListener('scroll', closeOnMove, true);
      }
    };
  }, [panelOpen, variant]);

  useEffect(() => {
    if (toolbarActions && !overflow) setOpen(false);
  }, [toolbarActions, overflow]);

  useLayoutEffect(() => {
    const row = variant === 'row';
    if (!panelOpen || (!row && !toolbarActions && variant !== 'settings')) return;
    const element = panel.current;
    const anchor = row ? trigger.current : trigger.current?.parentElement;
    if (!element || !anchor) return;

    function placePanel() {
      if (!element || !anchor) return;
      // A row menu is portaled to body, outside the application's direction and coordinate system.
      if (row) element.dir = getComputedStyle(anchor).direction;
      const rect = anchor.getBoundingClientRect();
      const margin = row ? 8 : 12;
      const gap = 6;
      const width = row ? element.getBoundingClientRect().width : element.offsetWidth;
      const alignLeft = row ? element.dir === 'rtl' : variant === 'settings' && toolbarActionLimit === null;
      const preferredLeft = alignLeft ? rect.left : rect.right - width;
      const left = Math.max(margin, Math.min(preferredLeft, window.innerWidth - width - margin));
      const above = rect.top - margin - gap;
      const below = window.innerHeight - rect.bottom - margin - gap;
      const openUp = below < element.scrollHeight && above > below;
      element.style.left = `${row ? left : left - rect.left}px`;
      element.style.right = 'auto';
      const adjacent = `calc(100% + ${gap}px)`;
      element.style.top = openUp ? 'auto' : row ? `${rect.bottom + gap}px` : adjacent;
      element.style.bottom = !openUp ? 'auto' : row ? `${window.innerHeight - rect.top + gap}px` : adjacent;
      element.style.maxHeight = `${Math.max(0, openUp ? above : below)}px`;
    }

    placePanel();
    if (row) return; // Row menus close on resize and outside scrolling.
    window.addEventListener('resize', placePanel);
    return () => window.removeEventListener('resize', placePanel);
  }, [panelOpen, toolbarActions, variant, toolbarActionLimit]);

  if (toolbarActionLimit !== null && variant === 'filters') return <>{children}</>;

  const portalOpen = variant === 'row' && panelOpen;
  const content = (
    <div
      ref={panel}
      id={id}
      className={portalOpen ? 'responsive-disclosure-row-popup' : 'responsive-disclosure-panel'}
      data-open={panelOpen}
      inert={toolbarActions && !panelOpen ? true : undefined}
      onClick={portalOpen || closeOnAction ? (event) => {
        if (event.target instanceof Element && event.target.closest('button')) {
          event.stopPropagation();
          const anchor = trigger.current;
          if (anchor?.isConnected && event.currentTarget.contains(document.activeElement)) {
            anchor.focus({ preventScroll: true });
          }
          setOpen(false);
        }
      } : undefined}
    >
      {toolbarActions ? actionItems.slice(toolbarActionLimit) : children}
    </div>
  );

  const triggerButton = (
    <button
      ref={trigger}
      type="button"
      className={`btn btn-secondary responsive-disclosure-trigger${showLabel ? '' : ' icon-only'}`}
      aria-label={name}
      title={name}
      aria-controls={id}
      aria-expanded={panelOpen}
      onClick={() => setOpen(value => !value)}
    >
      {icon ?? (variant === 'filters' ? <ListFilter size={16} /> : <Ellipsis size={16} />)}
      {showLabel && <span>{name}</span>}
    </button>
  );

  return (
    <div
      className={`responsive-disclosure responsive-disclosure--${variant}${toolbarActions ? ' account-toolbar-actions' : ''}`}
      ref={root}
      onPointerDown={(event) => { internalPointer.current = event.nativeEvent; }}
    >
      {toolbarActions ? (
        <>
          {actionItems.slice(0, toolbarActionLimit)}
          <div className="account-toolbar-more" data-visible={overflow} inert={!overflow ? true : undefined}>
            {triggerButton}
            {content}
          </div>
        </>
      ) : triggerButton}
      {!toolbarActions && (portalOpen ? createPortal(content, document.body) : content)}
    </div>
  );
}
