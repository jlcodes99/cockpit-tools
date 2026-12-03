import { Shield, ShieldCheck } from 'lucide-react';
import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import type { ProviderProxyPlatform } from '../../services/platformAccountProxyApi';
import { useProviderAccountProxyStore } from '../../stores/useProviderAccountProxyStore';
import { proxySummary } from '../../utils/codexProxyPresentation';
import { openProxyManagement } from '../../utils/proxyManagementNavigation';
import './ProviderAccountProxyButton.css';

export function ProviderAccountProxyButton({ platform, accountId }: {
  platform: ProviderProxyPlatform;
  accountId: string;
}) {
  const { t } = useTranslation();
  const load = useProviderAccountProxyStore((state) => state.load);
  const view = useProviderAccountProxyStore((state) => state.views[platform]?.[accountId]);
  const ready = useProviderAccountProxyStore((state) => Boolean(state.views[platform]));
  const failed = useProviderAccountProxyStore((state) => state.failed[platform]);
  useEffect(() => { void load(platform); }, [load, platform]);
  const bound = Boolean(view?.binding);
  const status = view?.error ? t('codex.proxy.modeStale') : view?.binding ? proxySummary(view.binding)
    : failed ? t('codex.proxy.runtimeReadFailed') : ready ? t('proxyManagement.inheritsPlatform') : t('common.loading');
  const label = `${t('codex.proxy.action')} · ${status}`;
  const Icon = bound ? ShieldCheck : Shield;

  return (
    <button type="button" className={`btn btn-secondary provider-account-proxy-chip${bound ? ' is-bound' : ''}`}
      title={label} aria-label={label} onClick={(event) => {
        event.stopPropagation();
        openProxyManagement({ section: 'accounts', platform, accountId });
      }}>
      <Icon size={13} aria-hidden="true" />
      <span>{t('codex.proxy.action')}</span>
    </button>
  );
}
