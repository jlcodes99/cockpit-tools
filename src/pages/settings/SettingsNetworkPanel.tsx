import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { AlertCircle, ArrowUpRight, Cable, Eye, EyeOff, Globe, Save } from 'lucide-react';
import { Switch } from '../../components/ui/Switch';
import { openProxyManagement } from '../../utils/proxyManagementNavigation';
import type { SettingsPageViewProps } from '../SettingsPageView';
import './SettingsNetworkPanel.css';

interface NetworkConfig {
  ws_enabled: boolean;
  ws_port: number;
  actual_port: number | null;
  default_port: number;
  report_enabled: boolean;
  report_allow_lan: boolean;
  report_port: number;
  report_actual_port: number | null;
  report_default_port: number;
  report_token: string;
}

interface ServiceFields {
  wsEnabled: boolean;
  wsPort: string;
  reportEnabled: boolean;
  reportAllowLan: boolean;
  reportPort: string;
  reportToken: string;
}

interface SaveResult {
  needsRestart: boolean;
  reportActualPort: number | null;
  reportError: string | null;
}

type PanelProps = Pick<SettingsPageViewProps, 'activeTab' | 'externalNetworkEnabled' | 'setExternalNetworkEnabled' |
  'webdavAllowedDomains' | 'setWebdavAllowedDomains' | 'generateReportToken' | 'openLink' | 't' | 'generalLoaded'>;

export function SettingsNetworkPanel({
  activeTab, externalNetworkEnabled, setExternalNetworkEnabled, webdavAllowedDomains, setWebdavAllowedDomains,
  generateReportToken, openLink, t, generalLoaded,
}: PanelProps) {
  const [config, setConfig] = useState<NetworkConfig>();
  const [fields, setFields] = useState<ServiceFields>();
  const [loadError, setLoadError] = useState('');
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [saving, setSaving] = useState(false);
  const [needsRestart, setNeedsRestart] = useState(false);
  const [showToken, setShowToken] = useState(false);
  const [tokenError, setTokenError] = useState(false);
  const [feedback, setFeedback] = useState<{ error: boolean; text: string }>();
  const tokenInput = useRef<HTMLInputElement>(null);
  const visible = activeTab === 'network';

  useEffect(() => {
    let active = true;
    void invoke<NetworkConfig>('get_network_config').then(snapshot => {
      if (!active) return;
      setConfig(snapshot);
      setFields({
        wsEnabled: snapshot.ws_enabled, wsPort: String(snapshot.ws_port),
        reportEnabled: snapshot.report_enabled, reportAllowLan: snapshot.report_allow_lan, reportPort: String(snapshot.report_port),
        reportToken: snapshot.report_token,
      });
    }).catch(error => { if (active) setLoadError(String(error)); });
    return () => { active = false; };
  }, [loadAttempt]);

  useEffect(() => { if (!visible) setShowToken(false); }, [visible]);

  function edit(change: Partial<ServiceFields>) {
    setFields(previous => previous && { ...previous, ...change });
    setFeedback(undefined);
    if ('reportEnabled' in change || 'reportToken' in change) setTokenError(false);
    if (change.reportEnabled === false) setShowToken(false);
  }

  async function save() {
    if (!config || !fields || saving) return;
    setFeedback(undefined);
    const reportToken = fields.reportToken.trim();
    if (fields.reportEnabled && (!reportToken || reportToken === 'change-this-token')) {
      setTokenError(true);
      tokenInput.current?.focus();
      return;
    }
    setTokenError(false);
    setSaving(true);
    const wsPort = parseInt(fields.wsPort, 10) || config.default_port;
    const reportPort = parseInt(fields.reportPort, 10) || config.report_default_port;
    try {
      const result = await invoke<SaveResult>('save_network_config', { ...fields, wsPort, reportPort, reportToken });
      setFields({ ...fields, wsPort: String(wsPort), reportPort: String(reportPort), reportToken });
      setConfig({
        ...config, ws_enabled: fields.wsEnabled, ws_port: wsPort, report_enabled: fields.reportEnabled, report_allow_lan: fields.reportAllowLan,
        report_port: reportPort, report_actual_port: result.reportActualPort, report_token: reportToken,
      });
      if (result.needsRestart) setNeedsRestart(true);
      setFeedback(result.reportError
        ? { error: true, text: t('settings.network.reportApplyFailed', { error: result.reportError }) }
        : { error: false, text: t('settings.network.saveSuccess') });
    } catch (cause) {
      const error = String(cause) === 'common.configSaveTimeout' ? t('common.configSaveTimeout') : String(cause);
      setFeedback({ error: true, text: t('settings.network.saveFailed', { error }) });
    } finally {
      setSaving(false);
    }
  }

  // Keep unsaved edits across category changes. Only links for the running
  // server use its saved token, never the draft in the input.
  if (!visible) return null;
  const reportUrl = config?.report_enabled && config.report_actual_port && config.report_token.trim()
    ? `http://127.0.0.1:${config.report_actual_port}/report?token=${encodeURIComponent(config.report_token.trim())}` : '';

  function endpoint(kind: 'ws' | 'http', configured: number, actual: number | null) {
    if (!actual) return null;
    const different = actual !== configured;
    const pending = kind === 'ws' && needsRestart;
    return (
      <div className="settings-service-endpoint">
        <span>{t('settings.network.currentPort')}</span>
        <code dir="ltr">{kind}://127.0.0.1:{actual}</code>
        {!pending && <span className={different ? 'settings-endpoint-fallback' : 'settings-endpoint-normal'}>
          {different ? t('settings.network.portFallback', { configured, actual }) : t('settings.network.portNormal')}
        </span>}
      </div>
    );
  }

  return (
    <div className="settings-services">
      <h3 className="group-title"><Cable size={17} aria-hidden />{t('settings.network.apiTitle')}</h3>
      {loadError && <div role="alert" className="settings-load-error">
        <AlertCircle size={16} /><span>{loadError}</span>
        <button type="button" className="btn btn-secondary" onClick={() => {
          setLoadError('');
          setLoadAttempt(i => i + 1);
        }}>{t('common.retry')}</button>
      </div>}
      {!config && !loadError && <p role="status">{t('common.loading')}</p>}
      {config && fields && (
        <form className="settings-group" noValidate onSubmit={event => { event.preventDefault(); void save(); }}>
          <div className="settings-row">
            <div className="row-label">
              <div className="row-title" data-workspace-field="settings.network.wsService">{t('settings.network.wsService')}</div>
              <div className="row-desc">{t('settings.network.wsServiceDesc')}</div>
            </div>
            <div className="row-control">
              <Switch aria-label={t('settings.network.wsService')} checked={fields.wsEnabled}
                disabled={saving} onChange={e => edit({ wsEnabled: e.target.checked })} />
            </div>
            {fields.wsEnabled && (
              <div className="settings-service-fields">
                <label className="settings-service-field">
                  <span>{t('settings.network.preferredPort')}</span>
                  <input className="settings-input" type="number" min="1024" max="65535" disabled={saving}
                    value={fields.wsPort} placeholder={String(config.default_port)}
                    onChange={e => edit({ wsPort: e.target.value })} />
                  <span className="row-desc">{t('settings.network.preferredPortDesc', { port: config.default_port })}</span>
                </label>
                {endpoint('ws', config.ws_port, config.actual_port)}
              </div>
            )}
          </div>
          <div className="settings-row">
            <div className="row-label">
              <div className="row-title" data-workspace-field="settings.network.reportService">{t('settings.network.reportService')}</div>
              <div className="row-desc">{t('settings.network.reportServiceDesc')}</div>
            </div>
            <div className="row-control">
              <Switch aria-label={t('settings.network.reportService')} checked={fields.reportEnabled}
                disabled={saving} onChange={e => edit({ reportEnabled: e.target.checked })} />
            </div>
            {fields.reportEnabled && (
              <div className="settings-service-fields">
                <div className="settings-service-field">
                  <span>{t('settings.network.reportAllowLan')}</span>
                  <Switch aria-label={t('settings.network.reportAllowLan')} checked={fields.reportAllowLan}
                    disabled={saving} onChange={e => edit({ reportAllowLan: e.target.checked })} />
                  <span className="row-desc">{t('settings.network.reportAllowLanDesc')}</span>
                </div>
                <label className="settings-service-field">
                  <span>{t('settings.network.reportPort')}</span>
                  <input className="settings-input" type="number" min="1024" max="65535" disabled={saving}
                    value={fields.reportPort} placeholder={String(config.report_default_port)}
                    onChange={e => edit({ reportPort: e.target.value })} />
                  <span className="row-desc">{t('settings.network.reportPortDesc', { port: config.report_default_port })}</span>
                </label>
                <div className="settings-service-field">
                  <label htmlFor="settings-report-token">{t('settings.network.reportToken')}</label>
                  <div className="settings-service-token">
                    <input id="settings-report-token" className="settings-input" ref={tokenInput}
                      type={showToken ? 'text' : 'password'} autoComplete="off" spellCheck={false}
                      aria-invalid={tokenError} aria-describedby="settings-token-hint"
                      disabled={saving} value={fields.reportToken} onChange={e => edit({ reportToken: e.target.value })} />
                    <button type="button" className="workspace-icon-btn" aria-pressed={showToken}
                      aria-label={t(showToken ? 'common.hide' : 'common.show')} title={t(showToken ? 'common.hide' : 'common.show')}
                      onClick={() => setShowToken(v => !v)}>
                      {showToken ? <EyeOff size={16} /> : <Eye size={16} />}
                    </button>
                    <button type="button" className="btn btn-secondary" disabled={saving}
                      onClick={() => edit({ reportToken: generateReportToken() })}>{t('settings.network.generateToken')}</button>
                  </div>
                  <span id="settings-token-hint" className={tokenError ? 'settings-service-error' : 'row-desc'}
                    role={tokenError ? 'alert' : undefined}>
                    {t(tokenError ? 'settings.network.reportTokenRequired' : 'settings.network.reportTokenDesc')}
                  </span>
                </div>
                {endpoint('http', config.report_port, config.report_actual_port)}
                {reportUrl && (
                  <div className="settings-service-links">
                    <span title={t('settings.network.reportUrlPreviewDesc')}>{t('settings.network.reportUrlPreview')}</span>
                    <button className="workspace-plain-btn" type="button" onClick={() => openLink(reportUrl)}>
                      {t('settings.network.reportUrlRaw')}<ArrowUpRight size={14} />
                    </button>
                    <button className="workspace-plain-btn" type="button" onClick={() => openLink(reportUrl + '&render=true')}>
                      {t('settings.network.reportUrlRendered')}<ArrowUpRight size={14} />
                    </button>
                  </div>
                )}
                <p className="row-desc">{t('settings.network.firewallHint')}</p>
              </div>
            )}
          </div>
          <div className="settings-network-actions">
            <div aria-live="polite">
              {feedback && <p role={feedback.error ? 'alert' : 'status'} className={feedback.error ? 'settings-service-error' : 'settings-endpoint-normal'}>
                {feedback.text}
              </p>}
              {needsRestart && <p className="settings-restart-hint"><AlertCircle size={15} />{t('settings.network.restartRequired')}</p>}
            </div>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              <Save size={15} />{saving ? t('common.saving') : t('settings.saveSettings')}
            </button>
          </div>
        </form>
      )}

      <h3 className="group-title" data-workspace-field="settings.network.externalTitle">
        <Globe size={17} aria-hidden />{t('settings.network.externalTitle')}
      </h3>
      <div className="settings-group">
        <div className="settings-row">
          <div className="row-label">
            <div className="row-title" data-workspace-field="settings.general.externalNetwork">{t('settings.general.externalNetwork')}</div>
            <div className="row-desc">{t('settings.general.externalNetworkDesc')}</div>
          </div>
          <div className="row-control">
            <Switch aria-label={t('settings.general.externalNetwork')} checked={externalNetworkEnabled}
              disabled={!generalLoaded} onChange={e => setExternalNetworkEnabled(e.target.checked)} />
          </div>
        </div>
        <div className="settings-row">
          <div className="row-label">
            <label className="row-title" data-workspace-field="settings.general.webdavAllowedDomains"
              htmlFor="settings-webdav-hosts">{t('settings.general.webdavAllowedDomains')}</label>
            <div className="row-desc">{t('settings.general.webdavAllowedDomainsDesc')}</div>
          </div>
          <div className="row-control settings-allowed-hosts">
            <input id="settings-webdav-hosts" className="settings-input" disabled={!generalLoaded}
              value={webdavAllowedDomains} onChange={e => setWebdavAllowedDomains(e.target.value)}
              placeholder="example.com, dav.example.org" />
          </div>
        </div>
        <div className="settings-row">
          <div className="row-title" data-workspace-field="settings.network.proxyTitle">{t('settings.network.proxyTitle')}</div>
          <button type="button" className="btn btn-secondary" onClick={() => openProxyManagement({ section: 'global' })}>
            {t('codex.proxy.management')}
          </button>
        </div>
      </div>
    </div>
  );
}
