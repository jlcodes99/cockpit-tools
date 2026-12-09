import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { Check } from 'lucide-react';
import {
  PlatformProxySettings, PROXY_PLATFORMS, ProxyAddressFields, ProxyModePicker, ProxySettingsActions,
  type PlatformProxyId,
} from '../PlatformProxySettings';
import { AntigravityProxyAccountDialog } from '../antigravity/AntigravityProxyAccountDialog';
import { CodexProxyAccountsPage } from './CodexProxyAccountsPage';
import { ProviderProxyAccounts } from './ProviderProxyAccounts';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { useCodexProxyWorkspace } from './CodexProxyWorkspaceContext';
import { CodexProxyDirectHosts } from './CodexProxyDirectHosts';
import { useCodexProxyAccountName } from './useCodexProxyExitEditor';
import { useAccountStore } from '../../stores/useAccountStore';
import { useAntigravityProxyStore } from '../../stores/useAntigravityProxyStore';
import { getAntigravityTierBadge } from '../../utils/account';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { proxySummary } from '../../utils/codexProxyPresentation';
import { focusProxyAccount, PROXY_ACCOUNT_PLATFORMS, type ProxyAccountPlatform } from '../../utils/proxyManagementNavigation';
import './ProxyManagementSections.css';

interface DefaultProxy {
  enabled: boolean;
  url: string;
  no_proxy: string;
  platforms: string[] | null;
}

export function GlobalProxySection() {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<DefaultProxy | null>(null);
  const [selectedPlatforms, setSelectedPlatforms] = useState<string[]>([]);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    setError('');
    void invoke<DefaultProxy>('get_global_proxy_config').then((value) => {
      if (active) {
        setDraft(value);
        setSelectedPlatforms(value.platforms ?? []);
      }
    }).catch((failure) => {
      if (active) setError(String(failure));
    });
    return () => { active = false; };
  }, [revision]);

  const update = (change: Partial<DefaultProxy>) => {
    setDraft((value) => value && { ...value, ...change });
    setSaved(false);
    setError('');
  };

  const save = async () => {
    if (!draft || saving) return;
    setError('');
    setSaved(false);
    setSaving(true);
    try {
      await invoke('save_global_proxy_config', {
        enabled: draft.enabled,
        url: draft.url,
        noProxy: draft.no_proxy,
        platforms: draft.platforms,
      });
      setSaved(true);
    } catch (failure) {
      setError(String(failure));
    } finally {
      setSaving(false);
    }
  };

  if (!draft) {
    return error ? (
      <div role="alert" className="codex-proxy-page-error">
        {error}
        <button className="btn btn-secondary" onClick={() => setRevision((value) => value + 1)}>{t('common.retry')}</button>
      </div>
    ) : <p role="status">{t('common.loading')}</p>;
  }

  const invalidUrl = error === 'PROXY_INVALID_URL';
  const scopeIsSelected = draft.platforms !== null;
  const togglePlatform = (id: string, checked: boolean) => {
    const next = checked ? [...selectedPlatforms, id] : selectedPlatforms.filter((value) => value !== id);
    setSelectedPlatforms(next);
    update({ platforms: next });
  };

  return (
    <form className="proxy-management-default platform-proxy-form" aria-label={t('proxyManagement.defaultProxy')}
      onSubmit={(event) => { event.preventDefault(); void save(); }}>
      <div className="proxy-management-setting">
        <div>
          <strong>{t('settings.network.proxyEnabled')}</strong>
          <p>{t('proxyManagement.defaultHint')}</p>
        </div>
        <label className="switch">
          <input type="checkbox" checked={draft.enabled} disabled={saving}
            aria-label={t('settings.network.proxyEnabled')}
            onChange={(event) => update({ enabled: event.target.checked })} />
          <span className="slider" />
        </label>
      </div>
      {draft.enabled && (
        <>
          <ProxyAddressFields value={draft} disabled={saving} invalidUrl={invalidUrl} onChange={update} />
          <fieldset className="proxy-management-scope" disabled={saving}>
            <legend>{t('proxyManagement.scope')}</legend>
            <ProxyModePicker label={t('proxyManagement.scope')}>
              <button type="button" className="btn btn-secondary" aria-pressed={!scopeIsSelected}
                onClick={() => update({ platforms: null })}>{t('proxyManagement.all')}</button>
              <button type="button" className="btn btn-secondary" aria-pressed={scopeIsSelected}
                onClick={() => update({ platforms: selectedPlatforms })}>{t('proxyManagement.selected')}</button>
            </ProxyModePicker>
            {scopeIsSelected && (
              <div className="proxy-management-platform-grid">
                {PROXY_PLATFORMS.map(([id, platform]) => {
                  const label = getPlatformLabel(platform, t);
                  return (
                    <label key={id} className="proxy-management-platform-option">
                      <input type="checkbox" checked={selectedPlatforms.includes(id)}
                        onChange={(event) => togglePlatform(id, event.target.checked)} />
                      <Check size={15} className="proxy-management-platform-check" aria-hidden />
                      {renderPlatformIcon(platform, 16)}
                      <span title={label}>{label}</span>
                    </label>
                  );
                })}
              </div>
            )}
          </fieldset>
        </>
      )}
      <ProxySettingsActions saving={saving} saved={saved} error={invalidUrl ? '' : error} />
    </form>
  );
}

export function ProxyPlatformRulesSection() {
  const { t } = useTranslation();
  const [active, setActive] = useState<PlatformProxyId>('codex');
  const [overrides, setOverrides] = useState<string[]>();
  const [statusError, setStatusError] = useState(false);
  const [statusRevision, setStatusRevision] = useState(0);
  useEffect(() => {
    let mounted = true;
    setStatusError(false);
    void invoke<string[]>('get_platform_proxy_overrides')
      .then((value) => { if (mounted) setOverrides(value); })
      .catch(() => { if (mounted) setStatusError(true); });
    return () => { mounted = false; };
  }, [statusRevision]);

  return (
    <div className="proxy-management-settings">
      <div className="proxy-management-rule-grid" role="group" aria-label={t('proxyManagement.platformRules')}>
        {PROXY_PLATFORMS.map(([id, platform]) => {
          const label = getPlatformLabel(platform, t);
          const status = overrides && t(overrides.includes(id)
            ? 'codex.proxy.modeIndependent' : 'proxyManagement.inheritsDefault');
          return (
            <button type="button" key={id} className="btn btn-secondary proxy-management-rule"
              aria-pressed={id === active} onClick={() => setActive(id)}>
              {renderPlatformIcon(platform, 18)}
              <strong title={label}>{label}</strong>
              {status && <span title={status}>{status}</span>}
            </button>
          );
        })}
      </div>
      {statusError && <div className="platform-proxy-actions">
        <span role="alert" className="platform-proxy-error">{t('codex.proxy.runtimeReadFailed')}</span>
        <button type="button" className="btn btn-secondary" onClick={() => setStatusRevision((value) => value + 1)}>
          {t('common.retry')}
        </button>
      </div>}
      <div className="proxy-management-default">
        <PlatformProxySettings key={active} platform={active} onSaved={(enabled) => {
          setOverrides((value) => {
            if (!value) return value;
            return enabled ? [...new Set([...value, active])] : value.filter((id) => id !== active);
          });
        }} />
        {active === 'codex' && <div className="proxy-management-direct-hosts"><CodexProxyDirectHosts /></div>}
      </div>
    </div>
  );
}

function AntigravityProxyAccounts({ accountId }: { accountId?: string }) {
  const { t } = useTranslation();
  const accounts = useAccountStore((state) => state.accounts);
  const accountError = useAccountStore((state) => state.error);
  const loading = useAccountStore((state) => state.loading);
  const fetchAccounts = useAccountStore((state) => state.fetchAccounts);
  const { views, failed, reload } = useAntigravityProxyStore();
  const resolveName = useCodexProxyAccountName();
  const { goSection } = useCodexProxyWorkspace();
  const [editingId, setEditingId] = useState<string>();
  const editing = accounts.find((account) => account.id === editingId);
  useEffect(() => {
    void fetchAccounts({ background: accounts.length > 0 });
    void reload();
  // Refresh on entry. An account write updates the subscribed state.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fetchAccounts, reload]);

  return (
    <div className="codex-proxy-accounts">
      {(failed || accountError) && <div role="alert" className="codex-proxy-page-error">
        {t('codex.proxy.runtimeReadFailed')}
        <button className="btn btn-secondary" onClick={() => { void fetchAccounts({ fresh: true }); void reload(); }}>
          {t('common.retry')}
        </button>
      </div>}
      <div className="proxy-management-account-list">
        {accounts.map((account) => {
          const badge = getAntigravityTierBadge(account.quota);
          const name = resolveName({ id: account.id, email: account.email, account_name: account.name });
          const view = views[account.id];
          const mode = view?.error ? t('codex.proxy.modeStale') : view?.binding ? proxySummary(view.binding)
            : view?.legacyBound ? t('codex.proxy.legacyBoundHint') : t('proxyManagement.inheritsPlatform');
          return (
            <div className="proxy-management-account" key={account.id} aria-current={account.id === accountId || undefined}>
              <div className="proxy-management-identity">
                <strong title={name}>{name}</strong>
                <span className={`tier-badge ${badge.className}`} title={badge.rawTier || badge.label}>{badge.label}</span>
              </div>
              <span className="proxy-management-binding" title={mode}>{mode}</span>
              <button type="button" className="btn btn-secondary compact" ref={account.id === accountId ? focusProxyAccount : undefined} onClick={() => setEditingId(account.id)}>
                {t('codex.proxy.managerAccounts.change')}
              </button>
            </div>
          );
        })}
      </div>
      {!accounts.length && !failed && !accountError && <p role="status">{t(loading ? 'common.loading' : 'codex.proxy.emptyTitle')}</p>}
      {editing && <AntigravityProxyAccountDialog key={editing.id} account={editing}
        onClose={() => setEditingId(undefined)}
        onGoResources={() => { setEditingId(undefined); goSection('resources'); }} />}
    </div>
  );
}

export function ProxyPlatformAccounts({ platform = 'codex', accountId }: { platform?: ProxyAccountPlatform; accountId?: string }) {
  const { t } = useTranslation();
  const [active, setActive] = useState(() => PROXY_ACCOUNT_PLATFORMS.includes(platform) ? platform : 'codex');
  const selectedAccount = platform === active ? accountId : undefined;
  return (
    <>
      <div className="proxy-management-account-platforms">
        <SingleSelectDropdown variant="compact" value={active} ariaLabel={t('floatingCard.selectPlatform')}
          options={PROXY_ACCOUNT_PLATFORMS.map((id) => ({
            value: id, label: getPlatformLabel(id, t), leadingIcon: renderPlatformIcon(id, 16),
          }))}
          onChange={(value) => {
            const next = PROXY_ACCOUNT_PLATFORMS.find((id) => id === value);
            if (next) setActive(next);
          }} />
      </div>
      {active === 'codex' ? <CodexProxyAccountsPage /> : active === 'antigravity'
        ? <AntigravityProxyAccounts accountId={selectedAccount} />
        : <ProviderProxyAccounts key={active} platform={active} accountId={selectedAccount} />}
    </>
  );
}
