import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown, Info, X } from 'lucide-react';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import {
  areDurableUiSettingsHydrated, CODEX_API_ENTRY_GUIDE_KEY, hydrateDurableUiSettings, saveDurableUiSetting,
} from '../../utils/durableUiSettings';

interface Props {
  active: boolean;
  expanded: boolean;
  imported: number | null;
  action: string;
  dismissImport: () => void;
  expand: () => void;
}

// Keep the cue next to the control, including when the overview is scrolled or resized.
// A hidden keep-alive page or a temporarily missing preference is not a first visit.
export function CodexServiceGuide({ active, expanded, imported, action, expand, dismissImport }: Props) {
  const { t } = useTranslation();
  const seen = useDurableUiSetting(CODEX_API_ENTRY_GUIDE_KEY) === '1';
  const [ready, setReady] = useState(areDurableUiSettingsHydrated);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);
  const [closed, setClosed] = useState(false);
  const saved = useRef(false);
  useEffect(() => {
    if (ready || !active) return;
    let current = true;
    void hydrateDurableUiSettings().then(() => {
      if (current) setReady(true);
    }).catch(error => console.warn('[Codex] Could not load service guide preference', error));
    return () => { current = false; };
  }, [active, ready]);
  const remember = () => {
    if (saved.current || seen) return;
    saved.current = true;
    setBusy(true);
    setError(false);
    void saveDurableUiSetting(CODEX_API_ENTRY_GUIDE_KEY, '1').then(() => setClosed(true)).catch(error => {
      console.warn('[Codex] Could not save service guide preference', error);
      saved.current = false;
      setError(true);
    }).finally(() => setBusy(false));
  };
  if (!active) return null;
  if (imported !== null) {
    return <aside className="codex-shelf-guide is-import" role="status">
      <Info size={17} />
      <div>
        <strong>{t('codex.importApiService.guideTitle')}</strong>
        <p>{t('codex.importApiService.guideDescription', { count: imported, action })}</p>
      </div>
      <button type="button" className="workspace-plain-btn" onClick={dismissImport}>
        {t('codex.importApiService.later')}
      </button>
    </aside>;
  }
  if (!ready || seen || closed) return null;
  return (
    <aside className="codex-shelf-guide" role="region" aria-label={t('workspaceUi.serviceMoved')}>
      <Info size={17} />
      <div>
        <strong>{t('workspaceUi.serviceMoved')}</strong>
        <p>{t('workspaceUi.serviceHint')}</p>
        {error && <p role="alert">{t('workspaceUi.saveFailed')}</p>}
      </div>
      <div className="codex-shelf-guide-buttons">
        {!expanded && <button type="button" className="workspace-plain-btn" disabled={busy}
          onClick={() => { expand(); remember(); }}>
          <ChevronDown size={15} />{t('codex.localAccess.expandDetails')}
        </button>}
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={remember}>
          {t(error ? 'common.retry' : 'common.gotIt')}
        </button>
        {error && <button type="button" className="workspace-icon-btn" aria-label={t('common.close')}
          onClick={() => setClosed(true)}><X size={16} /></button>}
      </div>
    </aside>
  );
}
