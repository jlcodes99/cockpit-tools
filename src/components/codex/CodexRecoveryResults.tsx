import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";

export interface DesktopResumeResult {
  threadId: string;
  name: string | null;
  status: string;
  actionId: string | null;
}

export function CodexRecoveryResults({ rows, completed, retrying, onRetry }: {
  rows: DesktopResumeResult[];
  completed: boolean;
  retrying: string | null;
  onRetry: (id: string) => void;
}) {
  const { t } = useTranslation();
  const [cancelled, setCancelled] = useState<string[]>([]);
  const [error, setError] = useState<string>();
  const cancel = async (actionId: string) => {
    setError(undefined);
    try {
      if (await invoke<boolean>("codex_cancel_pending_resume", { actionId })) {
        setCancelled(ids => [...ids, actionId]);
      }
    } catch {
      setError(actionId);
    }
  };

  return rows.map(({ threadId, name, actionId, status }) => {
    const label = name?.trim() || threadId;
    const waiting = status === "waiting" || (actionId && actionId === retrying);
    const shown = waiting ? (actionId && cancelled.includes(actionId) ? "cancelled" : "waiting") : status;
    const action = t(waiting ? "codex.desktopResume.cancel" : "codex.desktopResume.retry");
    return (
      <div className="codex-recovery-row" key={threadId}>
        <div>
          <strong title={threadId}>{label}</strong>
          <span role="status">
            {["uncertain", "submitted", "turnNotReady", "notReady", "clientNotReady", "unavailable"].includes(shown)
              && `${t("codex.activeSwitch.pending")} · `}
            {["native", "started", "skipped"].includes(shown)
              ? t(`codex.activeSwitch.${shown}`)
              : t(`codex.desktopResume.${shown}`)}
          </span>
          {actionId && actionId === error && <span role="alert">{t("codex.desktopResume.unavailable")}</span>}
        </div>
        {actionId && shown !== "cancelled" && (
          <button type="button" className="btn btn-secondary btn-sm" aria-label={`${action} · ${label}`}
            disabled={!waiting && (!completed || !!retrying)}
            onClick={() => waiting ? void cancel(actionId) : onRetry(actionId)}>
            {action}
          </button>
        )}
      </div>
    );
  });
}
