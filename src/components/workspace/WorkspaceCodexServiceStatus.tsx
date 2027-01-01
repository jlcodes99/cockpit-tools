import { useTranslation } from 'react-i18next';
import { CODEX_LOCAL_ACCESS_STATUS_KEYS, resolveCodexLocalAccessRuntimeStatus } from '../../utils/codexLocalAccessStatus';
import type { WorkspaceCodexService } from './useWorkspaceCodexService';

export function WorkspaceCodexServiceStatus({ service }: { service: WorkspaceCodexService }) {
  const { t, i18n } = useTranslation();
  const { overview, failed } = service;
  const status = !overview ? (failed ? 'failed' : 'loading') : !overview.configured ? 'unconfigured'
    : resolveCodexLocalAccessRuntimeStatus(overview, overview);
  const label = t(status === 'loading' ? 'common.loading' : status === 'failed' ? 'common.unknown'
    : status === 'unconfigured' ? 'codex.localAccess.statusUnconfigured' : CODEX_LOCAL_ACCESS_STATUS_KEYS[status]);
  const members = overview?.configured ? overview.memberCount.toLocaleString(i18n.resolvedLanguage || i18n.language) : null;
  return (
    <dl className="workspace-codex-service-status" aria-live="polite">
      <div>
        <dt className="workspace-truncate" title={t('common.status')}>{t('common.status')}</dt>
        <dd data-state={status} title={label}>
          <span>{label}</span>
          {failed && <button type="button" className="workspace-plain-btn" onClick={service.retry}>{t('common.retry')}</button>}
        </dd>
      </div>
      {members !== null && <div>
        <dt className="workspace-truncate" title={t('dashboard.serviceMembers')}>{t('dashboard.serviceMembers')}</dt>
        <dd title={members}>{members}</dd>
      </div>}
    </dl>
  );
}
