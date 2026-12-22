import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";

export interface DesktopResumeResult {
  threadId: string;
  parentThreadId?: string | null;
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

  const titles = new Map(rows.map(row => [row.threadId, row.name?.trim()]));
  return rows.map(({ threadId, parentThreadId, name, actionId, status }) => {
    const label = parentThreadId ? t("codex.activeSwitch.subagentOf", {
      agent: name?.trim() || threadId.slice(-8),
      parent: titles.get(parentThreadId) || parentThreadId,
    }) : name?.trim() || threadId;
    const waiting = status === "waiting" || (actionId && actionId === retrying);
    const shown = waiting ? (actionId && cancelled.includes(actionId) ? "cancelled" : "waiting") : status;
    const action = t(waiting ? "codex.desktopResume.cancel" : "codex.desktopResume.retry");
    return (
      <div className="codex-recovery-row" key={threadId}>
        <div>
          <strong title={parentThreadId ? [label, threadId, parentThreadId].join("\n") : threadId}>{label}</strong>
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
