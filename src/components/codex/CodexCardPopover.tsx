import { useId, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { containsWithScrollbar } from '../../utils/scrollbarContainment';

interface Props {
  className: string;
  trigger: ReactNode;
  label: string;
  heading: string;
  badge?: ReactNode;
  disabled?: boolean;
  children: ReactNode;
}

/** Non-modal, anchored details. Only the open card mounts its panel and listeners. */
export function CodexCardPopover({ className, trigger, label, heading, badge, disabled, children }: Props) {
  const id = useId();
  const anchor = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);

  function dismiss() {
    setOpen(false);
    if (panel.current?.contains(document.activeElement)) anchor.current?.focus({ preventScroll: true });
  }
  useEscCloseTopmost(open, dismiss, panel);

  useLayoutEffect(() => {
    const button = anchor.current;
    const popup = panel.current;
    if (!open || !popup || !button) return;
    const gap = 6;
    const margin = 10;
    const rect = button.getBoundingClientRect();
    const row = button.closest('.codex-quota-mini, .codex-card-heading')?.getBoundingClientRect() ?? rect;
    popup.dir = getComputedStyle(button).direction;
    if (row !== rect) popup.style.maxWidth = row.width + 'px';
    const width = popup.getBoundingClientRect().width;
    const start = popup.dir === 'rtl' ? row.right - width : row.left;
    const above = rect.top - margin - gap;
    const below = window.innerHeight - rect.bottom - margin - gap;
    const up = popup.scrollHeight > below && above > below;
    popup.style.left = Math.max(margin, Math.min(start, window.innerWidth - width - margin)) + 'px';
    popup.style.maxHeight = Math.max(0, up ? above : below) + 'px';
    if (up) popup.style.bottom = (window.innerHeight - rect.top + gap) + 'px';
    else popup.style.top = (rect.bottom + gap) + 'px';
    popup.querySelector('button')?.focus({ preventScroll: true });

    const onOutside = (event: Event) => {
      if (event.target instanceof Node && (containsWithScrollbar(popup, event.target)
        || button.contains(event.target))) return;
      setOpen(false);
    };
    document.addEventListener('pointerdown', onOutside, true);
    document.addEventListener('focusin', onOutside);
    window.addEventListener('scroll', onOutside, true);
    window.addEventListener('resize', onOutside);
    return () => {
      document.removeEventListener('pointerdown', onOutside, true);
      document.removeEventListener('focusin', onOutside);
      window.removeEventListener('scroll', onOutside, true);
      window.removeEventListener('resize', onOutside);
    };
  }, [open]);

  return <>
    <button type="button" ref={anchor} className={className} title={label} aria-label={label}
      disabled={disabled} aria-expanded={open} aria-controls={open ? id : undefined}
      onClick={() => setOpen(value => !value)}>
      {trigger}
    </button>
    {open && createPortal(
      <div ref={panel} id={id} className="codex-card-popover" role="region" aria-label={heading}
        data-no-card-drag="" onClick={event => event.stopPropagation()}>
        <div className="codex-card-popover-head">
          <strong title={heading}>{heading}</strong>
          {badge}
          <CloseCardPopover onClose={dismiss} />
        </div>
        <div className="codex-card-popover-content" onClick={event => {
          const action = event.target instanceof Element && event.target.closest('button');
          if (action && !action.classList.contains('codex-api-key-reveal-line')) dismiss();
        }}>
          {children}
        </div>
      </div>,
      document.body,
    )}
  </>;
}

function CloseCardPopover({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <button type="button" onClick={onClose} aria-label={t('common.close')} title={t('common.close')}>
      <X size={15} />
    </button>
  );
}
