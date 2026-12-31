import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { RefreshCw } from 'lucide-react';
import { fingerprintDataRefreshPelican, fingerprintDataStatusPelican } from '../../../services/codexPelicanService';
import type { FingerprintDataStatus } from '../../../types/codexPelican';
import { pelicanError } from './pelicanUtils';

const noModels: string[] = [];

export function usePelicanFingerprintBank(enabled: boolean, models = noModels, revision = 0) {
  const [status, setStatus] = useState<FingerprintDataStatus | null>(null);
  const [pending, setPending] = useState<'check' | 'download' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const sequence = useRef(0);
  const load = useCallback(async (download: boolean) => {
    const seq = ++sequence.current;
    setPending(download ? 'download' : 'check');
    setError(null);
    try {
      const result = download
        ? await fingerprintDataRefreshPelican(true, models)
        : await fingerprintDataStatusPelican(models);
      if (seq !== sequence.current) return;
      setStatus(result);
      if (download && result.error) setError(result.error);
    } catch (cause) {
      if (seq !== sequence.current) return;
      setStatus(null);
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      if (seq === sequence.current) setPending(null);
    }
  }, [models]);
  useEffect(() => {
    setStatus(null);
    setPending(null);
    setError(null);
    if (enabled) void load(false);
    return () => { sequence.current++; };
  }, [enabled, load, revision]);
  return {
    status, pending, error, ready: enabled && !pending && status?.ready === true,
    refresh: () => { if (enabled && !pending) void load(true); },
    check: () => { if (enabled) void load(false); },
  };
}

export function PelicanFingerprintBank({ bank, busy, tokenizer = false, scheduled = false }: {
  bank: ReturnType<typeof usePelicanFingerprintBank>;
  busy: boolean;
  tokenizer?: boolean;
  scheduled?: boolean;
}) {
  const { t } = useTranslation();
  const { status, pending } = bank;
  const blocked = !pending && (!status?.ready || (scheduled && !status.calibrated) || (tokenizer && !status.tokenizerReady));
  return <div className="pelican-fp-bank-bar" data-blocked={blocked || undefined}>
    <div className="pelican-fp-bank-info" role="status">
      <strong>{t('pelican.fingerprint.bankTitle')}</strong>
      <span className="pelican-muted">
        {pending ? t('common.loading') : status?.ready
          ? t('pelican.fingerprint.bankReady', { models: status.modelCount ?? 0, date: status.builtAt?.slice(0, 10) || '—' })
          : t('pelican.fingerprint.bankUnavailable')}
      </span>
      {scheduled && bank.ready && status?.calibrated &&
        <span className="pelican-muted">{t('pelican.fingerprint.disclaimer')}</span>}
      {!pending && status?.ready && scheduled && !status.calibrated &&
        <span className="pelican-field-error">{t('pelican.fingerprint.probUnavailable')} · {t('pelican.error.fingerprintDataUnavailable')}</span>}
      {!pending && status?.ready && tokenizer && !status.tokenizerReady &&
        <span className="pelican-field-error">{t('pelican.fingerprint.tokenizerOptionLabel')} · {t('pelican.error.fingerprintDataUnavailable')}</span>}
      {bank.error && <span role="alert" className="pelican-field-error">{pelicanError(bank.error, t)}</span>}
    </div>
    <button type="button" className="btn btn-secondary" disabled={busy || !!pending} onClick={bank.refresh}>
      <RefreshCw size={13} className={pending ? 'pelican-spinner' : undefined} />
      {status?.ready ? t('pelican.fingerprint.bankRefresh') : t('pelican.fingerprint.bankDownloadNow')}
    </button>
  </div>;
}
