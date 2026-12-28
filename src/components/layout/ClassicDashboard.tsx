import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { EyeOff, Users } from 'lucide-react';
import { AnnouncementCenter } from '../AnnouncementCenter';
import { ManualHelpIconButton } from '../ManualHelpIconButton';
import { WorkspacePreviewPlatform } from '../workspace/WorkspaceAccountSummary';
import { workspaceReadSource } from '../workspace/workspaceAccountModel';
import type { WorkspaceHomeProps } from '../workspace/WorkspaceHome';
import { API_RELAY_LAYOUT_ENTRY_ID, usePlatformLayoutStore } from '../../stores/usePlatformLayoutStore';
import { isAccountPlatform, PLATFORM_PAGE_MAP, type PlatformId } from '../../types/platform';
import { normalizeDashboardCardPlatformId } from '../../pages/dashboardAccountHelpers';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { useSideNavEntries } from './useSideNavEntries';
import { usePagination, buildPaginationPageSizeStorageKey } from '../../hooks/usePagination';
import { PaginationControls } from '../PaginationControls';
import relayIcon from '../../assets/icons/apikey-fun.png';
import './ClassicDashboard.css';

const pageSizeKey = buildPaginationPageSizeStorageKey('dashboard');

function AllAccounts({ accounts, pending, unavailable }: Pick<WorkspaceHomeProps, 'accounts' | 'pending' | 'unavailable'>) {
  const { t } = useTranslation();
  const { pageItems, setPageSize, goToPreviousPage, goToNextPage, ...pagination } =
    usePagination({ items: accounts, storageKey: pageSizeKey });
  return (
    <section className="classic-directory" aria-label={t('dashboard.viewAllAccounts')}>
      {!accounts.length && !pending.length && (
        <div className="empty-state" role="status">{t(unavailable.length ? 'dashboard.readUnavailable' : 'dashboard.noAccount')}</div>
      )}
      <div className="classic-directory-grid" aria-busy={pending.length > 0}>
        {pageItems.map(({ platformId, id, render }) => (
          <article className="classic-directory-item" key={platformId + ':' + id}>
            <h3>{renderPlatformIcon(platformId, 16)} {getPlatformLabel(platformId, t)}</h3>
            <WorkspacePreviewPlatform.Provider value={platformId}>{render()}</WorkspacePreviewPlatform.Provider>
          </article>
        ))}
      </div>
      {pagination.totalPages > 1 && <PaginationControls {...pagination} onPageSizeChange={setPageSize}
        onPreviousPage={goToPreviousPage} onNextPage={goToNextPage} />}
    </section>
  );
}

export function ClassicDashboard(props: WorkspaceHomeProps) {
  const { t } = useTranslation();
  const [all, setAll] = useState(false);
  const { dashboardEntries } = useSideNavEntries(props.relayVisible);
  const hide = usePlatformLayoutStore(s => s.setHiddenEntry);
  const seen = new Set<PlatformId>();
  const visible = dashboardEntries.filter(entry => !entry.hidden);
  const incomplete = new Set([...props.pending, ...props.unavailable]);
  return (
    <div className="classic-dashboard">
      <div className="page-tabs-row">
        <div className="page-tabs-label">
          {t('nav.dashboard')}
          <ManualHelpIconButton className="header-action-btn dashboard-manual-btn" />
        </div>
        <div className="classic-dashboard-actions">
          <button type="button" className="header-action-btn" onClick={() => setAll(!all)}>
            {t(all ? 'common.back' : 'dashboard.viewAllAccounts')}
          </button>
          <button type="button" className="header-action-btn" onClick={props.onOpenLayout}>{t('platformLayout.title')}</button>
          <AnnouncementCenter onNavigate={props.onNavigate} variant="inline" trigger="button" />
        </div>
      </div>
      {props.pending.length > 0 && <span className="classic-pending" role="status">{t('common.loading')}</span>}
      {all ? <AllAccounts accounts={props.accounts} pending={props.pending} unavailable={props.unavailable} /> : <>
        <div className="classic-dashboard-counts">
          <div className="classic-stat">
            <span className="classic-stat-icon"><Users size={24} /></span>
            <span><small>{t('dashboard.totalAccounts')}</small><b>{incomplete.size ? '—' : props.totalAccounts ?? props.accounts.length}</b></span>
          </div>
          {visible.map(entry => {
            const id = entry.targetPlatformId;
            const group = entry.group;
            const ids = new Set(entry.platformIds.map(normalizeDashboardCardPlatformId));
            const count = [...ids].reduce((n, key) => n + props.platformCounts[key], 0);
            return (
              <button type="button" key={entry.id} className="classic-stat" title={entry.label}
                onClick={() => props.onNavigate(id ? PLATFORM_PAGE_MAP[id] : 'api-relay')}>
                <span className="classic-stat-icon">
                  {!id ? <img src={relayIcon} alt="" /> : group?.iconKind === 'custom' && group.iconCustomDataUrl
                    ? <img src={group.iconCustomDataUrl} alt="" /> : renderPlatformIcon(group?.iconPlatformId ?? id, 24)}
                </span>
                <span className="classic-stat-info">
                  <small className="workspace-truncate">{entry.label}</small>
                  <b>{!id ? 1 : id === 'codex_api_service' && ids.size === 1
                    ? props.codexService?.overview?.memberCount ?? '—' : [...ids].some(key => incomplete.has(workspaceReadSource(key))) ? '—' : count}</b>
                </span>
                {ids.size > 1 && <span className="classic-stat-extra">+{ids.size - 1}</span>}
              </button>
            );
          })}
        </div>
        <div className="classic-dashboard-platforms">
          {visible.map(entry => {
            const entryId = entry.id;
            if (entryId === API_RELAY_LAYOUT_ENTRY_ID) return null;
            const id = [entry.targetPlatformId, ...entry.platformIds]
              .find(id => id && (isAccountPlatform(id) || id === 'orca'));
            if (!id) return null;
            const platform = normalizeDashboardCardPlatformId(id);
            if (seen.has(platform)) return null;
            seen.add(platform);
            return <WorkspacePreviewPlatform.Provider key={platform} value={platform}>
              {props.renderPlatform(platform, <button type="button" className="header-action-btn header-icon-btn"
                onClick={() => hide(entryId, true)} aria-label={t('accounts.compact.hide')} title={t('accounts.compact.hide')}>
                <EyeOff size={14} />
              </button>)}
            </WorkspacePreviewPlatform.Provider>;
          })}
        </div>
      </>}
    </div>
  );
}
