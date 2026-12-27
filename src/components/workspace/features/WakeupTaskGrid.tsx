import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { WorkspaceSearch } from '../WorkspaceSearch';
import { workspaceQuery } from '../workspaceNavigation';
import { getSnapshotPlanBadge, planFields, platformPlanBadgeClasses } from '../../../presentation/platformPlanBadge';
import { ResultSegments } from './ResultSegments';

// A display-only filter. The master switch and global task actions still receive the full task list.
export function WakeupTaskGrid<T>({ items, enabled, keywords, children }: {
  items: readonly T[];
  enabled: (item: T) => boolean;
  keywords: (item: T) => (string | undefined)[];
  children: (item: T) => ReactNode;
}) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<'all' | 'on' | 'off'>('all');
  const [query, setQuery] = useState('');
  const matches = workspaceQuery(query);
  const results = query.trim() ? items.filter(item => matches(keywords(item))) : items;
  const count = results.filter(enabled).length;
  const visible = status === 'all' ? results : results.filter(item => enabled(item) === (status === 'on'));
  return <>
    <ResultSegments<typeof status> value={status} name={t('common.status')} onChange={setStatus} items={[
      { value: 'all', label: t('accounts.filters.all'), count: results.length },
      { value: 'on', label: t('common.enabled'), count },
      { value: 'off', label: t('workspaceUi.notEnabled'), count: results.length - count },
    ]}>
      <WorkspaceSearch label={t('workspaceUi.searchTasks')} value={query} onChange={setQuery} />
    </ResultSegments>
    {visible.length ? <div className="wakeup-task-grid">{visible.map(item => children(item))}</div> :
      <div className="workspace-empty" role="status">
        <h3>{t('workspaceUi.noMatches')}</h3>
        <button type="button" className="btn btn-secondary" onClick={() => { setQuery(''); setStatus('all'); }}>
          {t('workspaceUi.resetFilters')}
        </button>
      </div>}
  </>;
}

export function TaskAccounts({ names, platform, plan }: {
  names: string[];
  platform: 'codex' | 'antigravity';
  plan: (index: number) => { planLabel: string; planClass: string } | undefined;
}) {
  const { t } = useTranslation();
  return <span className="workspace-task-accounts">
    {names.slice(0, 2).map((name, index) => {
      const badge = plan(index) ?? planFields(getSnapshotPlanBadge(platform, undefined, undefined, t));
      return <span className="workspace-task-identity" key={index}>
        <span className="workspace-truncate" dir="auto" title={name}>{name}</span>
        <span className={platformPlanBadgeClasses(platform, badge.planClass)}>{badge.planLabel}</span>
      </span>;
    })}
    {names.length > 2 && <span>+{names.length - 2}</span>}
  </span>;
}
