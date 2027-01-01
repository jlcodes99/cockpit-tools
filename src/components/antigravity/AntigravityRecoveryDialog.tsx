import { parseWakeupStructuredError } from '../../utils/wakeupRuntimeError';
import { AntigravityErrorMessage } from './AntigravityErrorDialog';
import { agyRenewalDetail, parseAntigravityFailure } from '../../utils/antigravityCliError';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccountStore } from '../../stores/useAccountStore';
import { recoveryKind, useAntigravityRecovery, type RecoveryRequest } from '../../services/antigravityRecovery';
import { type AntigravityLoginMode, cancelOAuthLogin, completeOAuthLogin, prepareOAuthUrl, submitOAuthCallbackUrl } from '../../services/accountService';
import { openAuthorizationLink } from '../../services/authorizationBrowserService';
import { formatAntigravitySwitchError } from '../../utils/antigravitySwitchError';
import { getAntigravityTierBadge } from '../../utils/account';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../../utils/privacy';
import { DiagnosticDialog, DiagnosticStatus } from '../DiagnosticDialog';
import { AntigravityAuthorizationActions } from './AntigravityAuthorizationActions';
import { AntigravityCliUpgradeAction } from './AntigravityCliInstallGuide';
import { AntigravityLoginModeSelect } from './AntigravityLoginModeSelect';
import { AntigravityQuotaMethodsDialog } from './AntigravityQuotaMethodsDialog';
import { AntigravityAuthorizationCode } from './AntigravityAuthorizationCode';

export function AntigravityRecoveryDialog() {
  const request = useAntigravityRecovery(queue => queue[0]);
  return request ? <RecoveryDialog key={request.accountId + request.kind} request={request} /> : null;
}

function RecoveryDialog({ request }: { request: RecoveryRequest }) {
  const { t } = useTranslation();
  const account = useAccountStore(state => state.accounts.find(item => item.id === request.accountId));
  const [mode, setMode] = useState<AntigravityLoginMode>('unified');
  const [showMethods, setShowMethods] = useState(false);
  const [preparing, setPreparing] = useState(false);
  const [url, setUrl] = useState('');
  const [code, setCode] = useState('');
  const [failure, setFailure] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const errorBox = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (failure) errorBox.current?.scrollIntoView({ block: 'nearest' });
    else if (url) input.current?.focus();
  }, [failure, url]);
  const busy = useRef(false);
  const session = useRef('');
  const current = () => useAntigravityRecovery.getState()[0] === request;
  const close = () => {
    if (session.current && current()) void cancelOAuthLogin(session.current).catch(console.error);
    request.finish(false);
  };
  const resume = () => request.finish(true);

  const prepare = async (selected: AntigravityLoginMode) => {
    const id = crypto.randomUUID();
    session.current = id;
    setPreparing(true);
    try {
      const link = await prepareOAuthUrl(id, request.accountId, selected);
      if (!current() || session.current !== id) {
        void cancelOAuthLogin(id).catch(console.error);
        return;
      }
      setUrl(link);
      return link;
    } catch (error) {
      if (current() && session.current === id) {
        session.current = '';
        setFailure(String(error).replace(/^Error:\s*/, ''));
      }
    } finally {
      if (current() && (!session.current || session.current === id)) setPreparing(false);
    }
  };

  const changeMode = (next: AntigravityLoginMode) => {
    if (next === mode || submitting || !current()) return;
    if (session.current) void cancelOAuthLogin(session.current).catch(console.error);
    setMode(next);
    setFailure('');
    setUrl('');
    setCode('');
    void prepare(next);
  };

  const getLink = async () => {
    if (!current() || busy.current || (!url && session.current)) return;
    setFailure('');
    return url || prepare(mode);
  };

  const open = async (browserId: string | null) => {
    const link = await getLink();
    if (!link || !current()) return;
    busy.current = true;
    try {
      await openAuthorizationLink(browserId, link);
    } finally {
      busy.current = false;
    }
  };

  const submit = async () => {
    if (!current() || !account || busy.current || !code.trim() || !url) return;
    busy.current = true;
    setSubmitting(true);
    setFailure('');
    try {
      await submitOAuthCallbackUrl(session.current, code.trim());
      if (!current()) return;
      const saved = await completeOAuthLogin(session.current, undefined, account.email);
      session.current = '';
      void useAccountStore.getState().fetchAccounts({ fresh: true, background: true });
      if (saved.id !== request.accountId || saved.email.toLowerCase() !== account.email.toLowerCase()) {
        throw new Error('ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH');
      }
      resume();
    } catch (error) {
      if (!current()) return;
      session.current = '';
      setUrl('');
      setCode('');
      setFailure(String(error).replace(/^Error:\s*/, ''));
    } finally {
      busy.current = false;
      setSubmitting(false);
    }
  };

  const { kind, error } = request;
  const original = agyRenewalDetail(String(error).replace(/^(?:Error: )?(?:Account error: )?/, ''))
    ?? parseWakeupStructuredError(String(error))?.message
    ?? (kind === 'region' ? account?.agy_quota_check?.error?.detail : undefined);
  const detail = original && parseAntigravityFailure(original);
  const hasWebAction = detail && (detail.validationUrl || detail.appealUrl);
  const login = !hasWebAction && (kind === 'login' || kind === 'scope');
  const pending = account?.pending_oauth;
  const tier = getAntigravityTierBadge(account?.quota);
  const subject = account && maskSensitiveValue(account.email, isPrivacyModeEnabledByDefault());
  if (showMethods && account) {
    return <AntigravityQuotaMethodsDialog account={account} subject={subject ?? ''} onClose={() => setShowMethods(false)} />;
  }
  const title = login
    ? t(url ? 'accounts.oauth.modeUnified' : pending ? 'codex.pendingAuth.badge' : 'common.shared.oauth.reauthorizationRequired')
    : t('common.operationFailedTitle');
  const message = login
    ? t(url || pending ? 'accounts.oauth.unifiedHint' : kind === 'scope' ? 'messages.antigravityInsufficientScope' : 'messages.antigravityResumeLogin')
    : kind === 'retry' && !String(error).includes('ANTIGRAVITY_CLI_PROBE_') ? t('messages.antigravityRenewalFailed')
    : kind === 'region' ? account?.agy_quota_check?.error?.detail || t('accounts.agyQuota.regionIneligible')
    : formatAntigravitySwitchError(t, error);
  const primary = hasWebAction ? null
    : kind === 'install' ? <AntigravityCliUpgradeAction onReady={resume} />
    : kind === 'retry' ? <button type="button" className="btn btn-primary" onClick={resume}>{t('common.retry')}</button>
    : recoveryKind(failure) === 'install' ? <AntigravityCliUpgradeAction onReady={() => setFailure('')} />
    : null;
  return (
    <DiagnosticDialog
      title={title} subject={subject}
      badge={<span className={`tier-badge ${tier.className}`} title={tier.rawTier || tier.label}>{tier.label}</span>}
      onClose={close} closeLabel={account && !hasWebAction && kind !== 'region' ? t('common.cancel') : undefined}
      primaryAction={account ? primary : null}
    >
      {account && login && (
        <AntigravityLoginModeSelect value={mode} disabled={submitting} onChange={changeMode} />
      )}
      {failure ? (
        <div ref={errorBox}>
          <DiagnosticStatus title={t('common.shared.oauth.failed')}>
            <AntigravityErrorMessage
              accountId={request.accountId}
              message={formatAntigravitySwitchError(t, failure)}
              onTryLegacy={login && mode === 'unified' && recoveryKind(failure) !== 'install'
                ? () => changeMode('legacy') : undefined}
            />
          </DiagnosticStatus>
        </div>
      ) : account && original && !url
        ? <AntigravityErrorMessage accountId={request.accountId} message={original} />
        : <div className="diagnostic-dialog-message">{account ? message : t('instances.quota.accountMissing')}</div>}
      {account && kind === 'region' && (
        <div className="antigravity-error-actions">
          <button type="button" className="btn btn-secondary" onClick={() => setShowMethods(true)}>
            {t('accounts.agyQuota.methods')}
          </button>
        </div>
      )}
      {account && login && recoveryKind(failure) !== 'install' && (
        <AntigravityAuthorizationActions
          key={mode}
          accountId={request.accountId}
          url={url}
          prepareLink={getLink}
          label={t(preparing ? 'common.shared.oauth.preparing' : url ? 'accounts.oauth.openGoogle'
            : pending ? 'accounts.oauth.authorizeNow' : 'common.reauthorize')}
          variant={url ? 'secondary' : 'primary'}
          disabled={submitting || preparing}
          onOpen={open}
        />
      )}
      {account && url && (
        <AntigravityAuthorizationCode inputRef={input} value={code} onChange={setCode}
          onSubmit={submit} submitting={submitting} ready />
      )}
    </DiagnosticDialog>
  );
}
