import { useEffect, useRef, useState } from 'react';
import { Check, ChevronDown } from 'lucide-react';
import { containsWithScrollbar } from '../../utils/scrollbarContainment';
import { createPortal } from 'react-dom';
import { isReducedMotionEnabled } from '../../utils/reducedMotion';

export interface WakeupSingleSelectOption {
  value: string;
  label: string;
}

export function WakeupSingleSelectDropdown({
  value,
  options,
  placeholder,
  onSelect,
  disabled = false,
}: {
  value: string;
  options: WakeupSingleSelectOption[];
  placeholder: string;
  onSelect: (value: string) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);
  const [panelPosition, setPanelPosition] = useState<{ top: number; left: number; width: number } | null>(null);
  const selectedOption = options.find((option) => option.value === value);

  useEffect(() => {
    if (!open || disabled) return;
    const updatePanelPosition = () => {
      const rect = rootRef.current?.getBoundingClientRect();
      if (!rect) {
        setPanelPosition(null);
        return;
      }
      setPanelPosition({
        top: rect.bottom + 8,
        left: rect.left,
        width: rect.width,
      });
    };
    updatePanelPosition();
    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (containsWithScrollbar(rootRef.current, target)) return;
      if (containsWithScrollbar(panelRef.current, target)) return;
      setOpen(false);
    };
    document.addEventListener('mousedown', handlePointerDown);
    const handleScroll = () => {
      if (isReducedMotionEnabled()) {
        setOpen(false);
        return;
      }
      updatePanelPosition();
    };
    window.addEventListener('resize', updatePanelPosition);
    window.addEventListener('scroll', handleScroll, true);
    return () => {
      document.removeEventListener('mousedown', handlePointerDown);
      window.removeEventListener('resize', updatePanelPosition);
      window.removeEventListener('scroll', handleScroll, true);
    };
  }, [disabled, open]);

  useEffect(() => {
    if (!disabled) return;
    setOpen(false);
  }, [disabled]);

  useEffect(() => {
    if (!open) {
      setPanelPosition(null);
    }
  }, [open]);

  const panel = open ? (
    <div
      ref={panelRef}
      className={`codex-wakeup-single-select-panel ${panelPosition ? 'codex-wakeup-single-select-panel-portal' : ''}`}
      style={
        panelPosition
          ? {
              position: 'fixed',
              top: `${panelPosition.top}px`,
              left: `${panelPosition.left}px`,
              width: `${panelPosition.width}px`,
              zIndex: 13060,
            }
          : undefined
      }
    >
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            className={`codex-wakeup-single-select-option ${active ? 'active' : ''}`}
            onClick={() => {
              onSelect(option.value);
              setOpen(false);
            }}
          >
            <span className="codex-wakeup-single-select-option-main">
              <span>{option.label}</span>
            </span>
            {active ? <Check size={16} /> : null}
          </button>
        );
      })}
    </div>
  ) : null;

  return (
    <div
      className={`codex-wakeup-single-select ${open ? 'open' : ''} ${disabled ? 'disabled' : ''}`}
      ref={rootRef}
    >
      <button
        type="button"
        className={`codex-wakeup-single-select-trigger ${selectedOption ? 'selected' : ''}`}
        onClick={() => {
          if (disabled) return;
          setOpen((current) => !current);
        }}
        aria-expanded={open}
        disabled={disabled}
      >
        <span className="codex-wakeup-single-select-value">
          <span
            className={
              selectedOption ? 'codex-wakeup-single-select-text' : 'codex-wakeup-single-select-placeholder'
            }
          >
            {selectedOption?.label || placeholder}
          </span>
        </span>
        <ChevronDown
          size={16}
          className={`codex-wakeup-single-select-chevron ${open ? 'open' : ''}`}
        />
      </button>
      {open && typeof document !== 'undefined' && panelPosition
        ? createPortal(panel, document.body)
        : panel}
    </div>
  );
}
