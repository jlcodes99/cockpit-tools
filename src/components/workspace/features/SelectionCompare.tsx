import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown, Columns2 } from 'lucide-react';
import type { PlatformId } from '../../../types/platform';
import type { UnifiedAccountPresentation } from '../../../presentation/platformAccountPresentation';
import { WorkspaceIdentity, WorkspaceMeter } from '../WorkspaceAccountSummary';
import { selectionPair } from './selectionPair';

interface Props<T> {
  rows: readonly T[];
  checked: ReadonlySet<string> | readonly string[];
  currentId?: string | null;
  platform: PlatformId;
  mask: (name: string) => string;
  present: (item: T) => UnifiedAccountPresentation;
  renderSource?: (item: T, current: ReactNode) => ReactNode;
}

export function SelectionCompare<T extends { id: string }>({ rows, checked, currentId, platform, mask, present, renderSource }: Props<T>) {
  const { t } = useTranslation();
  const pair = selectionPair(rows, checked, currentId);
  if (!pair) return null;
  const one = ('size' in checked ? checked.size : checked.length) === 1;
  return (
    <details className="workspace-pair">
      <summary>
        <Columns2 size={16} />{t(one ? 'workspaceUi.compareCurrent' : 'workspaceUi.compare')}<ChevronDown size={15} />
      </summary>
      <div className="workspace-pair-grid">
        {pair.map(item => {
          const current = item.id === currentId && <span className="workspace-status is-current">{t('dashboard.panels.current')}</span>;
          const source = renderSource?.(item, current);
          if (source) return <section key={item.id}>{source}</section>;
          const info = present(item);
          return <section key={item.id}>
            <div className="workspace-pair-name">
              <WorkspaceIdentity platform={platform} info={info} mask={mask} />
              {current}
            </div>
            {info.quotaItems.length === 0 ? <span>{t('dashboard.noData')}</span> :
              info.quotaItems.map(metric => (
                <div className="workspace-full-metric" key={metric.key}>
                  <WorkspaceMeter item={metric} />
                  {metric.resetText && <span className="workspace-account-note" title={metric.resetText}>{metric.resetText}</span>}
                </div>
              ))}
          </section>;
        })}
      </div>
    </details>
  );
}
