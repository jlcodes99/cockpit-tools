import { containsWithScrollbar } from '../utils/scrollbarContainment';
import { moveMenuFocus } from '../utils/menuKeyboard';
import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react';
import { useDropdownPanelPlacement } from '../hooks/useDropdownPanelPlacement';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import './AccountFilterDropdown.css';

export interface SingleSelectFilterOption {
  value: string;
  label: string;
  badge?: ReactNode;
}

interface SingleSelectFilterDropdownProps {
  value: string;
  options: SingleSelectFilterOption[];
  ariaLabel: string;
  placeholder?: string;
  icon?: ReactNode;
  disabled?: boolean;
  onChange: (value: string) => void;
}

export function SingleSelectFilterDropdown({
  value,
  options,
  ariaLabel,
  placeholder,
  icon,
  disabled = false,
  onChange,
}: SingleSelectFilterDropdownProps) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const focusOnOpen = useRef(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  useEscCloseTopmost(open, () => {
    setOpen(false);
    triggerRef.current?.focus();
  }, rootRef);
  const { panelPlacement, panelRef, scrollContainerStyle } = useDropdownPanelPlacement(
    rootRef,
    open,
    options.length,
  );

  const selectedOption = useMemo(
    () => options.find((option) => option.value === value) ?? null,
    [options, value],
  );

  useEffect(() => {
    if (!open) return;
    if (focusOnOpen.current) {
      const panel = panelRef.current;
      (panel?.querySelector<HTMLButtonElement>('[aria-selected="true"]')
        ?? panel?.querySelector<HTMLButtonElement>('[role="option"]'))?.focus();
      focusOnOpen.current = false;
    }
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (containsWithScrollbar(rootRef.current, target)) return;
      setOpen(false);
    };
    // 延迟绑定，避免与打开触发器的同一次点击立刻关闭
    const timer = window.setTimeout(() => {
      document.addEventListener('mousedown', onPointerDown);
    }, 0);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener('mousedown', onPointerDown);
    };
  }, [open, panelRef]);

  useEffect(() => {
    if (!disabled) return;
    setOpen(false);
  }, [disabled]);

  return (
    <div className="tag-filter single-filter account-filter-surface" ref={rootRef}
      onBlur={event => {
        if (event.relatedTarget && !containsWithScrollbar(rootRef.current, event.relatedTarget)) setOpen(false);
      }}>
      <button
        ref={triggerRef}
        type="button"
        className={`tag-filter-btn single-filter-btn ${open ? 'active' : ''}`}
        onClick={() => {
          if (disabled) return;
          setOpen((prev) => !prev);
        }}
        aria-label={ariaLabel}
        title={selectedOption?.label ?? placeholder ?? ariaLabel}
        aria-description={selectedOption?.label}
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-controls={open ? listId : undefined}
        onKeyDown={event => {
          if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
          event.preventDefault();
          if (open) {
            const panel = panelRef.current;
            (panel?.querySelector<HTMLButtonElement>('[aria-selected="true"]')
              ?? panel?.querySelector<HTMLButtonElement>('[role="option"]'))?.focus();
          } else {
            focusOnOpen.current = true;
            setOpen(true);
          }
        }}
        disabled={disabled}
      >
        {icon ? <span className="single-filter-icon">{icon}</span> : null}
        <span className="single-filter-label" title={selectedOption?.label ?? placeholder ?? ''}>
          {selectedOption?.label ?? placeholder ?? ''}
        </span>
        {selectedOption?.badge}
      </button>
      {open && (
        <div
          ref={panelRef}
          className={`tag-filter-panel single-filter-panel ${panelPlacement === 'top' ? 'open-top' : ''}`}
        >
          <div className="tag-filter-options" style={scrollContainerStyle}
            id={listId} role="listbox" aria-label={ariaLabel}
            onKeyDown={event => moveMenuFocus(event, '[role="option"]')}>
            {options.map((option) => {
              const active = option.value === value;
              return (
                <button
                  key={option.value}
                  type="button"
                  role="option"
                  aria-selected={active}
                  title={option.label}
                  className={`tag-filter-option single-filter-option ${active ? 'selected' : ''}`}
                  onClick={() => {
                    onChange(option.value);
                    if (panelRef.current?.contains(document.activeElement)) {
                      triggerRef.current?.focus();
                    }
                    setOpen(false);
                  }}
                >
                  <span className="tag-filter-name">{option.label}</span>
                  {option.badge}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
