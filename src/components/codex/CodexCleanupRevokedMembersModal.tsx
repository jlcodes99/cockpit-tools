import { Trash2, CircleAlert, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { DialogSurface } from "../DialogFrame";
import { buildCodexAccountPresentation } from "../../presentation/platformAccountPresentation";
import type { CodexPoolRevokedMember } from "../../utils/codexPoolRevokedStatus";
import "./CodexCleanupRevokedMembersModal.css";

interface CodexCleanupRevokedMembersModalProps {
  isOpen: boolean;
  members: CodexPoolRevokedMember[];
  busy: boolean;
  maskAccountText?: (value: string) => string;
  onClose: () => void;
  onConfirm: () => Promise<void>;
}

export function CodexCleanupRevokedMembersModal({
  isOpen,
  members,
  busy,
  maskAccountText,
  onClose,
  onConfirm,
}: CodexCleanupRevokedMembersModalProps) {
  const { t } = useTranslation();
  if (!isOpen) return null;

  const mask = maskAccountText ?? ((value: string) => value);

  return (
    <div className="modal-overlay codex-cleanup-revoked-overlay">
      <DialogSurface
        onDismiss={busy ? undefined : onClose}
        className="modal codex-cleanup-revoked-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="codex-cleanup-revoked-title"
      >
        <div className="modal-header codex-cleanup-revoked-header">
          <div className="codex-cleanup-revoked-title-row">
            <CircleAlert size={18} />
            <h3 id="codex-cleanup-revoked-title">
              {t("codex.apiService.revokedCleanup.modalTitle", "清理失效成员")}
            </h3>
          </div>
          <button
            type="button"
            className="modal-close"
            onClick={onClose}
            disabled={busy}
            aria-label={t("common.close", "关闭")}
          >
            <X size={18} />
          </button>
        </div>

        <div className="modal-body codex-cleanup-revoked-body">
          <p className="codex-cleanup-revoked-summary">
            {t("codex.apiService.revokedCleanup.modalSummary", {
              count: members.length,
              defaultValue:
                "即将移出 {{count}} 个已掉登/封禁的成员。仅移出 API 服务池与关联命名池，不删除账号库记录。",
            })}
          </p>
          <p className="codex-cleanup-revoked-safety">
            {t(
              "codex.apiService.revokedCleanup.modalSafetyNote",
              "重新授权后可随时再次加入服务池，原有的单号限额软刹车设置也会保留。",
            )}
          </p>

          <ul className="codex-cleanup-revoked-list">
            {members.map(({ account, kind }) => {
              const presentation = buildCodexAccountPresentation(account, t);
              const displayName = mask(presentation.displayName);
              const email =
                account.email && account.email !== presentation.displayName
                  ? mask(account.email)
                  : null;
              const statusLabel =
                kind === "deactivated"
                  ? t(
                      "codex.apiService.accountHealth.deactivatedSkipped",
                      "已封禁（已跳过路由）",
                    )
                  : t(
                      "codex.apiService.accountHealth.reauthSkipped",
                      "已掉登（已跳过路由）",
                    );
              return (
                <li key={account.id} className="codex-cleanup-revoked-item">
                  <div className="codex-cleanup-revoked-item-info">
                    <strong title={displayName}>{displayName}</strong>
                    {email && <span title={email}>{email}</span>}
                  </div>
                  <span className="codex-cleanup-revoked-badge">{statusLabel}</span>
                </li>
              );
            })}
          </ul>
        </div>

        <div className="modal-footer codex-cleanup-revoked-footer">
          <button
            type="button"
            className="btn btn-secondary"
            onClick={onClose}
            disabled={busy}
          >
            {t("common.cancel", "取消")}
          </button>
          <button
            type="button"
            className="btn btn-danger"
            onClick={() => void onConfirm()}
            disabled={busy || members.length === 0}
          >
            <Trash2 size={15} />
            {busy
              ? t("codex.apiService.revokedCleanup.removing", "正在移出…")
              : t("codex.apiService.revokedCleanup.confirm", {
                  count: members.length,
                  defaultValue: "确认移出 ({{count}})",
                })}
          </button>
        </div>
      </DialogSurface>
    </div>
  );
}
