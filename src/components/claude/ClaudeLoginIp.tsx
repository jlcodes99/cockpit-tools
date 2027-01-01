import { useEffect, useMemo, useRef, useState } from 'react';
import { Globe, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { checkClaudeLoginIp, type ClaudeLoginIpReport } from '../../services/claudeService';
import { codexCountryOptions } from '../../utils/codexProxyCountry';
import { ModalErrorMessage } from '../ModalErrorMessage';
import './ClaudeLoginIp.css';

export function ClaudeLoginIp({ compact = false }: { compact?: boolean }) {
  const { t, i18n } = useTranslation();
  const [state, setState] = useState<'idle' | 'checking' | 'failed' | ClaudeLoginIpReport>('idle');
  const pending = useRef<Promise<ClaudeLoginIpReport> | null>(null);
  useEffect(() => () => { pending.current = null; }, []);

  const check = async () => {
    if (pending.current) return;
    setState('checking');
    const request = checkClaudeLoginIp();
    pending.current = request;
    try {
      const result = await request;
      if (pending.current === request) setState(result);
    } catch {
      if (pending.current === request) setState('failed');
    } finally {
      if (pending.current === request) pending.current = null;
    }
  };

  const result = typeof state === 'object' ? state : null;
  const country = useMemo(() => result && (
    codexCountryOptions(i18n.language).find(({ value }) => value === result.country)?.label ?? result.country
  ), [i18n.language, result]);
  const hint = t('claude.loginIp.scope');
  const label = t(state === 'idle' ? 'claude.loginIp.check'
    : state === 'checking' ? 'common.loading' : 'claude.loginIp.recheck');

  return (
    <div className="claude-login-ip">
      <div className="claude-login-ip-row">
        <button type="button" className="btn btn-secondary btn-sm" title={hint}
          disabled={state === 'checking'} onClick={() => void check()}>
          {state === 'checking' ? <RefreshCw className="loading-spinner" size={14} /> : <Globe size={14} />}
          <span title={label}>{label}</span>
        </button>
        {(!compact || state !== 'idle') && <span className="claude-login-ip-hint">{hint}</span>}
      </div>
      {result && (
        <div className="claude-login-ip-result" role="status">
          <strong dir="ltr" title={result.ip}>{result.ip}</strong>
          <span>{country}</span>
          <time dateTime={new Date(result.checkedAt).toISOString()}>
            {new Date(result.checkedAt).toLocaleString(i18n.language)}
          </time>
        </div>
      )}
      {state === 'failed' && (compact
        ? <span role="alert">{t('claude.loginIp.failed')}</span>
        : <ModalErrorMessage message={t('claude.loginIp.failed')} />)}
    </div>
  );
}
