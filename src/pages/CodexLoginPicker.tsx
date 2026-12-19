import { useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ChevronDown } from "lucide-react";
import { useEscCloseTopmost } from "../hooks/useEscClose";
import { codexLoginEmailKey, filterSavedCodexLogins, isCodexLoginEmail, savedCodexLoginChoices } from "../utils/codexSavedLogin";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

type Props = Pick<CodexAccountsViewProps,
  "accounts" | "codexGroups" | "pendingOAuthEmailInput" | "handlePendingOAuthEmailInputChange" |
  "maskAccountText" | "t"
> & {
  disabled: boolean;
  allowSelection: boolean;
  onSelect: (choice: { id: string; email: string }) => void;
  onPasteRows: (text: string) => void;
};

// Inspect the original transfer before a single-line input strips line breaks.
// An incomplete row may already contain a password or an authenticator URI.
function isImportText(text: string) {
  return /----|[\t\0]|otpauth(?:-migration)?:\/\//i.test(text) ||
    (/[\r\n\u2028\u2029]/.test(text) && !isCodexLoginEmail(text.trim()));
}

/** Search saved emails in the existing draft field. Typing never binds an account. */
export function CodexLoginPicker({
  accounts, codexGroups, pendingOAuthEmailInput, handlePendingOAuthEmailInputChange,
  maskAccountText, t, disabled, allowSelection, onSelect, onPasteRows,
}: Props) {
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  const dropdown = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [highlight, setHighlight] = useState<{ id: string; emailKey: string } | null>(null);
  const choices = useMemo(() => allowSelection ? savedCodexLoginChoices(accounts, codexGroups) : [], [allowSelection, accounts, codexGroups]);
  const matches = useMemo(() => filterSavedCodexLogins(choices, pendingOAuthEmailInput),
    [choices, pendingOAuthEmailInput]);
  const visible = open && !disabled && choices.length > 0;
  const active = visible && highlight ? matches.findIndex(row =>
    row.id === highlight.id && codexLoginEmailKey(row.email) === highlight.emailKey) : -1;
  // Reordering is safe. A missing or changed identity must be picked again,
  // even if a later refresh brings back the previous row.
  useLayoutEffect(() => {
    if (highlight && active < 0) setHighlight(null);
  }, [highlight, active]);
  const close = () => { setOpen(false); setHighlight(null); };
  useEscCloseTopmost(visible, close, dropdown);
  const handleTransfer = (event: { preventDefault(): void }, data: DataTransfer) => {
    const text = data.getData("text/plain");
    if (!disabled && text && !isImportText(text)) return;
    event.preventDefault();
    if (disabled || !text) return;
    close();
    onPasteRows(text);
  };
  const choose = (index: number) => {
    const row = matches[index];
    if (!visible || !row) return;
    close();
    onSelect({ id: row.id, email: row.email });
  };
  const navigate = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing || disabled || !choices.length) return;
    if (event.key === "Escape" && visible) {
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (event.key === "Enter" && visible && active >= 0) {
      event.preventDefault();
      choose(active);
    } else if ((event.key === "ArrowDown" || event.key === "ArrowUp") && matches.length) {
      event.preventDefault();
      const next = event.key === "ArrowDown"
        ? (active + 1) % matches.length
        : active <= 0 ? matches.length - 1 : active - 1;
      const row = matches[next];
      setHighlight({ id: row.id, emailKey: codexLoginEmailKey(row.email) });
      setOpen(true);
      window.requestAnimationFrame(() => {
        document.getElementById(id + "-" + next)?.scrollIntoView({ block: "nearest" });
      });
    }
  };
  return (
    <div className="codex-login-picker" onBlur={event => {
      if (!event.currentTarget.contains(event.relatedTarget)) close();
    }}>
      <div className="oauth-url-box oauth-manual-input">
        <input ref={field} type="text" inputMode="email" autoComplete="off"
          autoCapitalize="off" spellCheck={false} disabled={disabled}
          role="combobox" aria-autocomplete="list" aria-expanded={visible}
          aria-controls={visible ? id : undefined}
          aria-activedescendant={visible && active >= 0 ? id + "-" + active : undefined}
          aria-label={t("codex.pendingAuth.emailLabel")}
          placeholder={t(choices.length ? "codex.token.pickSaved" : "codex.pendingAuth.emailPlaceholder")}
          value={pendingOAuthEmailInput}
          onFocus={() => setOpen(true)} onClick={() => setOpen(true)}
          onKeyDown={navigate}
          onPaste={event => handleTransfer(event, event.clipboardData)}
          onDrop={event => handleTransfer(event, event.dataTransfer)}
          onChange={event => {
            if (disabled) return;
            const text = event.target.value;
            if (isImportText(text)) {
              close();
              onPasteRows(text);
              return;
            }
            setHighlight(null);
            setOpen(true);
            handlePendingOAuthEmailInputChange(text);
          }} />
        {choices.length > 0 && (
          <button type="button" disabled={disabled} aria-expanded={visible}
            aria-label={t("codex.token.chooseSaved")}
            onMouseDown={event => event.preventDefault()}
            onClick={() => {
              if (visible) close();
              else { field.current?.focus(); setOpen(true); }
            }}>
            <ChevronDown size={16} />
          </button>
        )}
      </div>
      {visible && (
        <div id={id} ref={dropdown} role="listbox" aria-label={t("codex.token.chooseSaved")}
          className="codex-login-options">
          {!matches.length && <div role="status">{t("accounts.groups.accountPickerEmpty")}</div>}
          {matches.map(({ id: accountId, email, groups, ordinal }, index) => (
            <button type="button" role="option" tabIndex={-1} key={accountId}
              id={id + "-" + index} aria-selected={index === active}
              onMouseDown={event => event.preventDefault()} onClick={() => choose(index)}>
              <span dir="ltr">{maskAccountText(email)}{ordinal && ` · #${ordinal}`}</span>
              {groups.length > 0 && <small>{groups.join(" · ")}</small>}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
