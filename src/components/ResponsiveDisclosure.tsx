import { Children, isValidElement, useContext, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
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
}

export function ResponsiveDisclosure({
  children,
  variant = 'actions',
  label,
  icon,
  showLabel = false,
}: ResponsiveDisclosureProps) {
  const { t } = useTranslation();
  const toolbarActionLimit = useContext(AccountToolbarActionLimit);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const id = useId();
  const internalPointer = useRef<PointerEvent | null>(null);
  const [open, setOpen] = useState(false);
  const [rowPosition, setRowPosition] = useState<CSSProperties>();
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
    if (!panelOpen || (!toolbarActions && variant !== 'settings')) return;
    const element = panel.current;
    const anchor = trigger.current?.parentElement;
    if (!element || !anchor) return;

    function placePanel() {
      if (!element || !anchor) return;
      const rect = anchor.getBoundingClientRect();
      const margin = 12;
      const gap = 6;
      const width = element.offsetWidth;
      const preferredLeft = variant === 'settings' && toolbarActionLimit === null
        ? rect.left
        : rect.right - width;
      const left = Math.max(margin, Math.min(preferredLeft, window.innerWidth - width - margin));
      const above = rect.top - margin - gap;
      const below = window.innerHeight - rect.bottom - margin - gap;
      const openUp = below < element.scrollHeight && above > below;
      element.style.left = `${left - rect.left}px`;
      element.style.right = 'auto';
      element.style.top = openUp ? 'auto' : `calc(100% + ${gap}px)`;
      element.style.bottom = openUp ? `calc(100% + ${gap}px)` : 'auto';
      element.style.maxHeight = `${Math.max(0, openUp ? above : below)}px`;
    }

    placePanel();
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
      style={portalOpen ? rowPosition : undefined}
      onClick={portalOpen ? (event) => {
        if (event.target instanceof Element && event.target.closest('button')) {
          event.stopPropagation();
          const rowTrigger = trigger.current;
          if (rowTrigger?.isConnected && event.currentTarget.contains(document.activeElement)) {
            rowTrigger.focus({ preventScroll: true });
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
      onClick={(event) => {
        if (variant === 'row' && !open) {
          const rect = event.currentTarget.getBoundingClientRect();
          const below = window.innerHeight - rect.bottom;
          setRowPosition({
            right: Math.max(8, window.innerWidth - Math.max(rect.right, 216)),
            ...(below >= 220
              ? { top: rect.bottom + 6, maxHeight: below - 14 }
              : { bottom: window.innerHeight - rect.top + 6, maxHeight: rect.top - 14 }),
          });
        }
        setOpen(value => !value);
      }}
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
