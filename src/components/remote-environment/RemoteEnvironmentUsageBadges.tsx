import { Laptop, Pin, Server } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { EnvironmentUsageBadge } from '../../hooks/useRemotePlatformContext';

interface RemoteEnvironmentUsageBadgesProps {
  badges: EnvironmentUsageBadge[];
  isRemoteMode: boolean;
  isBound: boolean;
  onToggleBind?: () => void;
}

export function RemoteEnvironmentUsageBadges({
  badges,
  isRemoteMode,
  isBound,
  onToggleBind,
}: RemoteEnvironmentUsageBadgesProps) {
  const { t } = useTranslation();

  // In local mode, only show usage badges when at least one remote SSH host is using this account
  // (avoids cluttering local-only users who don't use SSH environments).
  const visibleBadges = isRemoteMode
    ? badges
    : badges.filter((badge) => !badge.isLocal);

  if (visibleBadges.length === 0 && !isRemoteMode) {
    return null;
  }

  return (
    <div
      className="remote-env-usage-row"
      onClick={(event) => event.stopPropagation()}
    >
      {visibleBadges.map((badge) => (
        <span
          key={badge.envId}
          className={`remote-env-usage-badge${badge.isLocal ? '' : ' is-remote'}${badge.isCurrentEnv ? ' is-current' : ''}`}
          title={
            badge.isLocal
              ? t('remoteEnv.usedByLocal', '当前正被本机使用')
              : t('remoteEnv.usedByRemote', '当前正被远端 SSH 主机 {{name}} 使用', {
                  name: badge.label,
                })
          }
        >
          {badge.isLocal ? <Laptop size={10} /> : <Server size={10} />}
          <span>{badge.isLocal ? t('remoteEnv.localShort', '本机') : badge.label}</span>
        </span>
      ))}

      {isRemoteMode && onToggleBind && (
        <button
          type="button"
          className={`remote-env-bind-btn${isBound ? ' is-bound' : ''}`}
          onClick={(event) => {
            event.stopPropagation();
            onToggleBind();
          }}
          title={
            isBound
              ? t('remoteEnv.unbindHostTooltip', '取消绑定到此 SSH 主机')
              : t('remoteEnv.bindHostTooltip', '绑定到此 SSH 主机（便于按主机筛选）')
          }
        >
          <Pin size={10} />
          <span>
            {isBound
              ? t('remoteEnv.boundBadge', '已绑此主机')
              : t('remoteEnv.bindAction', '绑定主机')}
          </span>
        </button>
      )}
    </div>
  );
}
