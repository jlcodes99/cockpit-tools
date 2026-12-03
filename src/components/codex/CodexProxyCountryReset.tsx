import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { resetDamagedCodexProxyCountryPolicies } from '../../services/codexProxyCountryService';
import { ModalErrorMessage } from '../ModalErrorMessage';
import '../../styles/pages/codex-proxy-accounts.css';

export function CodexProxyCountryReset({ onReset }: { onReset?: () => void }) {
  const { t } = useTranslation();
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const [failed, setFailed] = useState(false);

  const reset = async () => {
    if (busy) return;
    setBusy(true);
    setFailed(false);
    try {
      await resetDamagedCodexProxyCountryPolicies();
      setDone(true);
      onReset?.();
    } catch {
      setFailed(true);
    } finally {
      setBusy(false);
    }
  };

  if (done) return <p role="status" className="codex-proxy-page-note">{t('common.success')}</p>;

  return <>
    {confirming && <p className="codex-proxy-page-note">{t('codex.proxy.country.resetHint')}</p>}
    {failed && <ModalErrorMessage message={t('codex.proxy.country.storage')} />}
    <div className="codex-proxy-account-check-actions">
      {confirming ? <>
        <button type="button" className="btn btn-secondary compact" disabled={busy}
          onClick={() => { setConfirming(false); setFailed(false); }}>{t('common.cancel')}</button>
        <button type="button" className="btn btn-primary compact" disabled={busy}
          onClick={() => { void reset(); }}>{t(busy ? 'common.saving' : 'codex.proxy.country.reset')}</button>
      </> : <button type="button" className="btn btn-secondary compact"
        onClick={() => setConfirming(true)}>{t('codex.proxy.country.reset')}</button>}
    </div>
  </>;
}
