import { useEffect, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { ChevronDown, CircleAlert, LoaderCircle, RotateCw } from 'lucide-react';
import { DialogFrame } from '../DialogFrame';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { cliCreditWarning } from '../workbuddy/WorkbuddyCliCreditSummary';
import { CodebuddyQuotaCreditsSummary } from '../codebuddy-suite/CodebuddyQuotaCreditsSummary';
import { useDurableUiBooleanSetting } from '../../hooks/useDurableUiSetting';
import { cliCreditGroups } from '../../presentation/codebuddyCli';
import { getPlatformPlanBadge } from '../../presentation/platformPlanBadge';
import { listCliUsage, type CliUsage } from '../../services/codebuddyCliService';
import type { CodebuddyCliLogin } from '../../stores/useCodebuddyCliLoginStore';
import { parseDateTimeToEpoch } from '../../utils/codebuddy-suite/parser';

export type CliMask = (text: string) => string;

export function CliAccountNotice() {
  const { t } = useTranslation();
  const [collapsed, setCollapsed] = useDurableUiBooleanSetting('agtools.codebuddy_cli.flow_notice_collapsed', true);
  return (
    <div className={'ghcp-flow-notice' + (collapsed ? ' collapsed' : '')} role="note">
      <button type="button" className="ghcp-flow-notice-toggle" aria-expanded={!collapsed}
        onClick={() => setCollapsed(value => !value)}>
        <span className="ghcp-flow-notice-title">
          <CircleAlert size={16} /><span>{t('codebuddyCliLogin.guideTitle')}</span>
        </span>
        <ChevronDown size={16} className={'ghcp-flow-notice-arrow' + (collapsed ? ' collapsed' : '')} />
      </button>
      {!collapsed && (
        <div className="ghcp-flow-notice-body">
          <div className="ghcp-flow-notice-desc">{t('codebuddyCliLogin.guideLogin')}</div>
          <ul className="ghcp-flow-notice-list">
            <li>{t('codebuddyCliLogin.guideLocal')}</li>
            <li>{t('codebuddyCliLogin.guideNetwork')}</li>
            <li>{t('codebuddyCliLogin.guideLaunch')}</li>
          </ul>
        </div>
      )}
    </div>
  );
}

export function CliPlan({ account }: { account: CodebuddyCliLogin }) {
  const { t } = useTranslation();
  const plan = getPlatformPlanBadge('codebuddy_cli', account, t);
  return <span className={'tier-badge account-picker-plan ' + plan.className} title={plan.title ?? plan.label}>{plan.label}</span>;
}

export function CliIdentity({ account, mask }: { account: CodebuddyCliLogin; mask: CliMask }) {
  const name = mask(account.name);
  return <div className="cb-cli-identity"><span dir="auto" title={name}>{name}</span><CliPlan account={account} /></div>;
}

export function CliAccountPicker({ accounts, selected, mask, onChange, disabled }: {
  accounts: CodebuddyCliLogin[]; selected: string; mask: CliMask;
  onChange: (id: string) => void; disabled?: boolean;
}) {
  const { t } = useTranslation();
  return <SingleSelectDropdown className="cb-cli-account-picker" ariaLabel={t('codebuddyCli.account')}
    placeholder={t('codebuddyCli.account')} value={selected} disabled={disabled || !accounts.length}
    search={{ label: t('common.search'), emptyLabel: t('common.shared.noMatch.title') }}
    onChange={onChange} options={accounts.map(account => ({
      value: account.id, label: mask(account.name), title: mask(account.name), badge: <CliPlan account={account} />,
    }))} />;
}

export function CliConfirm({ title, children, confirm, onClose, onSubmit }: {
  title: string; children: ReactNode; confirm: string; onClose: () => void; onSubmit: () => Promise<void>;
}) {
  const { t } = useTranslation();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const submit = async () => {
    if (pending) return;
    setPending(true);
    setError('');
    try { await onSubmit(); onClose(); }
    catch (reason) { setError(reason instanceof Error ? reason.message : String(reason)); }
    finally { setPending(false); }
  };
  return createPortal(<div className="modal-overlay">
    <DialogFrame className="modal cb-cli-confirm" title={title} onClose={onClose}>
      <div className="modal-body">
        <ModalErrorMessage message={error} />
        {children}
      </div>
      <div className="modal-footer">
        <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.cancel')}</button>
        <button type="button" className="btn btn-danger" disabled={pending} onClick={() => void submit()}>
          {pending && <LoaderCircle size={14} className="spin" />}{confirm}
        </button>
      </div>
    </DialogFrame>
  </div>, document.body);
}

export function CliCreditDetails({ account, mask, onClose }: {
  account: CodebuddyCliLogin; mask: CliMask; onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [rows, setRows] = useState<CliUsage[]>();
  const [error, setError] = useState('');
  const [attempt, setAttempt] = useState(0);
  const { credits } = account;
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const date = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' });
  const amount = new Intl.NumberFormat(locale, { maximumFractionDigits: 4 });
  useEffect(() => {
    let active = true;
    setError('');
    setRows(undefined);
    void listCliUsage(account.id).then(
      data => { if (active) setRows(data); },
      reason => { if (active) setError(String(reason)); },
    );
    return () => { active = false; };
  }, [account.id, attempt]);
  const message = error && cliCreditWarning({ ...credits, error }, t);
  const warning = cliCreditWarning(credits, t);
  return createPortal(<div className="modal-overlay">
    <DialogFrame className="modal cb-cli-usage" title={t('workbuddy.credits.details')} onClose={onClose}>
      <div className="modal-body">
        <CliIdentity account={account} mask={mask} />
        {credits.remaining != null && <>
          {warning && <p className="cb-cli-muted">{t('common.shared.quota.cachedData')} · {warning}</p>}
          <CodebuddyQuotaCreditsSummary expanded groups={cliCreditGroups(credits, t)} balance={credits.remaining} />
        </>}
        <h3>{t('workbuddy.credits.usage')}</h3>
        <ModalErrorMessage message={message} />
        {error ? <button type="button" className="btn btn-secondary btn-sm"
          onClick={() => setAttempt(n => n + 1)}><RotateCw size={13} />{t('common.retry')}</button>
          : !rows ? <span role="status" className="cb-cli-progress"><LoaderCircle className="spin" size={15} />{t('common.loading')}</span>
          : rows.length === 0 ? <p className="cb-cli-muted">{t('workbuddy.credits.empty')}</p>
          : <>
            <table className="cb-cli-costs">
              <thead><tr><th>{t('common.shared.columns.activityTime')}</th><th>{t('workbuddy.credits.model')}</th>
                <th>{t('workbuddy.credits.creditUsed')}</th></tr></thead>
              <tbody>{rows.map((row, i) => {
                const at = parseDateTimeToEpoch(row.requestTime);
                const time = at && at <= 8.64e15 ? date.format(at) : row.requestTime || '—';
                return <tr key={i}><td title={time}>{time}</td><td title={row.model || undefined}>{row.model || '—'}</td>
                  <td>{row.credit == null ? '—' : amount.format(row.credit)}</td></tr>;
              })}</tbody>
            </table>
            <p className="cb-cli-muted">{t('workbuddy.credits.recentUsage')}</p>
          </>}
      </div>
      <div className="modal-footer">
        <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.close')}</button>
      </div>
    </DialogFrame>
  </div>, document.body);
}
