import { useMemo, useRef, useState } from "react";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { ClipboardPaste, FileUp, Globe } from "lucide-react";
import { createPendingCodexOAuthAccount, listCodexAccounts } from "../services/codexService";
import { isCodexPendingOAuthAccount } from "../types/codex";
import { emitAccountsChanged } from "../utils/accountSyncEvents";
import { needsBrowserAuthorization, newPendingEmails, parsePendingList, savePendingEmails, type PendingList } from "../utils/codexPendingOAuthBatch";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

type Props = Pick<CodexAccountsViewProps,
  "accounts" | "assignCodexAccountsToTargetGroup" | "fetchAccounts" | "importing" |
  "maskAccountText" | "openCodexAddModal" | "setImporting" | "t"
>;

const MAX_LIST_SIZE = 1024 * 1024;

export function CodexPendingOAuthBatch({
  accounts, assignCodexAccountsToTargetGroup, fetchAccounts, importing,
  maskAccountText, openCodexAddModal, setImporting, t,
}: Props) {
  const input = useRef<HTMLInputElement>(null);
  const stop = useRef(false);
  const [list, setList] = useState<PendingList | null>(null);
  const [error, setError] = useState("");
  const [report, setReport] = useState("");
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const ready = useMemo(() => newPendingEmails(list?.entries ?? [], accounts), [list, accounts]);
  const queue = useMemo(() => accounts.filter(needsBrowserAuthorization), [accounts]);

  async function preview(file?: File) {
    if (importing) return;
    setImporting(true);
    setList(null);
    setReport("");
    setError("");
    try {
      const text = file ? (file.size <= MAX_LIST_SIZE ? await file.text() : null) : await readText();
      if (text === null || text.length > MAX_LIST_SIZE || (!file && new Blob([text]).size > MAX_LIST_SIZE)) {
        setError(t("codex.pendingBatch.tooLarge", "请将清单拆分为每份不超过 1 MB 的文本。"));
        return;
      }
      const parsed = parsePendingList(text);
      if (!parsed.entries.length && !parsed.invalid.length) {
        setError(t("codex.pendingBatch.empty", "清单为空，请选择文本文件或复制邮箱后再试。"));
        return;
      }
      setList(parsed);
    } catch {
      setError(t("codex.pendingBatch.readError", "无法读取清单，请检查文件或剪贴板。"));
    } finally {
      setImporting(false);
    }
  }

  async function save() {
    if (importing || !list || !ready.length) return;
    stop.current = false;
    setImporting(true);
    setReport("");
    setError("");
    try {
      // An account may have been added in another window since the preview.
      const batch = newPendingEmails(ready, await listCodexAccounts());
      setProgress({ done: 0, total: batch.length });
      const { saved, failed, unprocessed } = await savePendingEmails(
        batch, (email) => createPendingCodexOAuthAccount(email, {}),
        () => stop.current, (done) => setProgress({ done, total: batch.length }),
      );
      const remaining = [...failed, ...unprocessed];
      setList(remaining.length ? { entries: remaining, invalid: [], repeated: [], ignoredColumns: false } : null);
      setReport(t("codex.pendingBatch.report", {
        defaultValue: "已保存 {{saved}} 个，已存在 {{existing}} 个，失败 {{failed}} 个，未处理 {{remaining}} 个。",
        saved: saved.length, existing: list.entries.length - batch.length, failed: failed.length, remaining: unprocessed.length,
      }));
      if (saved.length) {
        try {
          await assignCodexAccountsToTargetGroup(saved);
        } catch {
          setError(t("codex.pendingBatch.groupError", "卡片已保存，但分组更新失败，请在账号列表中检查分组。"));
        }
        await emitAccountsChanged({ platformId: "codex", reason: "pending_oauth" });
      }
      await fetchAccounts({ throwOnError: true });
    } catch {
      setError(t("codex.pendingBatch.syncError", "无法更新账号列表。请刷新列表，核对已保存的卡片后重试。"));
    } finally {
      setProgress(null);
      setImporting(false);
    }
  }

  return (
    <section className="codex-pending-batch" aria-busy={importing}>
      <p className="section-desc">{t("codex.pendingBatch.hint", "每行一个邮箱。仅保留第一个 ---- 前的邮箱，其他列会被丢弃。保存后需逐个完成浏览器授权。")}</p>
      <div className="codex-pending-batch-actions">
        <input ref={input} hidden type="file" accept=".txt,text/plain" onChange={(event) => {
          const file = event.currentTarget.files?.[0];
          event.currentTarget.value = "";
          if (file) void preview(file);
        }} />
        <button type="button" className="btn btn-secondary" disabled={importing} onClick={() => input.current?.click()}>
          <FileUp size={16} />{t("codex.pendingBatch.file", "选择 TXT 文件")}
        </button>
        <button type="button" className="btn btn-secondary" disabled={importing} onClick={() => void preview()}>
          <ClipboardPaste size={16} />{t("codex.pendingBatch.paste", "粘贴邮箱清单")}
        </button>
      </div>
      {list && !progress && (
        <div className="codex-pending-batch-preview">
          <b>{t("codex.pendingBatch.preview", {
            defaultValue: "新增 {{ready}} 个，已存在 {{existing}} 个，重复 {{repeated}} 行，无效 {{invalid}} 行",
            ready: ready.length, existing: list.entries.length - ready.length,
            repeated: list.repeated.length, invalid: list.invalid.length,
          })}</b>
          {list.ignoredColumns && <span>{t("codex.pendingBatch.ignored", "已丢弃邮箱以外的列。")}</span>}
          {list.invalid.length > 0 && <span>{t("codex.pendingBatch.invalid", {
            defaultValue: "无效行号：{{lines}}", lines: list.invalid.join(", "),
          })}</span>}
          {list.repeated.length > 0 && <span>{t("codex.pendingBatch.repeated", {
            defaultValue: "重复行号：{{lines}}", lines: list.repeated.join(", "),
          })}</span>}
          {ready.length > 0 && (
            <ol className="codex-pending-batch-list">
              {ready.map(({ email, line }) => <li key={line}><span>{line}</span>{maskAccountText(email)}</li>)}
            </ol>
          )}
          <button type="button" className="btn btn-primary" disabled={importing || !ready.length} onClick={() => void save()}>
            {t("codex.pendingBatch.save", { defaultValue: "保存 {{count}} 张待授权卡片", count: ready.length })}
          </button>
        </div>
      )}
      {progress && <div className="codex-pending-batch-actions">
        <span role="status">{progress.done} / {progress.total}</span>
        <button className="btn btn-secondary" type="button" onClick={() => { stop.current = true; }}>
          {t("codex.pendingBatch.stop", "停止导入")}
        </button>
      </div>}
      {report && <p role="status">{report}</p>}
      {error && <p role="alert" className="codex-account-note-field-error">{error}</p>}
      {queue.length > 0 && (
        <>
          <b>{t("codex.pendingBatch.queue", { defaultValue: "待完成授权（{{count}}）", count: queue.length })}</b>
          <ul className="codex-pending-batch-list">
            {queue.map((account) => (
              <li key={account.id}>
                <span>{maskAccountText(account.email)}</span>
                <button type="button" className="btn btn-secondary btn-sm" disabled={importing}
                  onClick={() => openCodexAddModal("oauth", account)}>
                  <Globe size={14} />{isCodexPendingOAuthAccount(account)
                    ? t("codex.pendingBatch.authorize", "去授权")
                    : t("codex.pendingBatch.reauthorize", "重新授权")}
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
