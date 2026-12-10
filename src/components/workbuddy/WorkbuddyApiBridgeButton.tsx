import { useEffect, useRef, useState } from 'react';
import { Loader2, Terminal } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { listWorkbuddyAccounts } from '../../services/workbuddyService';
import type { WorkbuddyAccount } from '../../types/workbuddy';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { WorkbuddyCodexNativeModal } from './WorkbuddyCodexNativeModal';

/** Open the same fixed-source ACP setup from the API service's key page. */
export function WorkbuddyApiBridgeButton({ disabled = false }: { disabled?: boolean }) {
  const { t } = useTranslation();
  const [accounts, setAccounts] = useState<WorkbuddyAccount[]>([]);
  const active = useRef(true);
  const pending = useRef(false);
  useEffect(() => {
    active.current = true;
    return () => { active.current = false; };
  }, []);
  const [open, setOpen] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const show = async () => {
    if (disabled || pending.current) return;
    pending.current = true;
    setLoading(true);
    setError(null);
    try {
      const result = await listWorkbuddyAccounts();
      if (!active.current) return;
      setAccounts(result);
      setOpen(true);
    } catch (cause) {
      if (active.current) setError(String(cause));
    } finally {
      pending.current = false;
      if (active.current) setLoading(false);
    }
  };

  return <>
    <button type="button" className="btn btn-secondary" title={t('workbuddy.nativeCodex.title', 'WorkBuddy → Codex 原生工具桥')} disabled={disabled || loading} onClick={() => { void show(); }}>
      {loading ? <Loader2 size={14} className="spin" /> : <Terminal size={14} />}
      {t('workbuddy.nativeCodex.open', 'Codex 工具桥')}
    </button>
    <ModalErrorMessage message={error} />
    {open && <WorkbuddyCodexNativeModal accounts={accounts} onClose={() => setOpen(false)} />}
  </>;
}
