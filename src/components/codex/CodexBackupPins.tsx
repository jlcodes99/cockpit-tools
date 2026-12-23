import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { Check } from 'lucide-react';

type Pin = { id: string; title: string; snapshot: string };

export function CodexBackupPins({instanceId, busy, setBusy, onError}: {
  instanceId: string;
  busy: boolean;
  setBusy: (value:boolean) => void;
  onError: (message:string | null) => void;
}) {
  const {t} = useTranslation();
  const [pins, setPins] = useState<Pin[]>();
  const [chosen, setChosen] = useState<string[]>([]);
  const [done, setDone] = useState(false);
  const label = t('codex.sessionManager.repairModal.restorePins');
  async function run(apply: boolean) {
    if (busy || (apply && !chosen.length)) return;
    setBusy(true);
    onError(null);
    setDone(false);
    try {
      const items = await invoke<Pin[]>('codex_restore_backup_pins', {
        instanceId, selected: apply ? [pins?.[0]?.snapshot, chosen] : null,
      });
      setPins(apply ? undefined : items);
      setChosen([]);
      setDone(apply);
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  }
  return <div className="codex-visibility-repair-field">
    <div className="codex-visibility-repair-scope__title">{label}</div>
    <div><button type="button" className="btn btn-secondary btn-sm" disabled={busy}
      onClick={() => void run(false)}>{t('common.preview')}</button></div>
    {done && <span role="status">{t('common.success')}</span>}
    {pins && (!pins.length ? <span>{t('common.noData')}</span> : <>
      <small>{t('codex.sessionManager.repairModal.stopInstanceHint')}</small>
      <div className="codex-backup-pins">
        {pins.map(({id,title}) => {
          const checked = chosen.includes(id);
          return <button type="button" key={id} disabled={busy} aria-pressed={checked}
            className={checked ? 'btn btn-primary btn-sm' : 'btn btn-secondary btn-sm'}
            title={title || id} onClick={() => setChosen(checked ? chosen.filter(i=>i!==id) : [...chosen,id])}>
            {checked && <Check size={14}/>}<span>{title || id}</span>
          </button>;
        })}
      </div>
      <div><button type="button" className="btn btn-primary btn-sm" disabled={busy || !chosen.length}
        onClick={() => void run(true)}>{label} ({chosen.length})</button></div>
    </>)}
  </div>;
}
