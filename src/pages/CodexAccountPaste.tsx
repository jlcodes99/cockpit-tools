import { useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { CodexEdgeSetup } from "./CodexEdgeSetup";
import { Download, Eye, EyeOff, Globe } from "lucide-react";
import { inspectCodexAccountPaste } from "../utils/codexAccountPaste";
import { resolveSavedCodexLogins, type CodexLoginWindow } from "../utils/codexSavedLogin";
import { isCodexPendingOAuthAccount } from "../types/codex";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

type Props = Pick<CodexAccountsViewProps,
  "tokenInput" | "setTokenInput" | "importing" | "tokenImportProgress" | "savePastedAccounts" | "t"
  | "accounts" | "openPendingAccountLogin" | "maskAccountText"
> & {
  groupControl?: ReactNode;
  retryGroup?: CodexAccountsViewProps["retryPastedAccountGroup"];
  canRetryGroup?: boolean;
  showEdgeSetup?: boolean;
};

export function CodexAccountPaste({
  tokenInput, setTokenInput, importing, tokenImportProgress, savePastedAccounts, t,
  accounts, openPendingAccountLogin, maskAccountText, groupControl, retryGroup, canRetryGroup, showEdgeSetup,
}: Props) {
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const [recent, setRecent] = useState<{ id: string; email: string; line: number }[]>([]);
  const [recentId, setRecentId] = useState("");
  const available = useMemo(() => {
    if (!recent.length || tokenInput) return [];
    return resolveSavedCodexLogins(accounts, recent).flatMap((account, index) =>
      account && isCodexPendingOAuthAccount(account) ? [{ line: recent[index].line, account }] : []);
  }, [accounts, recent, tokenInput]);
  const chosen = available.find(({ account }) => account.id === recentId);
  useLayoutEffect(() => {
    if (recentId && !chosen) setRecentId("");
  }, [recentId, chosen]);
  const [mode, setMode] = useState<CodexLoginWindow>("cockpit");
  const [selected, setSelected] = useState(-1);
  const [revealed, setRevealed] = useState(false);
  const visible = revealed && !importing && Boolean(tokenInput);
  useLayoutEffect(() => {
    if (!revealed || typeof window === "undefined") return;
    const hide = () => setRevealed(false);
    if (!visible) { hide(); return; }
    const timeout = window.setTimeout(hide, 30000);
    window.addEventListener("blur", hide);
    window.addEventListener("pagehide", hide);
    document.addEventListener("visibilitychange", hide);
    return () => {
      window.clearTimeout(timeout);
      window.removeEventListener("blur", hide);
      window.removeEventListener("pagehide", hide);
      document.removeEventListener("visibilitychange", hide);
    };
  }, [revealed, visible]);
  const paste = useMemo(() => inspectCodexAccountPaste(tokenInput), [tokenInput]);
  const choices = useMemo(() => {
    if (!paste.ready) return [];
    const rows = tokenInput.split(/\r?\n/);
    return paste.lines.map(line => {
      const row = rows[line - 1];
      // Only validated rows have a label. Never send the password or key to
      // the shared display formatter, even when privacy mode is disabled.
      return { line, address: maskAccountText(row.slice(0, row.indexOf("----")).trim()) };
    });
  }, [paste, tokenInput, maskAccountText]);
  const singleRow = paste.count === 1 && !paste.skipped.length;
  const index = singleRow ? 0 : selected;
  const authorize = paste.ready && index >= 0 && index < choices.length;
  const submitDisabled = importing || !paste.ready || Boolean(retryGroup);
  const showRecent = !retryGroup && available.length > 0;
  const windowPicker = (
    <label>
      {t("codex.token.authorizeIn")}
      <select value={mode} disabled={importing}
        onChange={event => setMode(event.target.value as CodexLoginWindow)}>
        <option value="cockpit">{t("codex.token.inCockpit")}</option>
        {showEdgeSetup && <option value="edge">Microsoft Edge</option>}
        {showEdgeSetup && <option value="edge-private">Microsoft Edge InPrivate</option>}
        <option value="browser">{t("codex.token.external")}</option>
        <option value="private">{t("codex.token.externalPrivate")}</option>
      </select>
    </label>
  );
  const issue = Math.min(paste.invalid[0] ?? Infinity, paste.duplicates[0] ?? Infinity);
  const selectIssue = () => {
    const field = inputRef.current;
    if (!field || !Number.isFinite(issue)) return;
    // DOM textarea values use LF even when the original clipboard used CRLF.
    const rows = field.value.split("\n");
    const start = rows.slice(0, issue - 1).reduce((offset, row) => offset + row.length + 1, 0);
    field.focus();
    field.setSelectionRange(start, start + rows[issue - 1].length);
  };
  const save = async (open: boolean) => {
    if (submitDisabled) return;
    setRevealed(false);
    setSelected(-1);
    setRecent([]);
    setRecentId("");
    const saved = await savePastedAccounts(tokenInput, open ? { index, mode } : undefined);
    if (saved?.length) {
      setRecent(saved);
      setRecentId(saved.length === 1 ? saved[0].id : "");
    }
  };
  return (
    <div className="codex-account-paste">
      <label htmlFor="codex-paste-accounts" className="section-desc">
        {t("codex.token.pasteHint")}
      </label>
      <textarea
        ref={inputRef}
        id="codex-paste-accounts"
        className={visible ? "token-input" : "token-input codex-paste-masked"}
        rows={4}
        autoFocus
        wrap="off"
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        value={tokenInput}
        disabled={importing}
        placeholder={t("codex.token.pasteFormat")}
        onChange={(event) => {
          setRevealed(false);
          setSelected(-1);
          setRecent([]);
          setRecentId("");
          setTokenInput(event.target.value);
        }}
        aria-invalid={paste.count > 0 && !paste.ready}
        aria-describedby="codex-paste-status"
      />
      <div className="codex-paste-actions">
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          aria-controls="codex-paste-accounts"
          aria-pressed={visible}
          disabled={importing || !tokenInput}
          onClick={() => setRevealed(!visible)}
          onBlur={() => setRevealed(false)}
        >
          {visible ? <EyeOff size={14} /> : <Eye size={14} />}
          {t(visible ? "common.hide" : "common.show")}
        </button>
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          disabled={importing || !tokenInput}
          onClick={() => {
            setRevealed(false);
            setSelected(-1);
            setTokenInput("");
          }}
        >
          {t("common.clear")}
        </button>
      </div>
      <div id="codex-paste-status" role="status" className="section-desc codex-paste-status">
        {paste.invalid.length > 0 && (
          <div>{t("codex.token.invalidRows", { rows: paste.invalid.join(", ") })}</div>
        )}
        {paste.duplicates.length > 0 && (
          <div>{t("codex.token.duplicateRows", { rows: paste.duplicates.join(", ") })}</div>
        )}
        {paste.skipped.length > 0 && (
          <div>{t("codex.token.skippedRows", { rows: paste.skipped.join(", ") })}</div>
        )}
      </div>
      {Number.isFinite(issue) && (
        <button type="button" className="btn btn-secondary btn-sm codex-paste-locate"
          disabled={importing} onClick={selectIssue}>
          {t("codex.token.locateRow", { row: issue })}
        </button>
      )}
      {(paste.ready || retryGroup) && groupControl}
      {retryGroup && (
        <div className="codex-paste-routing" role="group" aria-label={t("codex.token.pasteGroupFailed")}>
          <button type="button" className="btn btn-primary"
            disabled={importing || !canRetryGroup} onClick={() => void retryGroup()}>
            {t("codex.token.retryGroup")}
          </button>
          <button type="button" className="btn btn-secondary"
            disabled={importing} onClick={() => void retryGroup("skip")}>
            {t("codex.token.skipGroup")}
          </button>
        </div>
      )}
      {paste.ready && !retryGroup && (
        <div className="codex-paste-routing">
          {singleRow ? (
            <div className="codex-login-selection">
              <div>
                <span>{t("codex.token.selectedLogin")}</span>
                <strong dir="ltr">{choices[0].address}</strong>
              </div>
            </div>
          ) : (
            <label>
              {t("codex.token.afterSave")}
              <select value={selected} disabled={importing}
                onChange={event => setSelected(Number(event.target.value))}>
                <option value={-1}>{t("codex.token.saveOnly")}</option>
                {choices.map(({ line, address }, index) => (
                  <option key={line} value={index}>{line} · {address}</option>
                ))}
              </select>
            </label>
          )}
          {authorize && windowPicker}
        </div>
      )}
      {!showRecent && <button
        type="button"
        className="btn btn-primary btn-full"
        disabled={submitDisabled}
        onClick={() => void save(authorize)}
      >
        {tokenImportProgress ? (
          <>{tokenImportProgress.current}/{tokenImportProgress.total}</>
        ) : authorize ? (
          <><Globe size={16} />{t(singleRow ? "codex.token.pasteAuthorize" : "codex.token.saveAndAuthorize", { total: paste.count, row: choices[index].line })}</>
        ) : (
          <><Download size={16} />{paste.count
            ? t("codex.token.pasteBatch", { total: paste.count })
            : t("common.shared.token.import", "Import")}</>
        )}
      </button>}
      {singleRow && (
        <button type="button" className="btn btn-secondary btn-full"
          disabled={submitDisabled}
          onClick={() => void save(false)}>
          {t("codex.token.saveOnly")}
        </button>
      )}
      {showRecent && (
        <div className="codex-paste-routing codex-paste-recent">
          <label>
            {t("codex.token.justSaved")}
            <select value={chosen ? recentId : ""} disabled={importing}
              onChange={event => setRecentId(event.target.value)}>
              <option value="" disabled>{t("codex.token.chooseSaved")}</option>
              {available.map(({ line, account }) => (
                <option key={account.id} value={account.id}>
                  {line} · {maskAccountText(account.email)}
                </option>
              ))}
            </select>
          </label>
          {windowPicker}
          <button type="button" className="btn btn-primary btn-full"
            disabled={importing || !chosen}
            onClick={() => { if (chosen && !importing) openPendingAccountLogin(chosen.account, mode); }}>
            <Globe size={16} />{t(mode === "cockpit" ? "codex.token.openInCockpit" : "common.shared.oauth.openBrowser")}
          </button>
        </div>
      )}
      {showEdgeSetup && !retryGroup && (!tokenInput.trim() || (mode !== "cockpit" && authorize)) && (
        <CodexEdgeSetup t={t} disabled={importing} />
      )}
    </div>
  );
}
