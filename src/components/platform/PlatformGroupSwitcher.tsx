import { containsWithScrollbar } from '../../utils/scrollbarContainment';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { useModernAccounts } from './AccountAppearance';
import { createPortal } from 'react-dom';
import { Check, ChevronDown, Pencil } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PLATFORM_PAGE_MAP, type PlatformId } from '../../types/platform';
import type { Page } from '../../types/navigation';
import { renderPlatformIcon } from '../../utils/platformMeta';
import { isReducedMotionEnabled } from '../../utils/reducedMotion';

export interface PlatformGroupSwitcherOption {
  platformId: PlatformId;
  label: string;
}

interface PlatformGroupSwitcherProps {
  currentPlatformId: PlatformId;
  currentLabel: string;
  options: PlatformGroupSwitcherOption[];
  currentGroupId?: string | null;
  activePlatformId?: PlatformId | null;
  extraOptions?: Array<{
    id: string;
    label: string;
    page: Page;
    icon?: ReactNode;
    active?: boolean;
  }>;
}

export function PlatformGroupSwitcher({
  currentPlatformId,
  currentLabel,
  options,
  currentGroupId = null,
  activePlatformId = currentPlatformId,
  extraOptions = [],
}: PlatformGroupSwitcherProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const dropdownRef = useRef<HTMLDivElement | null>(null);
  const modern = useModernAccounts();
  const [dropdownPosition, setDropdownPosition] = useState<{ top: number; left: number } | null>(null);

  const updateDropdownPosition = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) {
      return;
    }

    const rect = trigger.getBoundingClientRect();
    const dropdownWidth = dropdownRef.current?.offsetWidth ?? rect.width;
    const maxLeft = window.innerWidth - dropdownWidth - 8;

    setDropdownPosition({
      top: Math.round(rect.bottom + 8),
      left: Math.round(Math.max(8, Math.min(rect.left, maxLeft))),
    });
  }, []);

  useEffect(() => {
    if (!open) {
      return;
    }

    const handleMouseDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (containsWithScrollbar(containerRef.current, target) || containsWithScrollbar(dropdownRef.current, target)) {
        return;
      }
      setOpen(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setOpen(false);
      }
    };

    document.addEventListener('mousedown', handleMouseDown);
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('mousedown', handleMouseDown);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [open]);

  useEffect(() => {
    if (!open) {
      setDropdownPosition(null);
      return;
    }

    updateDropdownPosition();
    const raf = window.requestAnimationFrame(updateDropdownPosition);
    const handleResize = () => updateDropdownPosition();
    const handleScroll = () => {
      if (isReducedMotionEnabled()) {
        setOpen(false);
        return;
      }
      updateDropdownPosition();
    };
    window.addEventListener('resize', handleResize);
    window.addEventListener('scroll', handleScroll, true);
    return () => {
      window.cancelAnimationFrame(raf);
      window.removeEventListener('resize', handleResize);
      window.removeEventListener('scroll', handleScroll, true);
    };
  }, [open, updateDropdownPosition]);

  const handleSwitchPlatform = (nextPlatform: PlatformId) => {
    setOpen(false);
    if (nextPlatform === activePlatformId) {
      return;
    }

    const targetPage = PLATFORM_PAGE_MAP[nextPlatform];
    window.dispatchEvent(new CustomEvent('app-request-navigate', { detail: targetPage }));
  };

  const handleOpenPlatformLayout = () => {
    setOpen(false);
    window.dispatchEvent(
      new CustomEvent('app-open-platform-layout', {
        detail: { groupId: currentGroupId },
      }),
    );
  };

  const handleSwitchPage = (page: Page) => {
    setOpen(false);
    window.dispatchEvent(new CustomEvent('app-request-navigate', { detail: page }));
  };

  const handleTriggerClick = () => {
    setOpen((currentlyOpen) => {
      const openNext = !currentlyOpen;
      if (openNext) {
        updateDropdownPosition();
      }
      return openNext;
    });
  };

  return (
    <div className="platform-group-switcher" ref={containerRef}>
      <button
        type="button"
        className={`platform-group-switcher-trigger ${open ? 'is-open' : ''}`}
        title={currentLabel}
        ref={triggerRef}
        onClick={handleTriggerClick}
        aria-label={t('platformLayout.groupSwitchLabel', '切换同组平台')}
        aria-haspopup="listbox"
        aria-expanded={open}
      >
        <span className="platform-group-switcher-trigger-icon">
          {renderPlatformIcon(currentPlatformId, 16)}
        </span>
        <span className="platform-group-switcher-trigger-label">{currentLabel}</span>
        <ChevronDown size={16} className="platform-group-switcher-trigger-caret" />
      </button>

      {open &&
        dropdownPosition &&
        createPortal(
          <div
            className="platform-group-switcher-dropdown"
            role="listbox"
            ref={dropdownRef}
            style={{
              top: dropdownPosition.top,
              maxHeight: modern ? `calc(100vh - ${dropdownPosition.top + 12}px)` : undefined,
              left: dropdownPosition.left,
            }}
          >
            {options.map((item) => {
              const activeItem = activePlatformId === item.platformId;
              return (
                <button
                  key={`switch-${item.platformId}`}
                  type="button"
                  className={`platform-group-switcher-option ${activeItem ? 'is-active' : ''}`}
                  role="option"
                  aria-selected={activeItem}
                  onClick={() => handleSwitchPlatform(item.platformId)}
                >
                  <span className="platform-group-switcher-option-icon">
                    {renderPlatformIcon(item.platformId, 18)}
                  </span>
                  <span className="platform-group-switcher-option-label" title={item.label}>{item.label}</span>
                  <span className="platform-group-switcher-option-check">
                    {activeItem ? <Check size={16} /> : null}
                  </span>
                </button>
              );
            })}

            {extraOptions.map((item) => (
              <button
                key={`switch-page-${item.id}`}
                type="button"
                className={`platform-group-switcher-option ${item.active ? 'is-active' : ''}`}
                role="option"
                aria-selected={item.active === true}
                onClick={() => handleSwitchPage(item.page)}
              >
                <span className="platform-group-switcher-option-icon">
                  {item.icon ?? renderPlatformIcon(currentPlatformId, 18)}
                </span>
                <span className="platform-group-switcher-option-label" title={item.label}>{item.label}</span>
                <span className="platform-group-switcher-option-check">
                  {item.active ? <Check size={16} /> : null}
                </span>
              </button>
            ))}

            <div className="platform-group-switcher-divider" />

            <button
              type="button"
              className="platform-group-switcher-action"
              onClick={handleOpenPlatformLayout}
            >
              <span className="platform-group-switcher-action-icon">
                <Pencil size={16} />
              </span>
              <span className="platform-group-switcher-action-label">
                {t('accounts.groups.manageTitle', '分组管理')}
              </span>
            </button>
          </div>,
          document.body,
        )}
    </div>
  );
}
