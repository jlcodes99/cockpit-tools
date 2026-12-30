import type { TFunction } from 'i18next';
import { CircleAlert, Terminal } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useWorkbuddyAccountStore } from '../../stores/useWorkbuddyAccountStore';
import type { CodexLocalAccessState } from '../../types/codexLocalAccess';

type Source = NonNullable<CodexLocalAccessState['workbuddyCli']>;

function warning(source: Source, paused: readonly string[], t: TFunction) {
  switch (source.setupError) {
    case 'cli_unavailable': return t('codex.apiService.workbuddyCli.cliUnavailable');
    case 'profile_unavailable': return t('codex.apiService.workbuddyCli.profileUnavailable');
    case 'account_unavailable': return t('codex.apiService.workbuddyCli.accountUnavailable');
    case null: break;
    default: return t('codex.apiService.workbuddyCli.invalidConfig');
  }
  if (!source.memberId) return t('codex.apiService.workbuddyCli.invalidConfig');
  if (paused.includes(source.memberId)) return t('codex.localAccess.accountPoolHealth.paused');
  if (!source.inPool) return t('codex.apiService.workbuddyCli.notInPool');
  return null;
}

export function WorkbuddyCliBadge({ source, paused = [], mask }: {
  source: Source;
  paused?: readonly string[];
  mask: (name: string) => string;
}) {
  const { t } = useTranslation();
  // The generic account label falls back to the raw ID when no nickname is set.
  const nickname = useWorkbuddyAccountStore(store => store.accounts.find(
    account => 'workbuddy-oauth:' + account.id === source.memberId,
  )?.nickname?.trim());
  const reason = warning(source, paused, t);
  const detail = reason || (nickname && !nickname.startsWith('workbuddy-oauth:') ? mask(nickname) : null);
  const Icon = reason ? CircleAlert : Terminal;
  return (
    <span className={`codex-api-service-status codex-workbuddy-cli ${reason ? 'stopped' : 'codex-api-service-current-tag'}`}
      role="status" title={[`CodeBuddy Code ${source.version ?? ''}`.trim(), t('codex.apiService.workbuddyCli.hint')].join(' · ')}>
      <Icon size={14} aria-hidden="true" />
      <span>{t('codex.apiService.workbuddyCli.preview')}{detail && <> · <bdi>{detail}</bdi></>}</span>
    </span>
  );
}
