import { useCallback, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { importClaudeFromJsonWithResults } from '../services/claudeService';

export function useClaudeJsonImport(
  reload: () => Promise<void>,
  setError: (error: string | null) => void,
  setMessage: (message: { text: string; tone?: 'error' } | null) => void,
  onImported?: (accounts: { id: string }[]) => void,
) {
  const { t } = useTranslation();
  const [importing, setImporting] = useState(false);
  const active = useRef<{ inModal: boolean } | null>(null);

  // Closing the dialog or changing tabs should never let an older result close a new form.
  const detachImport = useCallback(() => {
    if (active.current) active.current.inModal = false;
  }, []);

  const importJsonContent = async (input: string | Pick<File, 'text'>, close: () => void) => {
    if (active.current) return;
    const request = { inModal: true };
    active.current = request;
    setImporting(true);
    setError(null);
    setMessage(null);
    const reportError = (text: string) => {
      if (request.inModal) setError(text);
      else setMessage({ text, tone: 'error' });
    };
    try {
      const content = (typeof input === 'string' ? input : await input.text()).trim();
      if (!content) return reportError(t('common.shared.token.empty'));
      const { imported, failed } = await importClaudeFromJsonWithResults(content);
      if (imported.length) void reload();
      const success = imported.length ? t('common.shared.token.importSuccessMsg', { count: imported.length }) : '';
      if (failed.length) {
        const failList = failed.slice(0, 3).map(({ index, error }) =>
          t('common.shared.import.itemFailed', { index: index + 1, error }),
        ).join('\n');
        const errors = t('messages.importPartialFailed', { failCount: failed.length, failList });
        return reportError([success, errors].filter(Boolean).join('\n'));
      }
      if (!imported.length) return reportError(t('modals.import.noAccountsFound'));
      setMessage({ text: success });
      if (request.inModal) {
        onImported?.(imported);
        close();
      }
    } catch (error) {
      reportError(String(error).replace(/^Error:\s*/, ''));
    } finally {
      active.current = null;
      setImporting(false);
    }
  };

  return { importing, importJsonContent, detachImport };
}
