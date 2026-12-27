import { useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  Download,
  Laptop,
  RefreshCw,
  Server,
  Settings2,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  LOCAL_ENVIRONMENT_ID,
  resolveRemoteAgentFromPage,
  useRemoteEnvironmentStore,
} from '../../stores/useRemoteEnvironmentStore';
import { formatRemoteConnectionLabel, remoteTargetKey, type RemoteAgentKind } from '../../types/remoteEnvironment';
import type { Page } from '../../types/navigation';

interface RemoteEnvironmentBannerProps {
  page: Page;
  onImportedAccount?: (agent: RemoteAgentKind) => void;
}

export function RemoteEnvironmentBanner({
  page,
  onImportedAccount,
}: RemoteEnvironmentBannerProps) {
  const { t } = useTranslation();
  const activeEnvironmentId = useRemoteEnvironmentStore((s) => s.activeEnvironmentId);
  const environments = useRemoteEnvironmentStore((s) => s.environments);
  const probingKeys = useRemoteEnvironmentStore((s) => s.probingKeys);
  const importingKeys = useRemoteEnvironmentStore((s) => s.importingKeys);
  const bindingFilterByAgent = useRemoteEnvironmentStore((s) => s.bindingFilterByAgent);
  const setActiveEnvironmentId = useRemoteEnvironmentStore((s) => s.setActiveEnvironmentId);
  const setManageModalOpen = useRemoteEnvironmentStore((s) => s.setManageModalOpen);
  const setBindingFilter = useRemoteEnvironmentStore((s) => s.setBindingFilter);
  const probeAgent = useRemoteEnvironmentStore((s) => s.probeAgent);
  const importRemoteAccount = useRemoteEnvironmentStore((s) => s.importRemoteAccount);

  const [actionMessage, setActionMessage] = useState<{
    kind: 'error' | 'info';
    text: string;
  } | null>(null);

  const activeEnv =
    activeEnvironmentId === LOCAL_ENVIRONMENT_ID
      ? null
      : environments.find((env) => env.id === activeEnvironmentId) ?? null;

  const agent = resolveRemoteAgentFromPage(page);

  const target = activeEnv ? remoteTargetKey(activeEnv) : '';
  const state = agent ? activeEnv?.agent_states?.[agent] : undefined;
  const needsProbe = !state?.last_probed_at;
  const statusError = state?.status_save_error
    ? t('remoteEnv.statusSaveFailed', { error: state.status_save_error })
    : state?.last_error;
  const actionRequest = useRef(0);

  useEffect(() => {
    ++actionRequest.current;
    setActionMessage(null);
  }, [target, page]);

  useEffect(() => {
    if (!target || !agent || !needsProbe) return;
    // An IPC failure clears the loading flag. That is not a new probe request.
    let active = true;
    void probeAgent(activeEnvironmentId, agent).catch((err) => {
      if (active) setActionMessage({ kind: 'error', text: String(err) });
    });
    return () => { active = false; };
  }, [activeEnvironmentId, target, agent, needsProbe, probeAgent]);

  if (!activeEnv) return null;

  const title = `${t('remoteEnv.bannerTitle')}: ${activeEnv.name}`;
  const address = formatRemoteConnectionLabel(activeEnv.connection);
  const unmanaged = t('remoteEnv.unmanagedDetected', {
    label: state?.observed_label || state?.observed_email || t('common.unknown'),
  });
  const observed = t('remoteEnv.remoteActiveLabel', { label: state?.observed_label });
  const opKey = agent ? `${activeEnv.id}:${agent}` : '';
  const probing = Boolean(opKey && probingKeys[opKey]);
  const importing = Boolean(opKey && importingKeys[opKey]);
  const bindingFilter = agent ? bindingFilterByAgent[agent] : 'all';
  const boundCount = agent ? (activeEnv.bound_accounts?.[agent]?.length ?? 0) : 0;

  const handleProbe = async () => {
    if (!agent) return;
    const request = ++actionRequest.current;
    setActionMessage(null);
    try {
      await probeAgent(activeEnv.id, agent);
    } catch (err) {
      if (request === actionRequest.current) setActionMessage({ kind: 'error', text: String(err) });
    }
  };

  const handleImport = async () => {
    if (!agent) return;
    const request = ++actionRequest.current;
    setActionMessage(null);
    try {
      const res = await importRemoteAccount(activeEnv.id, agent);
      onImportedAccount?.(agent);
      if (request !== actionRequest.current) return;
      setActionMessage({
        kind: 'info',
        text: t('remoteEnv.importedSuccess', '已导入远端账号：{{label}}', {
          label: res.account_label,
        }),
      });
    } catch (err) {
      if (request === actionRequest.current) setActionMessage({ kind: 'error', text: String(err) });
    }
  };

  return (
    <div className="remote-env-banner" role="region" aria-label={t('remoteEnv.bannerTitle')}>
      <div className="remote-env-banner-left">
        <span className="remote-env-banner-pill">
          <Server size={13} />
          <span title={title}>{title}</span>
        </span>
        <span className="remote-env-banner-host" title={address}>{address}</span>

        {agent && statusError && (
          <span className="remote-env-banner-status is-error" title={statusError} role="alert">
            <AlertTriangle size={13} />
            <span>{statusError}</span>
          </span>
        )}

        {agent && !statusError && state?.unmanaged_detected && (
          <span className="remote-env-banner-status is-unmanaged">
            <AlertTriangle size={13} />
            <span title={unmanaged}>{unmanaged}</span>
          </span>
        )}

        {agent && !statusError && !state?.unmanaged_detected && state?.observed_label && (
          <span className="remote-env-banner-status">
            <span title={observed}>{observed}</span>
          </span>
        )}

        {actionMessage && (
          <span
            className={`remote-env-banner-status${actionMessage.kind === 'error' ? ' is-error' : ''}`}
          >
            <span role={actionMessage.kind === 'error' ? 'alert' : 'status'} title={actionMessage.text}>
              {actionMessage.text}
            </span>
          </span>
        )}
      </div>

      <div className="remote-env-banner-actions">
        {agent && (
          <div className="remote-env-filter-group">
            <button
              type="button"
              className={`remote-env-filter-btn${bindingFilter === 'all' ? ' active' : ''}`}
              aria-pressed={bindingFilter === 'all'}
              onClick={() => setBindingFilter(agent, 'all')}
            >
              {t('remoteEnv.filterAll', '全部账号')}
            </button>
            <button
              type="button"
              className={`remote-env-filter-btn${bindingFilter === 'bound' ? ' active' : ''}`}
              aria-pressed={bindingFilter === 'bound'}
              onClick={() => setBindingFilter(agent, 'bound')}
            >
              {t('remoteEnv.filterBound', '仅当前主机绑定')} ({boundCount})
            </button>
          </div>
        )}

        {agent && state?.unmanaged_detected && (
          <button
            type="button"
            className="btn btn-primary btn-sm"
            disabled={importing}
            onClick={() => void handleImport()}
          >
            <Download size={13} />
            <span>
              {importing
                ? t('remoteEnv.importing', '导入中...')
                : t('remoteEnv.importRemoteAccount', '一键导入到共享池')}
            </span>
          </button>
        )}

        {agent && (
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            disabled={probing}
            onClick={() => void handleProbe()}
          >
            <RefreshCw size={13} className={probing ? 'spin' : undefined} />
            <span>
              {probing
                ? t('remoteEnv.probing', '探测中...')
                : t('remoteEnv.probeNow', '探测远端')}
            </span>
          </button>
        )}

        <button
          type="button"
          className="btn btn-secondary btn-sm"
          onClick={() => setManageModalOpen(true)}
        >
          <Settings2 size={13} />
          <span>{t('remoteEnv.manageShort', '管理主机')}</span>
        </button>

        <button
          type="button"
          className="btn btn-secondary btn-sm"
          onClick={() => setActiveEnvironmentId(LOCAL_ENVIRONMENT_ID)}
        >
          <Laptop size={13} />
          <span>{t('remoteEnv.returnToLocal', '返回本机')}</span>
        </button>
      </div>
    </div>
  );
}
