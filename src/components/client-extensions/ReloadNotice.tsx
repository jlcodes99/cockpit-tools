import { AlertTriangle, CheckCircle2, Info, Loader2, RefreshCw, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { IconButton, targetName } from './Elements';
import type { Kind, Column } from './matrix';
import type { NoticeState } from './reload';
import { reloadQueues, useReloadNotices } from './reloadStore';

export function ReloadNotice({ kind, columns }: { kind: Kind; columns: Column[] }) {
  const { t } = useTranslation();
  const notices = useReloadNotices((s) => s[kind]);
  if (!notices.size) return null;
  const desktop = t('clientExtensions.reload.desktop');
  const suffixes = { desktop, cli: 'CLI', both: desktop + ' + CLI' };
  const groups = new Map<NoticeState, string[]>();
  for (const column of columns) {
    for (const target of column.targets) {
      for (const { state, channel } of notices.get(target.targetId) ?? []) {
        const names = groups.get(state) ?? [];
        const suffix = channel && suffixes[channel];
        names.push([targetName(target, columns), suffix].filter(Boolean).join(' · '));
        groups.set(state, names);
      }
    }
  }
  if (!groups.size) return null;
  const pending = groups.has('pending');
  const failed = groups.has('failed');
  const Icon = failed ? AlertTriangle : pending ? Loader2 : groups.has('manual') ? Info : CheckCircle2;
  return (
    <div className={'cx-reload' + (failed ? ' cx-reload-failed' : '')} role="status" aria-atomic="true">
      <Icon size={16} className={pending ? 'cx-spin' : undefined} aria-hidden="true" />
      <strong>{t('common.saved')}</strong>
      <div className="cx-reload-lines">
        {[...groups].map(([state, names]) => {
          const label = names.join(' / ');
          return (
            <div key={state} className="cx-reload-item">
              <span className="cx-truncate" title={label}>{label}</span>
              <span>{t('clientExtensions.reload.' + state)}</span>
            </div>
          );
        })}
      </div>
      {failed && (
        <button type="button" className="cx-text" onClick={reloadQueues[kind].retry}>
          <RefreshCw size={14} />
          {t('clientExtensions.reload.retry')}
        </button>
      )}
      <IconButton label={t('common.close')} onClick={reloadQueues[kind].dismiss}>
        <X size={15} />
      </IconButton>
    </div>
  );
}
