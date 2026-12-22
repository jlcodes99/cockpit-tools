import { parseWakeupStructuredError } from '../../utils/wakeupRuntimeError';
import { AntigravityErrorMessage } from './AntigravityErrorDialog';
import { agyRenewalDetail, parseAntigravityFailure } from '../../utils/antigravityCliError';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccountStore } from '../../stores/useAccountStore';
import { recoveryKind, useAntigravityRecovery, type RecoveryRequest } from '../../services/antigravityRecovery';
import { cancelOAuthLogin, completeOAuthLogin, prepareOAuthUrl, submitOAuthCallbackUrl } from '../../services/accountService';
import { openAuthorizationLink } from '../../services/authorizationBrowserService';
import { formatAntigravitySwitchError } from '../../utils/antigravitySwitchError';
import { getAntigravityTierBadge } from '../../utils/account';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../../utils/privacy';
import { DiagnosticDialog, DiagnosticStatus } from '../DiagnosticDialog';
import { ExternalAuthorizationAction } from '../authorization/ExternalAuthorizationAction';
import { AntigravityCliUpgradeAction } from './AntigravityCliInstallGuide';
import { AntigravityAuthorizationCode } from './AntigravityAuthorizationCode';

export function AntigravityRecoveryDialog() {
  const request = useAntigravityRecovery(queue => queue[0]);
  return request ? <RecoveryDialog key={request.accountId + request.kind} request={request} /> : null;
}

function RecoveryDialog({ request }: { request: RecoveryRequest }) {
  const { t } = useTranslation();
  const account = useAccountStore(state => state.accounts.find(item => item.id === request.accountId));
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

  const open = async (browserId: string | null) => {
    if (!current() || busy.current) return;
    busy.current = true;
    setFailure('');
    try {
      let link = url;
      if (!link) {
        session.current = crypto.randomUUID();
        try {
          link = await prepareOAuthUrl(session.current, request.accountId);
        } catch (error) {
          session.current = '';
          if (current()) setFailure(String(error).replace(/^Error:\s*/, ''));
          return;
        }
        if (!current()) return;
        setUrl(link);
      }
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
  const browser = <ExternalAuthorizationAction
    platform="antigravity" accountId={request.accountId}
    label={t(url ? 'accounts.oauth.openGoogle' : pending ? 'accounts.oauth.authorizeNow' : 'common.reauthorize')}
    variant={url ? 'secondary' : 'primary'} disabled={submitting} onOpen={open}
  />;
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
    : login && !url ? browser : null;
  return (
    <DiagnosticDialog
      title={title} subject={account && maskSensitiveValue(account.email, isPrivacyModeEnabledByDefault())}
      badge={<span className={`tier-badge ${tier.className}`} title={tier.rawTier || tier.label}>{tier.label}</span>}
      onClose={close} closeLabel={account && !hasWebAction && kind !== 'region' ? t('common.cancel') : undefined}
      primaryAction={account ? primary : null}
    >
      {failure ? (
        <div ref={errorBox}>
          <DiagnosticStatus title={t('common.shared.oauth.failed')}>
            <AntigravityErrorMessage accountId={request.accountId} message={formatAntigravitySwitchError(t, failure)} />
          </DiagnosticStatus>
        </div>
      ) : account && original && !url
        ? <AntigravityErrorMessage accountId={request.accountId} message={original} />
        : <div className="diagnostic-dialog-message">{account ? message : t('instances.quota.accountMissing')}</div>}
      {account && url && <>
        {browser}
        <AntigravityAuthorizationCode inputRef={input} value={code} onChange={setCode}
          onSubmit={submit} submitting={submitting} ready />
      </>}
    </DiagnosticDialog>
  );
}
