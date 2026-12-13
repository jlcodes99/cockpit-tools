import { useCallback, useState } from "react";
import { type CodexAccount, isStandardCodexOAuthAccount } from "../../types/codex";
import { isCodexAccountReauthRequired, isCodexRefreshTokenReauthReason } from "../../utils/codexSwitchAuthFailure";
import { useCodexAccountStore } from "../../stores/useCodexAccountStore";
import { forceRefreshCodexTokens } from "../../services/codexService";
import { backUpRefreshedCodexAccount } from "../../services/scheduledBackupService";

export function useCodexManualRefresh(
  account: CodexAccount | null | undefined,
  setNotice: (value: null) => void,
  setError: (value: null) => void,
) {
  const [forceRefreshing, setForceRefreshing] = useState(false);
  const [manualRefreshResult, setManualRefreshResult] = useState<{
    status: "running" | "backing-up" | "success" | "error";
    error?: string;
    requiresReauth?: boolean;
    backupPath?: string;
    cleanupError?: string;
    backupError?: string;
  } | null>(null);
  const [manualRefreshedAccount, setManualRefreshedAccount] =
    useState<CodexAccount | null>(null);

  const handleForceRefresh = useCallback(async () => {
    if (!account || !isStandardCodexOAuthAccount(account) || forceRefreshing) {
      return;
    }
    setForceRefreshing(true);
    setManualRefreshResult({ status: "running" });
    setNotice(null);
    setError(null);
    try {
      const refreshed = await forceRefreshCodexTokens(account.id);
      useCodexAccountStore.getState().applyAccountSnapshot(refreshed);
      setManualRefreshedAccount(refreshed);
      // A backup may read every platform. It can update only this open result,
      // and cannot keep the refreshed account or the launch controls busy.
      const pending = { status: "backing-up" } as const;
      setManualRefreshResult(pending);
      void backUpRefreshedCodexAccount(refreshed).then(
        (backup) => {
          setManualRefreshResult((current) => current === pending
            ? { status: "success", backupPath: backup?.path, cleanupError: backup?.cleanup_error }
            : current);
        },
        (error) => {
          const backupError = String(error).replace(/^Error:\s*/, "");
          console.warn("[Codex] Token backup failed", backupError);
          setManualRefreshResult((current) => current === pending
            ? { status: "success", backupError }
            : current);
        },
      );
    } catch (refreshError) {
      const errorMessage = String(refreshError).replace(/^Error:\s*/, "");
      const latestAccount = useCodexAccountStore.getState().accounts.find((item) => item.id === account.id) ?? account;
      setManualRefreshResult({
        status: "error",
        error: errorMessage,
        requiresReauth: isCodexRefreshTokenReauthReason(errorMessage) || isCodexAccountReauthRequired(latestAccount),
      });
    } finally {
      setForceRefreshing(false);
    }
  }, [account, forceRefreshing, setError, setNotice]);

  const closeManualRefreshResult = useCallback(() => {
    if (forceRefreshing) return;
    setManualRefreshResult(null);
  }, [forceRefreshing]);

  const resetManualRefresh = useCallback(() => {
    setManualRefreshResult(null);
    setManualRefreshedAccount(null);
  }, []);

  return {
    manualRefreshResult, forceRefreshing, manualRefreshedAccount,
    handleForceRefresh, closeManualRefreshResult, resetManualRefresh,
  };
}
