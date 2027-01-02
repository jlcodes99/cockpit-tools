import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { getPlatformPlanBadge } from '../../presentation/platformPlanBadge';
import type { CodebuddyCliLogin } from '../../stores/useCodebuddyCliLoginStore';
import type { CodebuddyCliInstance, CodebuddyCliSession } from '../../services/codebuddyCliService';
import { CodexPlatformLaunch } from '../codex/CodexPlatformLaunch';
import { CodebuddyLaunchDialog } from './CodebuddyLaunchDialog';

interface Props {
  account: CodebuddyCliLogin;
  mask: (value: string) => string;
  onOpenT3?: (id: string) => void;
  instance?: CodebuddyCliInstance;
  session?: CodebuddyCliSession;
  recovery?: boolean;
  onClose: (launched?: boolean) => void;
}

export function CodebuddyCliLauncher({ account, mask, instance, session, recovery, onOpenT3, onClose }: Props) {
  const { t } = useTranslation();
  const [codex, setCodex] = useState(false);
  const name = mask(account.name);
  const plan = getPlatformPlanBadge('codebuddy_cli', account, t);
  if (codex) {
    return <CodexPlatformLaunch platform="workbuddy" accountId={account.id}
      accountLabel={name} maskAccountText={mask} onClose={onClose} />;
  }
  return (
    <CodebuddyLaunchDialog account={{ cliLoginId: account.id }} accountLabel={name}
      plan={plan.label} planClass={plan.className} onClose={onClose}
      instance={instance} session={session} recovery={recovery}
      onOpenT3={onOpenT3 && !session ? () => { onClose(); onOpenT3(account.id); } : undefined}
      onOpenCodexLaunch={session ? undefined : () => setCodex(true)} />
  );
}
