import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { getCodexServiceOverview, type CodexServiceOverview } from '../../services/codexLocalAccessService';
import { CODEX_LOCAL_ACCESS_STATUS_KEYS, resolveCodexLocalAccessRuntimeStatus } from '../../utils/codexLocalAccessStatus';
import { subscribeTauriEvent } from '../../utils/tauriEventListener';

const UPDATED = 'codex-local-access-state-updated';

export function CodexServiceStat() {
  const { t } = useTranslation();
  const [overview, setOverview] = useState<CodexServiceOverview | null>();
  useEffect(() => {
    let active = true;
    let reading = false;
    let changed = false;
    const refresh = async () => {
      if (reading) {
        changed = true;
        return;
      }
      reading = true;
      do {
        changed = false;
        try {
          const result = await getCodexServiceOverview();
          if (active && !changed) setOverview(result);
        } catch (error) {
          if (active && !changed) {
            console.warn('[Dashboard] Failed to read API service status', error);
            setOverview(null);
          }
        }
      } while (active && changed);
      reading = false;
    };
    void refresh();
    const unsubscribe = subscribeTauriEvent(UPDATED, refresh);
    window.addEventListener(UPDATED, refresh);
    window.addEventListener('focus', refresh);
    return () => {
      active = false;
      unsubscribe();
      window.removeEventListener(UPDATED, refresh);
      window.removeEventListener('focus', refresh);
    };
  }, []);

  if (!overview) {
    return <span className="dashboard-service-stat">{t(overview === null ? 'common.unknown' : 'common.loading')}</span>;
  }

  const status = resolveCodexLocalAccessRuntimeStatus(overview, overview);
  const label = t(CODEX_LOCAL_ACCESS_STATUS_KEYS[status]);
  const members = t('dashboard.serviceMembers');
  return (
    <span className="dashboard-service-stat" title={`${label} · ${members} ${overview.memberCount}`}>
      <span className={`dashboard-service-state is-${status}`}>{label}</span>
      <span className="dashboard-service-count">{members} <strong>{overview.memberCount}</strong></span>
    </span>
  );
}
