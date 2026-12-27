import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { moveMenuFocus } from '../../utils/menuKeyboard';
import { containsWithScrollbar } from '../../utils/scrollbarContainment';
import styles from '../../styles/CompactView.module.css';

interface Props {
  name: string;
  selected: number;
  colors: { index: number; color: string; name: string }[];
  onChange: (index: number) => void;
}

export function CompactGroupColorPicker({ name, selected, colors, onChange }: Props) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const panelId = useId();
  const close = () => {
    setOpen(false);
    trigger.current?.focus({ preventScroll: true });
  };
  useEscCloseTopmost(open, close, panel);

  useLayoutEffect(() => {
    const anchor = trigger.current;
    const popup = panel.current;
    if (!open || !popup || !anchor) return;
    const align = () => {
      const rect = anchor.getBoundingClientRect();
      const margin = 8;
      const gap = 6;
      const left = rect.left + (rect.width - popup.offsetWidth) / 2;
      const below = rect.bottom + gap;
      const top = below + popup.offsetHeight + margin <= window.innerHeight
        ? below : rect.top - popup.offsetHeight - gap;
      popup.style.left = `${Math.max(margin, Math.min(left, window.innerWidth - popup.offsetWidth - margin))}px`;
      popup.style.top = `${Math.max(margin, Math.min(top, window.innerHeight - popup.offsetHeight - margin))}px`;
    };
    align();
    popup.querySelector<HTMLButtonElement>('[aria-pressed="true"]')?.focus({ preventScroll: true });
    window.addEventListener('resize', align);
    window.addEventListener('scroll', align, true);
    return () => {
      window.removeEventListener('resize', align);
      window.removeEventListener('scroll', align, true);
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const dismiss = (event: MouseEvent) => {
      const target = event.target as Node;
      if (trigger.current?.contains(target) || containsWithScrollbar(panel.current, target)) return;
      setOpen(false);
    };
    document.addEventListener('mousedown', dismiss);
    return () => document.removeEventListener('mousedown', dismiss);
  }, [open]);

  const active = colors[selected] ?? colors[0];
  const label = t('accounts.compact.groupColor', { name });
  return (
    <>
      <button
        type="button"
        ref={trigger}
        className={styles.legendDotWrapper}
        title={`${label} · ${active.name}`}
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        onClick={event => { event.stopPropagation(); setOpen(current => !current); }}
      >
        <span className={styles.legendDot} style={{ background: active.color }} />
      </button>
      {open && createPortal(
        <div
          className={styles.colorPickerPortal}
          ref={panel}
          id={panelId}
          role="group"
          aria-label={label}
          onKeyDown={event => {
            if (event.key === 'Tab') close();
            else moveMenuFocus(event, 'button', 'horizontal');
          }}
        >
          {colors.map(option => (
            <button
              key={option.index}
              type="button"
              className={`${styles.colorOption} ${active.index === option.index ? styles.colorOptionActive : ''}`}
              style={{ background: option.color }}
              aria-pressed={active.index === option.index}
              title={option.name}
              onClick={event => {
                event.stopPropagation();
                onChange(option.index);
                close();
              }}
            />
          ))}
        </div>,
        document.body,
      )}
    </>
  );
}
