import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import type { PlatformId } from '../types/platform';
import './PlatformProxySettings.css';

export const PROXY_PLATFORMS = [
  ['codex', 'codex'],
  ['antigravity', 'antigravity'],
  ['claude', 'claude_manager'],
  ['cursor', 'cursor'],
  ['windsurf', 'windsurf'],
  ['kiro', 'kiro'],
  ['zed', 'zed'],
] as const satisfies readonly (readonly [string, PlatformId])[];

export type PlatformProxyId = (typeof PROXY_PLATFORMS)[number][0];

export function getPlatformProxyId(value: string): PlatformProxyId | undefined {
  return PROXY_PLATFORMS.find(([id, platform]) => value === id || value === platform)?.[0];
}

interface ProxyConfig {
  enabled: boolean;
  url: string;
  no_proxy: string;
}

export function ProxyModePicker({ label, children }: { label: string; children: ReactNode }) {
  return <div className="platform-proxy-modes" role="group" aria-label={label}>{children}</div>;
}

export function ProxyAddressFields({
  value,
  disabled,
  invalidUrl,
  onChange,
}: {
  value: Pick<ProxyConfig, 'url' | 'no_proxy'>;
  disabled: boolean;
  invalidUrl: boolean;
  onChange: (change: Partial<Pick<ProxyConfig, 'url' | 'no_proxy'>>) => void;
}) {
  const { t } = useTranslation();
  const urlInput = useRef<HTMLInputElement>(null);
  const urlErrorId = useId();
  useEffect(() => {
    if (invalidUrl && !disabled) urlInput.current?.focus();
  }, [invalidUrl, disabled]);
  return (
    <>
      <label className="platform-proxy-field">
        <span>{t('settings.network.proxyUrl')}</span>
        <input ref={urlInput} className="settings-input" value={value.url} disabled={disabled}
          aria-describedby={invalidUrl ? urlErrorId : undefined}
          dir="ltr" spellCheck={false} autoComplete="off" aria-invalid={invalidUrl}
          placeholder={t('settings.network.proxyUrlPlaceholder')}
          onChange={(event) => onChange({ url: event.target.value })} />
        {invalidUrl && <span id={urlErrorId} role="alert" className="platform-proxy-error">{t('antigravity.proxy.invalidUrl')}</span>}
      </label>
      <label className="platform-proxy-field">
        <span>{t('settings.network.proxyNoProxy')}</span>
        <input className="settings-input" value={value.no_proxy} disabled={disabled}
          dir="ltr" spellCheck={false}
          placeholder={t('settings.network.proxyNoProxyPlaceholder')}
          onChange={(event) => onChange({ no_proxy: event.target.value })} />
      </label>
    </>
  );
}

export function ProxySettingsActions({ saving, saved, error }: { saving: boolean; saved: boolean; error: string }) {
  const { t } = useTranslation();
  return (
    <div className="platform-proxy-actions">
      <button type="submit" className="btn btn-primary" disabled={saving}>
        {t(saving ? 'common.saving' : 'settings.saveSettings')}
      </button>
      {saved && <span role="status">{t('settings.network.saveSuccess')}</span>}
      {error && <span role="alert" className="platform-proxy-error">{t('settings.network.saveFailed', { error })}</span>}
    </div>
  );
}

export function PlatformProxySettings({
  platform,
  onSaved,
}: {
  platform: PlatformProxyId;
  onSaved?: (enabled: boolean) => void;
}) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<ProxyConfig>();
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    setError('');
    void invoke<ProxyConfig>('get_platform_proxy_config', { platform })
      .then((value) => { if (active) setDraft(value); })
      .catch((failure) => { if (active) setError(String(failure)); });
    return () => { active = false; };
  }, [platform, revision]);

  const update = (change: Partial<ProxyConfig>) => {
    setDraft((value) => value && { ...value, ...change });
    setSaved(false);
    setError('');
  };

  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (!draft || saving) return;
    setSaving(true);
    setSaved(false);
    setError('');
    try {
      const value = await invoke<ProxyConfig>('save_platform_proxy_config', { platform, proxy: draft });
      setDraft(value);
      setSaved(true);
      onSaved?.(value.enabled);
    } catch (failure) {
      setError(String(failure));
    } finally {
      setSaving(false);
    }
  };

  const title = t('proxyManagement.platformProxy');
  if (!draft) {
    return error ? (
      <div className="platform-proxy-actions">
        <span role="alert" className="platform-proxy-error">{error}</span>
        <button type="button" className="btn btn-secondary" onClick={() => setRevision((value) => value + 1)}>
          {t('common.retry')}
        </button>
      </div>
    ) : <p role="status">{t('common.loading')}</p>;
  }

  const invalidUrl = error === 'PROXY_INVALID_URL';
  return (
    <form className="platform-proxy-form" aria-label={title} onSubmit={save}>
      <p className="platform-proxy-hint">{t('proxyManagement.platformProxyHint')}</p>
      <ProxyModePicker label={title}>
        {([false, true] as const).map((enabled) => (
          <button type="button" key={String(enabled)} className="btn btn-secondary"
            aria-pressed={draft.enabled === enabled} disabled={saving} onClick={() => update({ enabled })}>
            {t(enabled ? 'codex.proxy.modeIndependent' : 'proxyManagement.inheritsDefault')}
          </button>
        ))}
      </ProxyModePicker>
      {draft.enabled && <ProxyAddressFields value={draft} disabled={saving} invalidUrl={invalidUrl} onChange={update} />}
      <ProxySettingsActions saving={saving} saved={saved} error={invalidUrl ? '' : error} />
    </form>
  );
}

export function GeneralPlatformProxySettings({ platform }: { platform: PlatformProxyId }) {
  const { t } = useTranslation();
  return (
    <div className="settings-row platform-proxy-general">
      <div className="row-title">{t('proxyManagement.platformProxy')}</div>
      <PlatformProxySettings platform={platform} />
    </div>
  );
}
