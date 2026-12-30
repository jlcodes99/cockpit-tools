import type { TFunction } from 'i18next';
import { ChevronDown, CircleAlert, Terminal } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useWorkbuddyAccountStore } from '../../stores/useWorkbuddyAccountStore';
import type { CodexLocalAccessState } from '../../types/codexLocalAccess';
import { useWorkbuddyCliCredits } from '../../hooks/useWorkbuddyCliCredits';
import { WorkbuddyCliCreditSummary } from '../workbuddy/WorkbuddyCliCreditSummary';

type Source = NonNullable<CodexLocalAccessState['workbuddyCli']>;

function setupWarning(code: string | null, t: TFunction) {
  switch (code) {
    case 'cli_unavailable': return t('codex.apiService.workbuddyCli.cliUnavailable');
    case 'profile_unavailable': return t('codex.apiService.workbuddyCli.profileUnavailable');
    case 'account_unavailable': return t('codex.apiService.workbuddyCli.accountUnavailable');
    case 'identity_mismatch': return t('codex.apiService.workbuddyCli.identityMismatch');
    case 'auth_required': return t('codex.apiService.workbuddyCli.authRequired');
    case 'identity_unverified': return t('codex.apiService.workbuddyCli.identityUnverified');
    case 'cooldown': return t('codex.apiService.workbuddyCli.cooldown');
    case null: return null;
    default: return t('codex.apiService.workbuddyCli.invalidConfig');
  }
}

export function WorkbuddyCliBadge({ source, paused = [], mask }: {
  source: Source;
  paused?: readonly string[];
  mask: (name: string) => string;
}) {
  const { t } = useTranslation();
  const accounts = useWorkbuddyAccountStore(store => store.accounts);
  const { lookup, refresh } = useWorkbuddyCliCredits(source.members);
  const hint = [`CodeBuddy Code ${source.version ?? ''}`.trim(), t('codex.apiService.workbuddyCli.hint')].join(' · ');
  const rows = (source.members?.length ? source.members : [source]).map(member => {
    const { memberId, inPool } = member;
    const account = accounts.find(item => 'workbuddy-oauth:' + item.id === memberId);
    // Never fall back to a provider ID or email when there is no display name.
    const nickname = account?.nickname?.trim();
    const name = nickname && nickname !== account?.id && !/workbuddy-oauth:|[@/\\]/i.test(nickname)
      ? mask(nickname) : null;
    const warning = setupWarning(source.setupError ?? member.setupError, t)
      ?? (!memberId ? t('codex.apiService.workbuddyCli.invalidConfig') : null);
    const inactive = memberId && paused.includes(memberId)
      ? t('codex.localAccess.accountPoolHealth.paused')
      : !inPool ? t('codex.apiService.workbuddyCli.notInPool') : null;
    const credits = memberId ? lookup(memberId, 'credits' in member ? member.credits : null) : undefined;
    return { name, warning, inactive, memberId, credits };
  });
  if (rows.length > 1 || rows[0].credits) {
    const ready = rows.filter(row => !row.warning && !row.inactive).length;
    return (
      <details className="codex-workbuddy-members">
        <summary title={hint}>
          <Terminal size={15} aria-hidden="true" />
          <span>{t('codex.apiService.workbuddyCli.preview')}</span>
          <span role="status" className={ready === rows.length ? 'is-ready' : 'needs-attention'}>
            {t('codex.apiService.workbuddyCli.ready', { ready, total: rows.length })}
          </span>
          <ChevronDown size={15} aria-hidden="true" />
        </summary>
        <ul>
          {rows.map(({ name, inactive, warning, memberId, credits }, index) => (
            <li key={memberId ?? index}>
              <span className="codex-workbuddy-member-number" dir="ltr">#{index + 1}</span>
              {name && <bdi>{name}</bdi>}
              <span className={warning || inactive ? 'needs-attention' : 'is-ready'}>
                {inactive ?? t('codex.apiService.workbuddyCli.inPool')}
                {warning && <> · {warning}</>}
              </span>
              {memberId && credits && (
                <WorkbuddyCliCreditSummary credits={credits} compact onRefresh={() => void refresh(memberId, credits)} />
              )}
            </li>
          ))}
        </ul>
        {ready < rows.length && <p>{t('codex.apiService.workbuddyCli.loginHint')}</p>}
      </details>
    );
  }
  const reason = rows[0].warning ?? rows[0].inactive;
  const detail = reason ?? rows[0].name;
  const Icon = reason ? CircleAlert : Terminal;
  return (
    <span className={`codex-api-service-status codex-workbuddy-cli ${reason ? 'stopped' : 'codex-api-service-current-tag'}`}
      role="status" title={source.members?.length ? `${hint}\n${t('codex.apiService.workbuddyCli.loginHint')}` : hint}>
      <Icon size={14} aria-hidden="true" />
      <span>{t('codex.apiService.workbuddyCli.preview')}{detail && <> · <bdi>{detail}</bdi></>}</span>
    </span>
  );
}
