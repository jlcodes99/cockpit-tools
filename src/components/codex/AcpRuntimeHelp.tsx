import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import { AlertCircle, Download, FolderOpen, RefreshCw } from 'lucide-react';
import { useAntigravityCliInstallState } from '../antigravity/AntigravityCliInstallGuide';
import { resolveAntigravityCliInstallError } from '../../services/antigravityCliInstallService';
import type { AcpCodexPlatform } from '../../services/acpCodexService';
import { configureAcpRuntime } from '../../utils/acpRuntime';
import './AcpRuntimeHelp.css';

const checking = new Map<AcpCodexPlatform, {force: boolean; promise: Promise<boolean>}>();
export function checkAcpRuntime(platform: AcpCodexPlatform, force = false) {
  const pending = checking.get(platform);
  if (pending && (!force || pending.force)) return pending.promise;
  const request = invoke<boolean>('codex_acp_runtime_ready', {platform, force}).finally(() => {
    if (checking.get(platform)?.promise === request) checking.delete(platform);
  });
  checking.set(platform, {force, promise:request});
  return request;
}

function InstallAntigravity() {
  const {t} = useTranslation();
  const {status, busy, cancelling, start, cancel} = useAntigravityCliInstallState();
  const [error, setError] = useState('');
  const failed = status?.phase === 'failed' ? status.error : '';
  const handleInstall = async () => {
    setError('');
    try {
      if (busy) await cancel();
      else if (status && !status.supported) await openUrl(status.guideUrl);
      else await start();
    } catch (reason) {
      setError(String(reason));
    }
  };
  return <>
    <button type="button" className="btn btn-primary btn-sm" disabled={cancelling} onClick={handleInstall}>
      {busy ? <span className="loading-spinner small" /> : <Download size={14} />}
      {busy ? t('common.cancel') : status && !status.supported ? t('update_notification.action')
        : t(status?.state === 'outdated' ? 'accounts.agyQuota.install.upgradeAction' : 'accounts.agyQuota.install.installAction')}
    </button>
    {busy && <span role="status">{t('accounts.agyQuota.install.installingShort')}</span>}
    {(error || failed) && <span role="alert">{resolveAntigravityCliInstallError(error || failed,t)}</span>}
  </>;
}

type Props = {
  platform: AcpCodexPlatform;
  reported?: boolean;
  inPathDialog?: boolean;
  onReady?: () => void;
};

export function AcpRuntimeHelp({platform, reported, inPathDialog, onReady}: Props) {
  const {t} = useTranslation();
  const [missing, setMissing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const ready = useRef(onReady);
  ready.current = onReady;
  const generation = useRef(0);
  const check = useCallback(async (force: boolean) => {
    const id = ++generation.current;
    setBusy(true);
    setError('');
    try {
      const installed = await checkAcpRuntime(platform, force);
      if (id !== generation.current) return;
      setMissing(!installed);
      if (installed && force) ready.current?.();
    } catch {
      if (id === generation.current) setError(t('appPath.missing.checkFailed'));
    } finally {
      if (id === generation.current) setBusy(false);
    }
  }, [platform,t]);

  useEffect(() => {
    if (!reported) void check(false);
    else setBusy(false);
    const recheck = (event: Event) => {
      const target = (event as CustomEvent).detail?.launchPathTarget;
      if (target === (platform === 'workbuddy' ? 'workbuddy' : 'antigravity_cli')) void check(true);
    };
    window.addEventListener('config-updated', recheck);
    return () => {
      generation.current++;
      window.removeEventListener('config-updated', recheck);
    };
  }, [platform, reported, check]);

  if (!reported && !missing && !error) return null;
  return <div className="codex-runtime-help" data-acp-runtime={platform}>
    <div className="codex-runtime-message" role="status">
      <AlertCircle size={16} aria-hidden="true" />
      <span>{missing || reported ? t(`acpRuntime.${platform}`) : error}</span>
    </div>
    <div className="codex-runtime-actions">
      {(reported || missing) && (platform === 'workbuddy'
        ? <button type="button" className="btn btn-primary btn-sm"
            onClick={() => void openUrl('https://www.workbuddy.cn/').catch(reason => setError(String(reason)))}>
            <Download size={14} />{t('update_notification.action')}
          </button>
        : <InstallAntigravity />)}
      {!inPathDialog && <button type="button" className="btn btn-secondary btn-sm"
        onClick={() => configureAcpRuntime(platform)}>
        <FolderOpen size={14} />{t('appPath.missing.configurePath')}
      </button>}
      <button type="button" className="btn btn-secondary btn-sm" disabled={busy} onClick={() => void check(true)}>
        <RefreshCw size={14} className={busy ? 'spin' : ''} />{t('accounts.agyQuota.install.recheckAction')}
      </button>
    </div>
    {error && (missing || reported) && <span role="alert">{error}</span>}
  </div>;
}
