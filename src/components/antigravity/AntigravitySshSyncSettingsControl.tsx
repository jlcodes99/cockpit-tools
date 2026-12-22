import { useEffect, useState } from 'react';
import { Server, Settings2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useAntigravitySshSyncStore } from '../../stores/useAntigravitySshSyncStore';
import type { AntigravitySshSyncConfig } from '../../services/antigravitySshService';
import { isPlatformRuntimeSupported } from '../../utils/platformRuntimeSupport';
import { AntigravitySshSyncModal } from './AntigravitySshSyncModal';

export function AntigravitySshSyncSettingsControl({ variant = 'settings' }: {
  variant?: 'quick' | 'settings';
}) {
  const { t } = useTranslation();
  const { config, loading, loadFailed, saving, load, save } = useAntigravitySshSyncStore();
  const [editing, setEditing] = useState<AntigravitySshSyncConfig | null>(null);
  const [saveFailed, setSaveFailed] = useState(false);
  const supported = isPlatformRuntimeSupported('windows-or-macos');
  const quick = variant === 'quick';

  useEffect(() => {
    if (supported) void load();
  }, [load, supported]);

  if (!supported) return null;
  const title = t('codex.ssh.syncSwitch');
  const setup = t('codex.ssh.configure');
  const hint = config?.enabled
    ? `${t('common.enabled')} · ${t('antigravity.ssh.configured', { count: config.targets.length })}`
    : t('antigravity.ssh.description');

  const configure = () => {
    setSaveFailed(false);
    if (config) setEditing(config);
    else void load(true);
  };

  const toggle = async (enabled: boolean) => {
    if (!config) return;
    setSaveFailed(false);
    if (enabled && config.targets.length === 0) {
      setEditing(config);
      return;
    }
    try {
      await save(config.revision, enabled);
    } catch (error) {
      setSaveFailed(true);
      if (String(error) === 'ANTIGRAVITY_SSH_CONFIG_STALE') void load(true);
    }
  };

  const message = (loadFailed || saveFailed) && (
    <div className={quick ? 'qs-hint' : 'row-desc'} role="alert">
      {t(loadFailed ? 'antigravity.ssh.loadFailed' : 'antigravity.ssh.saveFailed')}
    </div>
  );

  return (
    <>
      <div className={quick ? 'qs-row' : 'settings-row'} style={quick ? { marginTop: 8 } : undefined}>
        <div className={quick ? 'qs-row-label' : 'row-label'}>
          <div className={quick ? 'antigravity-ssh-title' : 'row-title antigravity-ssh-title'}>
            <Server size={15} aria-hidden="true" />
            <span>{title}</span>
          </div>
          {!quick && <div className="row-desc">{hint}</div>}
          {!quick && message}
        </div>
        <div className={quick ? 'qs-row-control' : 'row-control'} style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
          <button type="button" className={quick ? 'btn btn-secondary icon-only' : 'btn btn-secondary'}
            title={setup} aria-label={`${title} · ${setup}`} disabled={loading || saving} onClick={configure}>
            <Settings2 size={14} />
            {!quick && <span>{setup}</span>}
          </button>
          <label className={quick ? 'qs-switch' : 'switch'}>
            <input type="checkbox" role="switch" aria-label={title} checked={config?.enabled ?? false}
              disabled={!config || loading || saving} onChange={(event) => void toggle(event.currentTarget.checked)} />
            <span className={quick ? 'qs-switch-slider' : 'slider'} />
          </label>
        </div>
      </div>
      {quick && <div className="qs-hint">{hint}</div>}
      {quick && message}
      {editing && <AntigravitySshSyncModal initial={editing} onClose={() => setEditing(null)} />}
    </>
  );
}
