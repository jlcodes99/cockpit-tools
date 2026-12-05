import { useEffect, useState, type ComponentProps } from 'react';
import { useTranslation } from 'react-i18next';
import { AntigravityLaunchDialog } from './AntigravityLaunchDialog';
import * as desktopInstances from '../services/antigravityLegacyInstanceService';
import { isWindowsRuntime } from '../utils/windowsOperationError';
import type { InstanceProfile } from '../types/instance';
import type { AntigravityLaunchClient } from '../utils/antigravityRuntimeTarget';
import type { AntigravityCliLaunchOptions } from '../services/accountService';

type Props = Omit<ComponentProps<typeof AntigravityLaunchDialog>, 'onLaunch' | 'onSwitchOnly'> & {
  onLaunch: (client: AntigravityLaunchClient, options: AntigravityCliLaunchOptions, instanceId?: string) => Promise<void>;
  onSwitchOnly?: (client: AntigravityLaunchClient, instanceId?: string) => Promise<void>;
};

/** Account launches target the selected Desktop profile; main and CLI retain their own switch flows. */
export function AntigravityAccountLaunchDialog({ onLaunch, onSwitchOnly, ...props }: Props) {
  const { t } = useTranslation();
  const enabled = isWindowsRuntime();
  const [instances, setInstances] = useState<InstanceProfile[]>([]);
  const [selectedId, setSelectedId] = useState('__default__');
  const [loading, setLoading] = useState(enabled);
  const [failure, setFailure] = useState('');
  const [retry, setRetry] = useState(0);
  useEffect(() => {
    if (!enabled) return;
    let active = true;
    setLoading(true);
    setFailure('');
    void desktopInstances.listInstances().then((items) => {
      if (active) setInstances([...items].sort((a, b) => Number(!!b.isDefault) - Number(!!a.isDefault)));
    }).catch((cause) => {
      if (active) setFailure(String(cause));
    }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [enabled, retry]);
  const targetId = (client: AntigravityLaunchClient) => enabled && client === 'antigravity' ? selectedId : undefined;
  return <AntigravityLaunchDialog key={selectedId} {...props}
    canSubmit={(client) => props.canSubmit?.(client) !== false && (!enabled || client !== 'antigravity' || selectedId === '__default__'
      || (!loading && !failure && instances.some((item) => item.id === selectedId)))}
    renderClientDetails={(client, disabled) => <>
      {props.renderClientDetails?.(client, disabled)}
      {enabled && client === 'antigravity' && <fieldset className="antigravity-account-instances" disabled={disabled || loading}>
        <legend>{t('antigravityLaunch.selectInstance', '选择实例')}</legend>
        {loading && <p className="client-launch-hint">{t('common.loading')}</p>}
        {instances.map((instance) => <label key={instance.id} className="antigravity-account-instance">
          <input type="radio" name="antigravity-account-instance" value={instance.id}
            checked={selectedId === instance.id} onChange={() => setSelectedId(instance.id)} />
          <span className="antigravity-account-instance-name" title={instance.isDefault ? t('instances.defaultName') : instance.name}>
            {instance.isDefault ? t('instances.defaultName') : instance.name}
          </span>
          <span className={instance.running ? 'instance-status running' : 'instance-status stopped'}>
            {t(instance.running ? 'instances.status.running' : 'instances.status.stopped')}
          </span>
        </label>)}
        {selectedId !== '__default__' && onSwitchOnly && <p className="client-launch-hint">
          {t('antigravityLaunch.namedSwitchOnlyHint')}
        </p>}
        {failure && <div role="alert"><p className="client-launch-hint">{failure}</p>
          <button type="button" className="btn btn-secondary" onClick={() => setRetry((value) => value + 1)}>{t('common.retry')}</button>
        </div>}
      </fieldset>}
    </>}
    onLaunch={(client, options) => onLaunch(client, options, targetId(client))}
    onSwitchOnly={onSwitchOnly ? (client) => onSwitchOnly(client, targetId(client)) : undefined}
  />;
}
