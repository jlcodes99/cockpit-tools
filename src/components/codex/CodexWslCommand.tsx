import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, Copy } from 'lucide-react';
import { isWindowsRuntime } from '../../utils/windowsOperationError';
import { codexWslCommand } from '../../utils/codexWslCommand';

export function CodexWslCommand({ instanceId }: { instanceId: string }) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<'idle' | 'copied' | 'failed'>('idle');
  const command = codexWslCommand(instanceId);
  if (!isWindowsRuntime() || !command) return null;

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setStatus('copied');
    } catch {
      setStatus('failed');
    }
  }

  return (
    <div className="form-group">
      <label htmlFor="codex-wsl-command">{t('instances.form.wslCommand')}</label>
      <div className="instance-path-row">
        <input id="codex-wsl-command" className="form-input" readOnly value={command}
          title={command} onFocus={event => event.currentTarget.select()} />
        <button className="btn btn-secondary" type="button" onClick={() => void copy(command)}>
          {status === 'copied' ? <Check size={16} /> : <Copy size={16} />}
          {t(status === 'copied' ? 'common.copied' : 'common.copy')}
        </button>
      </div>
      {status === 'failed' && <p className="form-hint warning" role="alert">{t('common.shared.export.copyFailed')}</p>}
      <p className="form-hint">{t('instances.form.wslCommandHint')}</p>
    </div>
  );
}
