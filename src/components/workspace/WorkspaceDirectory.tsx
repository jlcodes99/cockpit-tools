import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowDown, ArrowUp, Check, ChevronDown, Pin, PinOff, Users } from 'lucide-react';
import { getPlatformLabel } from '../../utils/platformMeta';
import { isAccountPlatform, type PlatformId } from '../../types/platform';
import { CodexServiceStat } from '../codex/CodexServiceStat';
import { workspaceReadSource } from './workspaceAccountModel';
import type { WorkspaceHomeProps } from './WorkspaceHome';
import { WorkspacePreviewPlatform } from './WorkspaceAccountSummary';
import { WorkspaceSearch } from './WorkspaceSearch';
import { workspaceQuery } from './workspaceNavigation';
import { useWorkspaceCatalog, WorkspaceIcon, type WorkspaceDestination } from './useWorkspaceCatalog';
import { useWorkspace } from './WorkspaceProvider';
import { useApiKeyFunCampaign } from '../../hooks/useApiKeyFunCampaign';
import './workspaceDirectory.css';

type DirectoryProps = Pick<WorkspaceHomeProps, 'pending' | 'unavailable' | 'platformCounts'
  | 'onNavigate' | 'renderPlatform'> & {
  onViewAccounts: (id: PlatformId) => void;
  starting?: boolean;
};

export function WorkspaceDirectory({
  pending, unavailable, platformCounts, onNavigate, renderPlatform, onViewAccounts, starting,
}: DirectoryProps) {
  const { t } = useTranslation();

  const [withAccounts, setWithAccounts] = useState(false);
  const onlyAdded = withAccounts;
  const { favorites: pinned, remaining: others, movePin, togglePin } = useWorkspaceCatalog();
  const { visit } = useWorkspace();
  const campaign = useApiKeyFunCampaign();
  const [query, setQuery] = useState('');
  const [preview, setPreview] = useState<PlatformId | null>(null);
  const [editing, setEditing] = useState(false);
  const matches = workspaceQuery(query);
  const filter = (item: WorkspaceDestination) => item.id === 'api-relay'
    ? !starting && !onlyAdded && matches([item.entry.label, item.group, item.id])
    : (!onlyAdded || (isAccountPlatform(item.id) && platformCounts[item.id] > 0)) &&
    matches([item.entry.label, item.group, item.id, getPlatformLabel(item.id, t)]);
  const favorites = pinned.filter(filter);
  const remaining = others.filter(filter);
  const sorting = editing && !onlyAdded && !query.trim() && favorites.length > 1;

  function renderItem(platform: WorkspaceDestination) {
    const { id, entry, page, group } = platform;
    const index = favorites.indexOf(platform);
    const isPinned = index >= 0;
    const pinLabel = t(isPinned ? 'workspaceUi.unpin' : 'workspaceUi.pin');
    const manage = t('workspaceUi.openPlatform', { name: entry.label });
    const service = id === 'codex_api_service';
    const relay = id === 'api-relay';
    const source = relay ? null : workspaceReadSource(id);
    const count = relay ? 0 : platformCounts[id];
    const countLabel = !source ? '' : pending.includes(source) && !count ? t('common.loading')
      : unavailable.includes(source) && !count ? t('common.unknown')
      : t('workspaceUi.accountCount', { count });
    const expanded = preview === id;
    const overview = t('workspaceUi.preview');
    return (
      <section key={id} className={`workspace-catalog-row${expanded ? ' is-open' : ''}`} aria-label={entry.label}>
        <div className="workspace-catalog-line">
          <button type="button" className="workspace-catalog-open" title={manage} onClick={() => { visit(id); onNavigate(page); }}>
            <WorkspaceIcon platform={platform} size={26} />
            <span className="workspace-catalog-label">
              <strong className="workspace-truncate">{entry.label}</strong>
              {group && group !== entry.label && <span className="workspace-truncate" title={group}>{group}</span>}
            </span>
          </button>
          {isPinned && sorting ? (
            <div className="workspace-catalog-move">
              <button type="button" className="workspace-icon-btn" title={t('common.shared.sort.moveUp')}
                aria-label={t('common.shared.sort.moveUp')} disabled={index === 0}
                onClick={() => movePin(id, favorites[index - 1].id)}><ArrowUp size={15} /></button>
              <button type="button" className="workspace-icon-btn" title={t('common.shared.sort.moveDown')}
                aria-label={t('common.shared.sort.moveDown')} disabled={index === favorites.length - 1}
                onClick={() => movePin(id, favorites[index + 1].id)}><ArrowDown size={15} /></button>
            </div>
          ) : (
            <div className="workspace-catalog-count">
              {relay ? (campaign && <span>{t('apiKeyFun.campaign.badge')}</span>)
                : service ? <CodexServiceStat /> : isAccountPlatform(id) && (
                <button type="button" className="workspace-plain-btn" title={t('dashboard.viewAllAccounts')}
                  onClick={() => onViewAccounts(id)}>
                  <Users size={14} /><span className="workspace-truncate">{countLabel}</span>
                </button>
              )}
            </div>
          )}
          <div className="workspace-catalog-actions">
            {!service && !relay && <button type="button" className="workspace-icon-btn workspace-preview-toggle"
              title={overview} aria-label={overview} aria-expanded={expanded}
              onClick={() => setPreview(expanded ? null : id)}>
              <ChevronDown size={16} />
            </button>}
            <button type="button" className="workspace-icon-btn workspace-pin" title={pinLabel} aria-label={pinLabel}
              aria-pressed={isPinned} onClick={() => togglePin(id)}>
              {isPinned && editing ? <PinOff size={16} /> : <Pin size={16} />}
            </button>
          </div>
        </div>
        {expanded && !service && (
          <div className="workspace-platform-preview">
            <WorkspacePreviewPlatform.Provider value={id}>{renderPlatform(id)}</WorkspacePreviewPlatform.Provider>
          </div>
        )}
      </section>
    );
  }

  return (
    <div className="workspace-directory">
      <div className="workspace-account-filters">
        <WorkspaceSearch label={t('workspaceUi.searchPlatforms')} value={query} onChange={setQuery} />
        <div className="workspace-segments" role="group" aria-label={t('workspaceUi.platforms')}>
          <button className="workspace-segment" type="button" aria-pressed={!withAccounts}
            onClick={() => setWithAccounts(false)}>{t('workspaceUi.allPlatforms')}</button>
          <button className="workspace-segment" type="button" aria-pressed={withAccounts}
            onClick={() => { setWithAccounts(true); setEditing(false); }}>{t('workspaceUi.withAccounts')}</button>
        </div>
      </div>
      {favorites.length > 0 && (
        <div className="workspace-directory-group">
          <div className="workspace-section-title">
            <h2>{t('workspaceUi.pinned')} <span>{favorites.length}</span></h2>
            {!onlyAdded && favorites.length > 1 && !query.trim() && (
              <button type="button" className="workspace-plain-btn" aria-pressed={sorting}
                onClick={() => setEditing(value => !value)}>
                {sorting && <Check size={16} />}<span className="workspace-truncate">{t(sorting ? 'common.done' : 'common.edit')}</span>
              </button>
            )}
          </div>
          <div className="workspace-directory-grid">{favorites.map(renderItem)}</div>
        </div>
      )}
      {remaining.length > 0 && (
        <div className="workspace-directory-group">
          <div className="workspace-section-title">
            <h2>{t(favorites.length ? 'workspaceUi.otherPlatforms' : 'workspaceUi.allPlatforms')} <span>{remaining.length}</span></h2>
          </div>
          <div className="workspace-directory-grid">{remaining.map(renderItem)}</div>
        </div>
      )}
      {!favorites.length && !remaining.length && <div className="workspace-empty" role="status">
        <h2>{t(onlyAdded && pending.length ? 'common.loading' :
          onlyAdded && unavailable.length ? 'dashboard.readUnavailable' : 'workspaceUi.noMatches')}</h2>
        <button type="button" className="btn btn-secondary" onClick={() => { setQuery(''); setWithAccounts(false); }}>
          {t('workspaceUi.resetFilters')}
        </button>
      </div>}
    </div>
  );
}
