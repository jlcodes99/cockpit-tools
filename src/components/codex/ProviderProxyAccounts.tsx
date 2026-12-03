import { useCallback, useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  listProviderProxyAccounts, type ProviderProxyPlatform, type ProxyAccountRow,
} from '../../services/platformAccountProxyService';
import { providerAccountProxyApi } from '../../services/platformAccountProxyApi';
import type { AntigravityProxyView } from '../../services/antigravityProxyService';
import { proxySummary } from '../../utils/codexProxyPresentation';
import { focusProxyAccount } from '../../utils/proxyManagementNavigation';
import { useProviderAccountProxyStore } from '../../stores/useProviderAccountProxyStore';
import { PlatformAccountProxyDialog } from './PlatformAccountProxyDialog';
import { useCodexProxyWorkspace } from './CodexProxyWorkspaceContext';

export function ProviderProxyAccounts({ platform, accountId }: {
  platform: ProviderProxyPlatform;
  accountId?: string;
}) {
  const { t } = useTranslation();
  const { goSection } = useCodexProxyWorkspace();
  const api = useMemo(() => providerAccountProxyApi(platform), [platform]);
  const [accounts, setAccounts] = useState<ProxyAccountRow[]>([]);
  const views = useProviderAccountProxyStore((state) => state.views[platform]);
  const bindingFailed = useProviderAccountProxyStore((state) => state.failed[platform]);
  const loadBindings = useProviderAccountProxyStore((state) => state.load);
  const acceptBinding = useProviderAccountProxyStore((state) => state.accept);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const [revision, setRevision] = useState(0);
  const [editingId, setEditingId] = useState<string>();
  const editing = accounts.find((account) => account.id === editingId);
  const accept = useCallback((view: AntigravityProxyView) => {
    acceptBinding(platform, view);
  }, [acceptBinding, platform]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setFailed(false);
    void listProviderProxyAccounts(platform, t).then((values) => {
      if (active) setAccounts(values);
    }).catch(() => { if (active) setFailed(true); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [platform, t, revision]);
  useEffect(() => { void loadBindings(platform, true); }, [loadBindings, platform, revision]);

  return (
    <div className="codex-proxy-accounts">
      {(failed || bindingFailed) && <div role="alert" className="codex-proxy-page-error">
        {t('codex.proxy.runtimeReadFailed')}
        <button type="button" className="btn btn-secondary" onClick={() => setRevision((value) => value + 1)}>
          {t('common.retry')}
        </button>
      </div>}
      <div className="proxy-management-account-list">
        {accounts.map((account) => {
          const view = views?.[account.id];
          const mode = view?.error ? t('codex.proxy.modeStale') : view?.binding
            ? proxySummary(view.binding)
            : views ? t('proxyManagement.inheritsPlatform') : '—';
          return (
            <div className="proxy-management-account" key={account.id} aria-current={account.id === accountId || undefined}>
              <div className="proxy-management-identity">
                <strong title={account.displayName}>{account.displayName}</strong>
                <span className={`tier-badge ${account.planClass}`} title={account.planTitle ?? account.planLabel}>
                  {account.planLabel}
                </span>
              </div>
              <span className="proxy-management-binding" title={mode}>{mode}</span>
              <button type="button" className="btn btn-secondary compact" ref={account.id === accountId ? focusProxyAccount : undefined} onClick={() => setEditingId(account.id)}>
                {t('codex.proxy.managerAccounts.change')}
              </button>
            </div>
          );
        })}
      </div>
      {!accounts.length && !failed && <p role="status">{t(loading ? 'common.loading' : 'codex.proxy.emptyTitle')}</p>}
      {editing && <PlatformAccountProxyDialog key={editing.id}
        accountId={editing.id} accountName={editing.displayName} api={api} onSaved={accept}
        onClose={() => setEditingId(undefined)}
        onGoResources={() => { setEditingId(undefined); goSection('resources'); }} />}
    </div>
  );
}
