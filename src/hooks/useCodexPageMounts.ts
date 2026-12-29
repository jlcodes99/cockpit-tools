import { useEffect, useState } from 'react';
import { CODEX_SUITE_ENSURE_MOUNTED_EVENT } from '../utils/codexAddAccountRequest';

// Independent lazy pages. Cross-page add and reauthorization requests only
// require the account dialog host, never API statistics or request logs.
export function useCodexPageMounts(page: string) {
  const [accounts, setAccounts] = useState(page === 'codex');
  const [service, setService] = useState(page === 'codex-api-service');
  useEffect(() => {
    if (page === 'codex') setAccounts(true);
    if (page === 'codex-api-service') setService(true);
  }, [page]);
  useEffect(() => {
    const ensureAccounts = () => setAccounts(true);
    window.addEventListener(CODEX_SUITE_ENSURE_MOUNTED_EVENT, ensureAccounts);
    return () => window.removeEventListener(CODEX_SUITE_ENSURE_MOUNTED_EVENT, ensureAccounts);
  }, []);
  return {
    accounts: accounts || page === 'codex',
    service: service || page === 'codex-api-service',
  };
}
