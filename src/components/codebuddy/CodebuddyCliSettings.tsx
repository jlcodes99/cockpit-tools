import { useCallback, useEffect, useRef, useState } from 'react';
import { RefreshCw } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { cliRead } from '../../services/codebuddyCliService';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { ModalErrorMessage } from '../ModalErrorMessage';

const field = 'codebuddy_cli_auto_refresh_minutes';
const presets = [5, 10, 15, 30, 60];

export function CodebuddyCliSettings({ quick = false }: { quick?: boolean }) {
  const { t } = useTranslation();
  const [minutes, setMinutes] = useState<number>();
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const revision = useRef(0);
  const load = useCallback(async () => {
    const ticket = ++revision.current;
    setError('');
    try {
      const cfg = await cliRead(invoke<Record<typeof field, number>>('get_general_config'));
      if (revision.current === ticket) setMinutes(cfg[field] > 0 ? Math.max(5, cfg[field]) : -1);
    } catch (cause) {
      if (revision.current === ticket) setError(cause === 'CODEBUDDY_CLI_TIMEOUT' ? t('common.configSaveTimeout') : t('quickSettings.error.loadFailed', { error: String(cause) }));
    }
  }, [t]);

  useEffect(() => {
    void load();
    const receive = () => { void load(); };
    window.addEventListener('config-updated', receive);
    return () => {
      revision.current++;
      window.removeEventListener('config-updated', receive);
    };
  }, [load]);

  async function save(value: string) {
    const next = Number(value);
    if (saving || next === minutes) return;
    setError('');
    setSaving(true);
    revision.current++;
    try {
      await cliRead(invoke('patch_general_config', { updates: { [field]: next } }));
      setMinutes(next);
      window.dispatchEvent(new Event('config-updated'));
    } catch (cause) {
      setError(cause === 'CODEBUDDY_CLI_TIMEOUT' ? t('common.configSaveTimeout') : t('quickSettings.error.saveFailed', { error: String(cause) }));
    } finally {
      setSaving(false);
    }
  }

  const label = t('quickSettings.refreshInterval');
  const choices = minutes && minutes > 0 && !presets.includes(minutes) ? [...presets, minutes] : presets;
  const fieldControl = (
    <SingleSelectDropdown ariaLabel={label} value={String(minutes ?? '')} placeholder={t('common.loading')}
      disabled={saving || minutes === undefined} onChange={value => void save(value)}
      options={[{ value: '-1', label: t('common.disabled') }, ...choices.map(n => ({
        value: String(n), label: n + ' ' + t('settings.general.minutes'),
      }))]} />
  );
  return (
    <div className={quick ? 'qs-section cb-cli-settings' : 'cb-cli-settings'}>
      <div className={quick ? 'qs-row' : 'settings-row'}>
        <div className={quick ? 'qs-row-label' : 'row-label'}>
          {quick ? <><RefreshCw size={15} aria-hidden="true" /><span>{label}</span></>
            : <><div className="row-title">{label}</div><div className="row-desc">{t('codebuddyCliLogin.refreshHelp')}</div></>}
        </div>
        <div className={quick ? 'qs-row-control' : 'row-control'}>{fieldControl}</div>
      </div>
      {quick && <p className="qs-hint qs-hint--compact">{t('codebuddyCliLogin.refreshHelp')}</p>}
      {error && <>
        <ModalErrorMessage message={error} />
        <button type="button" className="btn btn-secondary btn-sm" onClick={() => void load()}>{t('common.retry')}</button>
      </>}
    </div>
  );
}
