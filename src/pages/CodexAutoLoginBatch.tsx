import { useEffect, useMemo, useRef, useState } from "react";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { ClipboardPaste, FileUp, Loader2, Play, Square } from "lucide-react";
import {
  cancelCodexAutoLogin,
  listenCodexAutoLoginFinish,
  listenCodexAutoLoginProgress,
  previewCodexAutoLogin,
  startCodexAutoLogin,
  type AutoLoginPreview,
  type AutoLoginProgress,
  type AutoLoginItemResult,
} from "../services/codexAutoLoginService";
import { emitAccountsChanged } from "../utils/accountSyncEvents";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

type Props = Pick<CodexAccountsViewProps, "fetchAccounts" | "maskAccountText" | "t">;

const MAX_LIST_SIZE = 1024 * 1024;

export function CodexAutoLoginBatch({ fetchAccounts, maskAccountText, t }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [preview, setPreview] = useState<AutoLoginPreview | null>(null);
  const [progress, setProgress] = useState<AutoLoginProgress | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState("");
  const [report, setReport] = useState("");
  const rawText = useRef("");

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];
    void listenCodexAutoLoginProgress((payload) => {
      if (active) setProgress(payload);
    }).then((off) => { if (active) unlisteners.push(off); else off(); });
    void listenCodexAutoLoginFinish((payload) => {
      if (!active) return;
      setRunning(false);
      setProgress(null);
      const ok = payload.results.filter((item) => item.ok).length;
      const failed = payload.results.filter((item) => !item.ok).length;
      setReport(t("codex.autoLogin.report", {
        defaultValue: "完成 {{ok}} 个，失败 {{failed}} 个。",
        ok, failed,
      }));
      if (ok > 0) {
        void emitAccountsChanged({ platformId: "codex", reason: "auto_login" });
        void fetchAccounts({ throwOnError: true }).catch(() => undefined);
      }
    }).then((off) => { if (active) unlisteners.push(off); else off(); });
    return () => {
      active = false;
      unlisteners.forEach((off) => off());
    };
  }, [fetchAccounts, t]);

  async function load(file?: File) {
    setError("");
    setPreview(null);
    setReport("");
    try {
      const text = file
        ? (file.size <= MAX_LIST_SIZE ? await file.text() : null)
        : await readText();
      if (text === null || text.length > MAX_LIST_SIZE) {
        setError(t("codex.autoLogin.tooLarge", "请将清单拆分为每份不超过 1 MB 的文本。"));
        return;
      }
      rawText.current = text;
      const result = await previewCodexAutoLogin(text);
      if (!result.entries.length) {
        setError(t("codex.autoLogin.empty", "未找到有效的账号行（每行：邮箱----密码----2FA密钥）。"));
        return;
      }
      setPreview(result);
    } catch {
      setError(t("codex.autoLogin.readError", "无法读取清单或解析失败，请检查格式。"));
    }
  }

  async function run() {
    if (!preview || running) return;
    setRunning(true);
    setError("");
    setReport("");
    try {
      await startCodexAutoLogin(rawText.current);
    } catch {
      setRunning(false);
      setError(t("codex.autoLogin.startError", "无法启动批量登录，请确认当前没有其它授权流程。"));
    }
  }

  async function stop() {
    try {
      await cancelCodexAutoLogin();
    } catch {
      setError(t("codex.autoLogin.stopError", "取消失败，请稍后重试。"));
    }
  }

  const failedResults: AutoLoginItemResult[] = useMemo(
    () => progress?.results.filter((item) => !item.ok) ?? [],
    [progress],
  );

  return (
    <section className="codex-pending-batch" aria-busy={running}>
      <p className="section-desc">
        {t("codex.autoLogin.hint", "每行一个账号：邮箱----密码----2FA密钥，可选第 4 列邮件地址。自动打开无痕窗口登录并授权，完成后自动获取额度；遇到风控或验证码的账号会单独报失败。")}
      </p>
      <div className="codex-pending-batch-actions">
        <input
          ref={input}
          hidden
          type="file"
          accept=".txt,text/plain"
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = "";
            if (file) void load(file);
          }}
        />
        <button type="button" className="btn btn-secondary" disabled={running} onClick={() => input.current?.click()}>
          <FileUp size={16} />{t("codex.autoLogin.file", "选择 TXT 文件")}
        </button>
        <button type="button" className="btn btn-secondary" disabled={running} onClick={() => void load()}>
          <ClipboardPaste size={16} />{t("codex.autoLogin.paste", "粘贴账号清单")}
        </button>
      </div>

      {preview && !running && (
        <div className="codex-pending-batch-preview">
          <b>{t("codex.autoLogin.preview", {
            defaultValue: "可登录 {{ready}} 个，无效 {{invalid}} 行，重复 {{repeated}} 行",
            ready: preview.entries.length,
            invalid: preview.invalidLines.length,
            repeated: preview.repeatedLines.length,
          })}</b>
          {preview.invalidLines.length > 0 && (
            <span>{t("codex.autoLogin.invalid", "无效行号：{{lines}}", { lines: preview.invalidLines.join(", ") })}</span>
          )}
          {preview.repeatedLines.length > 0 && (
            <span>{t("codex.autoLogin.repeated", { defaultValue: "重复行号：{{lines}}", lines: preview.repeatedLines.join(", ") })}</span>
          )}
          <ol className="codex-pending-batch-list">
            {preview.entries.map((entry) => (
              <li key={entry.line}>
                <span>{entry.line}</span>{maskAccountText(entry.email)}
              </li>
            ))}
          </ol>
          <button type="button" className="btn btn-primary" disabled={running || !preview.entries.length} onClick={() => void run()}>
            <Play size={15} />{t("codex.autoLogin.start", { defaultValue: "开始批量登录（{{count}} 个）", count: preview.entries.length })}
          </button>
        </div>
      )}

      {running && progress && (
        <div className="codex-pending-batch-actions">
          <span role="status">
            <Loader2 size={14} className="codex-auto-login-spin" />
            {t("codex.autoLogin.progress", {
              defaultValue: "正在登录 {{email}}（{{done}} / {{total}}）",
              email: maskAccountText(progress.currentEmail),
              done: progress.done,
              total: progress.total,
            })}
          </span>
          <button type="button" className="btn btn-secondary" onClick={() => void stop()}>
            <Square size={14} />{t("codex.autoLogin.stop", "停止")}
          </button>
        </div>
      )}

      {failedResults.length > 0 && (
        <div className="codex-pending-batch-preview">
          <b>{t("codex.autoLogin.failedQueue", "需人工处理")}</b>
          <ul className="codex-pending-batch-list">
            {failedResults.map((item) => (
              <li key={item.line}>
                <span>{item.error ?? "LOGIN_FAILED"}</span>{maskAccountText(item.email)}
              </li>
            ))}
          </ul>
        </div>
      )}
      {report && <p role="status">{report}</p>}
      {error && <p role="alert" className="codex-account-note-field-error">{error}</p>}
    </section>
  );
}
