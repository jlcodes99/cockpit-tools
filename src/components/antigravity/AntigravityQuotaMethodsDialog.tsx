import { useEffect, useRef, useState } from 'react';
import { setAntigravityDirectQuota } from '../../services/accountService';
import { useAccountStore } from '../../stores/useAccountStore';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ExternalLink } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { Account } from '../../types/account';
import { getAntigravityTierBadge } from '../../utils/account';
import { DiagnosticDialog, DiagnosticStatus } from '../DiagnosticDialog';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { canSwitchQuotaMethod } from './AntigravityQuotaStatusNotice';

export function AntigravityQuotaMethodsDialog({ account, subject, onClose }: {
  account: Account;
  subject: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const error = useModalErrorState();
  const tier = getAntigravityTierBadge(account.quota);
  const busy = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const [saving, setSaving] = useState(false);
  const direct = !!account.direct_quota;
  const changeMethod = async () => {
    if (busy.current) return;
    busy.current = true;
    setSaving(true);
    error.clear();
    let saved = false;
    try {
      await setAntigravityDirectQuota(account.id, !direct);
      saved = true;
      const store = useAccountStore.getState();
      await store.fetchAccounts({ fresh: true, background: true });
      await store.refreshQuota(account.id);
      if (mounted.current) onClose();
    } catch {
      error.report(t(saved ? 'accounts.agyQuota.switchedFailed' : 'common.operationFailedTitle'));
    } finally {
      busy.current = false;
      setSaving(false);
    }
  };
  const action = direct ? 'accounts.agyQuota.restoreCli' : 'accounts.agyQuota.enableDirect';
  const openHelp = async (url: string) => {
    error.clear();
    try {
      await openUrl(url);
    } catch {
      error.report(t('common.shared.authorizationBrowser.launchFailed'));
    }
  };
  return (
    <DiagnosticDialog title={t('accounts.agyQuota.methods')} subject={subject} onClose={onClose}
      badge={<span className={`tier-badge ${tier.className}`} title={tier.rawTier || tier.label}>{tier.label}</span>}
      context={t('accounts.agyQuota.selected', {
        method: t(direct ? 'accounts.agyQuota.directRisk' : 'accounts.agyQuota.official'),
      })}
      primaryAction={canSwitchQuotaMethod(account) && (
        <button type="button" className={`btn antigravity-quota-change ${direct ? 'btn-primary' : 'btn-danger'}`}
          disabled={saving} onClick={changeMethod}>
          {t(saving ? 'common.processing' : action)}
        </button>
      )}>
      <DiagnosticStatus success title={t('accounts.agyQuota.official')}>
        {t('accounts.agyQuota.officialHint')}
      </DiagnosticStatus>
      <div className="antigravity-query-risk">
        <DiagnosticStatus title={t('accounts.agyQuota.directRisk')}>
          {t('accounts.agyQuota.directWarning')} {t('accounts.agyQuota.directScope')}
        </DiagnosticStatus>
      </div>
      <div className="antigravity-error-actions">
        <button type="button" className="btn btn-secondary" onClick={() => void openHelp('https://antigravity.google/terms/')}>
          <ExternalLink size={14} /> <span>{t('accounts.agyQuota.terms')}</span>
        </button>
        <button type="button" className="btn btn-secondary" onClick={() => void openHelp('https://antigravity.google/docs/faq/')}>
          <ExternalLink size={14} /> <span>{t('accounts.agyQuota.faq')}</span>
        </button>
      </div>
      <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
    </DiagnosticDialog>
  );
}
