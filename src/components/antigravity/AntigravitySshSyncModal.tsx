import { useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { RefreshCw, Server, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { ModalErrorMessage } from '../ModalErrorMessage';
import {
  listAntigravitySshTargets,
  type AntigravitySshSyncConfig,
  type AntigravitySshTarget,
  type DiscoveredAntigravitySshTarget,
} from '../../services/antigravitySshService';
import { useAntigravitySshSyncStore } from '../../stores/useAntigravitySshSyncStore';
import './AntigravitySshSyncModal.css';

const MAX_TARGETS = 20;

export function AntigravitySshSyncModal({ initial, onClose }: {
  initial: AntigravitySshSyncConfig;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const { load, save, saving } = useAntigravitySshSyncStore();
  const [draft, setDraft] = useState(() => new Map(initial.targets.map((target) => [target.id, target])));
  const [discovered, setDiscovered] = useState<DiscoveredAntigravitySshTarget[]>([]);
  const [refreshCount, setRefreshCount] = useState(0);
  const [refreshing, setRefreshing] = useState(true);
  const [discoveryFailed, setDiscoveryFailed] = useState(false);
  const [errorKey, setErrorKey] = useState<string>();

  useModalFocusTrap(dialog, true);
  useModalScrollLock(true);
  useEscCloseTopmost(true, () => { if (!saving) onClose(); }, dialog);

  useEffect(() => {
    let active = true;
    void listAntigravitySshTargets().then((targets) => {
      if (active) setDiscovered(targets);
    }).catch(() => {
      if (active) {
        setDiscovered([]);
        setDiscoveryFailed(true);
      }
    }).finally(() => {
      if (active) setRefreshing(false);
    });
    return () => { active = false; };
  }, [refreshCount]);

  const refresh = () => {
    setRefreshing(true);
    setDiscoveryFailed(false);
    setRefreshCount((count) => count + 1);
  };

  const rows = new Map<string, DiscoveredAntigravitySshTarget>();
  for (const target of [...initial.targets, ...draft.values()]) rows.set(target.id, target);
  for (const target of discovered) rows.set(target.id, target);
  const live = new Map(discovered.map((target) => [target.id, target]));
  const saved = new Map(initial.targets.map((target) => [target.id, target]));
  const limitReached = draft.size >= MAX_TARGETS;

  const select = (id: string, target?: AntigravitySshTarget) => {
    setErrorKey(undefined);
    setDraft((current) => {
      const next = new Map(current);
      if (!target) next.delete(id);
      else if (current.has(id) || current.size < MAX_TARGETS) next.set(id, target);
      return next;
    });
  };

  const submit = async () => {
    setErrorKey(undefined);
    try {
      await save(initial.revision, true, Array.from(draft.values(), ({ id, identity }) => ({ id, identity })));
      onClose();
    } catch (error) {
      const reason = String(error);
      if (reason === 'ANTIGRAVITY_SSH_CONFIG_STALE') {
        setErrorKey('antigravity.ssh.stale');
        void load(true);
      } else {
        setErrorKey(reason === 'ANTIGRAVITY_SSH_TARGET_CHANGED'
          ? 'antigravity.ssh.targetChanged'
          : 'antigravity.ssh.saveFailed');
      }
    }
  };

  return createPortal(
    <div className="modal-overlay codex-ssh-sync-modal-overlay antigravity-ssh-overlay">
      <div ref={dialog} tabIndex={-1} className="modal-content codex-ssh-sync-modal antigravity-ssh-modal"
        role="dialog" aria-modal="true" aria-labelledby={titleId}>
        <div className="codex-ssh-sync-modal__header">
          <div className="codex-ssh-sync-modal__header-main">
            <div className="codex-ssh-sync-modal__icon" aria-hidden="true"><Server size={20} /></div>
            <div className="codex-ssh-sync-modal__titles">
              <h2 id={titleId}>{t('codex.ssh.modalTitle')}</h2>
              <p className="codex-ssh-sync-modal__subtitle">{t('antigravity.ssh.modalHint')}</p>
            </div>
          </div>
          <button type="button" className="codex-ssh-sync-modal__close" onClick={onClose}
            disabled={saving} aria-label={t('common.close')} title={t('common.close')}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body codex-ssh-sync-modal__body">
          <div className="antigravity-ssh-target-toolbar">
            <div>
              <strong>{t('antigravity.ssh.hosts')}</strong>
              <span className="row-desc" aria-live="polite">{t('antigravity.ssh.selected', { count: draft.size })}</span>
            </div>
            <button type="button" className="btn btn-secondary" disabled={refreshing || saving} onClick={refresh}>
              <RefreshCw size={14} aria-hidden="true" />
              {t('common.refresh')}
            </button>
          </div>
          {refreshing && <p className="row-desc" role="status">{t('common.loading')}</p>}
          <ModalErrorMessage
            message={errorKey ? t(errorKey) : discoveryFailed ? t('antigravity.ssh.discoveryFailed') : undefined}
            style={{ color: 'var(--text-primary)', borderColor: 'var(--danger)', background: 'var(--bg-surface)' }}
          />
          {!refreshing && !discoveryFailed && rows.size === 0 && <p className="row-desc">{t('antigravity.ssh.noHosts')}</p>}
          <ul className="antigravity-ssh-target-list">
            {Array.from(rows.values(), ({ id, label }) => {
              const active = live.get(id);
              const candidate = active?.identity ? { id, label, identity: active.identity } : saved.get(id);
              const selected = draft.get(id);
              const previous = selected ?? saved.get(id);
              const changed = active?.identity && previous && active.identity !== previous.identity;
              const status = changed ? 'antigravity.ssh.status.changed'
                : active?.identity ? 'codex.ssh.connectionOk'
                : active ? 'antigravity.ssh.status.unverified' : 'antigravity.ssh.status.offline';
              const statusId = `${titleId}-${id}`;
              return (
                <li key={id}>
                  <label>
                    <input type="checkbox" checked={!!selected}
                      aria-describedby={refreshing || discoveryFailed ? undefined : statusId}
                      disabled={saving || (!selected && (!candidate || limitReached))}
                      onChange={(event) => select(id, event.currentTarget.checked ? candidate : undefined)} />
                    <span title={label}>{label}</span>
                  </label>
                  {!refreshing && !discoveryFailed && <span id={statusId} className="row-desc">{t(status)}</span>}
                  {changed && selected && !refreshing && <button type="button" className="btn btn-secondary"
                    disabled={saving || refreshing} onClick={() => select(id, candidate)}>
                    {t('antigravity.ssh.confirmAgain')}
                  </button>}
                </li>
              );
            })}
          </ul>
          {limitReached && <p className="row-desc">{t('antigravity.ssh.limit', { count: MAX_TARGETS })}</p>}
          {draft.size > 0 && <p className="row-desc">{t('antigravity.ssh.restartHint')}</p>}
        </div>

        <div className="codex-ssh-sync-modal__footer antigravity-ssh-footer">
          <span className="codex-ssh-sync-modal__footer-hint">{t('antigravity.ssh.offlineHint')}</span>
          <div>
            <button type="button" className="btn btn-secondary" disabled={saving} onClick={onClose}>{t('common.cancel')}</button>
            <button type="button" className="btn btn-primary" disabled={saving} onClick={() => void submit()}>{t('common.save')}</button>
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
