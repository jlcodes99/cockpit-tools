import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Check, Laptop, Server, Settings2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  LOCAL_ENVIRONMENT_ID,
  useRemoteEnvironmentStore,
} from '../../stores/useRemoteEnvironmentStore';
import { formatRemoteConnectionLabel } from '../../types/remoteEnvironment';

interface RemoteEnvironmentSwitcherProps {
  showLabel: boolean;
}

export function RemoteEnvironmentSwitcher({ showLabel }: RemoteEnvironmentSwitcherProps) {
  const { t } = useTranslation();
  const activeEnvironmentId = useRemoteEnvironmentStore((s) => s.activeEnvironmentId);
  const environments = useRemoteEnvironmentStore((s) => s.environments);
  const loaded = useRemoteEnvironmentStore((s) => s.loaded);
  const fetchEnvironments = useRemoteEnvironmentStore((s) => s.fetchEnvironments);
  const setActiveEnvironmentId = useRemoteEnvironmentStore((s) => s.setActiveEnvironmentId);
  const setManageModalOpen = useRemoteEnvironmentStore((s) => s.setManageModalOpen);

  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ top: 72, left: 72 });

  useEffect(() => {
    if (!loaded) {
      void fetchEnvironments();
    }
  }, [loaded, fetchEnvironments]);

  useEffect(() => {
    if (!open) return;
    const updatePosition = () => {
      const rect = triggerRef.current?.getBoundingClientRect();
      if (!rect) return;
      setPos({
        top: Math.max(12, Math.min(rect.top, window.innerHeight - 360)),
        left: Math.min(rect.right + 10, window.innerWidth - 284),
      });
    };
    updatePosition();
    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (
        triggerRef.current?.contains(target) ||
        popoverRef.current?.contains(target)
      ) {
        return;
      }
      setOpen(false);
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    window.addEventListener('resize', updatePosition);
    document.addEventListener('mousedown', handlePointerDown);
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('resize', updatePosition);
      document.removeEventListener('mousedown', handlePointerDown);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [open]);

  const activeEnv =
    activeEnvironmentId === LOCAL_ENVIRONMENT_ID
      ? null
      : environments.find((env) => env.id === activeEnvironmentId) ?? null;

  const isRemote = activeEnv !== null;
  const label = isRemote
    ? activeEnv.name
    : t('remoteEnv.localLabel', '本机环境');

  return (
    <div className="remote-env-switcher">
      <button
        ref={triggerRef}
        type="button"
        className={`remote-env-switcher-btn${isRemote ? ' is-remote' : ''}`}
        onClick={() => setOpen((prev) => !prev)}
        title={
          isRemote
            ? `${t('remoteEnv.currentRemotePrefix', '远端 SSH')}: ${activeEnv.name} (${formatRemoteConnectionLabel(activeEnv.connection)})`
            : t('remoteEnv.switchTooltip', '切换运行环境（本机 / SSH 远端服务器）')
        }
        aria-label={t('remoteEnv.switchTooltip', '切换运行环境（本机 / SSH 远端服务器）')}
      >
        {isRemote ? <Server size={16} /> : <Laptop size={16} />}
        {isRemote && !showLabel && <span className="remote-env-switcher-dot" aria-hidden="true" />}
        {showLabel && <span className="remote-env-switcher-label">{label}</span>}
      </button>

      {open &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={popoverRef}
            className="remote-env-popover"
            style={{ top: `${pos.top}px`, left: `${pos.left}px` }}
            role="menu"
          >
            <div className="side-nav-more-title">
              {t('remoteEnv.environmentMenuTitle', '切换管理环境')}
            </div>
            <div className="remote-env-popover-list">
              <button
                type="button"
                className={`remote-env-popover-item${!isRemote ? ' active' : ''}`}
                onClick={() => {
                  setActiveEnvironmentId(LOCAL_ENVIRONMENT_ID);
                  setOpen(false);
                }}
              >
                <Laptop size={15} />
                <span className="remote-env-popover-item-meta">
                  <span className="remote-env-popover-item-name">
                    {t('remoteEnv.localLabel', '本机环境')}
                  </span>
                  <span className="remote-env-popover-item-sub">
                    {t('remoteEnv.localSub', '管理本机客户端与 CLI 账号')}
                  </span>
                </span>
                {!isRemote && <Check size={14} />}
              </button>

              {environments.map((env) => {
                const selected = activeEnvironmentId === env.id;
                return (
                  <button
                    key={env.id}
                    type="button"
                    className={`remote-env-popover-item is-remote${selected ? ' active' : ''}`}
                    onClick={() => {
                      setActiveEnvironmentId(env.id);
                      setOpen(false);
                    }}
                  >
                    <Server size={15} />
                    <span className="remote-env-popover-item-meta">
                      <span className="remote-env-popover-item-name">{env.name}</span>
                      <span className="remote-env-popover-item-sub">
                        {formatRemoteConnectionLabel(env.connection)}
                      </span>
                    </span>
                    {selected && <Check size={14} />}
                  </button>
                );
              })}
            </div>

            <div className="remote-env-popover-divider" />

            <button
              type="button"
              className="remote-env-popover-manage"
              onClick={() => {
                setOpen(false);
                setManageModalOpen(true);
              }}
            >
              <Settings2 size={14} />
              <span>{t('remoteEnv.manageServers', '管理 SSH 服务器...')}</span>
            </button>
          </div>,
          document.body,
        )}
    </div>
  );
}
