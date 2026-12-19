import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, Eye, EyeOff, Folder, Plus, RefreshCw } from "lucide-react";
import { useMfaSecond } from "../hooks/useMfaCountdown";
import { codexOtpPreview } from "../utils/codexLoginOtp";
import type { MfaRecord } from "../utils/mfaVault";
import {
  assignAccountsToCodexGroup, createCodexGroup, removeAccountsFromCodexGroup,
  type CodexAccountGroup,
} from "../services/codexAccountGroupService";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

type Translated = Pick<CodexAccountsViewProps, "t">;

// Mount only while revealed, so the first frame after opening uses the current
// clock, including when the page was suspended while the code was hidden.
function CurrentCode({ secret, t }: Translated & { secret: string }) {
  const second = useMfaSecond(true);
  const preview = codexOtpPreview(secret, second);
  if (!preview) {
    return <span role="alert">{t("codex.accountNote.twoFactorSecretInvalid")}</span>;
  }
  const { remaining, code } = preview;
  return (
    <span className="codex-login-code" role="timer">
      <strong dir="ltr" aria-hidden={!code}>{code || "••••••"}</strong>
      <small title={code ? t("twoFactorAuth.refreshInSeconds", { time: remaining }) :
        t("codex.accountNote.otpRemaining", { seconds: remaining })}>
        {!code && <RefreshCw size={12} aria-hidden="true" />}
        {code ? t("codex.accountNote.otpRemaining", { seconds: remaining }) :
          t("twoFactorAuth.refreshInSeconds", { time: remaining })}
      </small>
    </span>
  );
}

export function CodexLoginOtp({ secret, t }: Translated & { secret: string }) {
  // A new key on the same account must be hidden on its very first render.
  // Keep only an opaque identity in reveal state, never the key itself.
  const identity = useMemo(() => ({}), [secret]);
  const [reveal, setReveal] = useState<{ identity: object; opened: number } | null>(null);
  const visible = reveal?.identity === identity;
  useLayoutEffect(() => {
    if (!visible || !reveal) return;
    const hide = () => setReveal(current => current === reveal ? null : current);
    const checkExpiry = () => {
      const elapsed = Date.now() - reveal.opened;
      if (elapsed < 0 || elapsed >= 60000) hide();
    };
    const timeout = window.setTimeout(hide, Math.max(0, 60000 - (Date.now() - reveal.opened)));
    window.addEventListener("blur", hide);
    window.addEventListener("pagehide", hide);
    window.addEventListener("focus", checkExpiry);
    window.addEventListener("pageshow", checkExpiry);
    document.addEventListener("visibilitychange", hide);
    return () => {
      window.clearTimeout(timeout);
      window.removeEventListener("blur", hide);
      window.removeEventListener("pagehide", hide);
      window.removeEventListener("focus", checkExpiry);
      window.removeEventListener("pageshow", checkExpiry);
      document.removeEventListener("visibilitychange", hide);
    };
  }, [visible, reveal]);
  return (
    <div className="codex-login-otp">
      <button type="button" className="btn btn-secondary btn-sm"
        aria-pressed={visible} onClick={() => {
          const opened = Date.now();
          setReveal(current => current?.identity === identity ? null : { identity, opened });
        }}>
        {visible ? <EyeOff size={14} /> : <Eye size={14} />}
        {t("codex.accountNote.currentOtp")}
      </button>
      {visible && <CurrentCode secret={secret} t={t} />}
    </div>
  );
}

// Keep the clock local to the visible controls, including when the editor
// has no key yet and only the list of saved authenticators is open.
export function CodexNoteOtp({ secret, t, saving, copied, onCopy }: Translated & {
  secret: string; saving: boolean; copied: boolean; onCopy: (code: string) => void;
}) {
  const preview = codexOtpPreview(secret, useMfaSecond(true));
  if (!preview) {
    return <span className="codex-account-note-field-error">{t("codex.accountNote.twoFactorSecretInvalid")}</span>;
  }
  const { code, remaining } = preview;
  return (
    <div className="codex-account-note-otp-preview">
      <span>{t("codex.accountNote.currentOtp")}</span>
      <strong dir="ltr" aria-hidden={!code}>{code || "••••••"}</strong>
      <button type="button" className="codex-account-note-icon-btn"
        onClick={() => {
          // A delayed click may arrive after the last render or a clock jump.
          const current = codexOtpPreview(secret, Math.floor(Date.now() / 1000));
          if (!saving && code && current?.code) onCopy(current.code);
        }}
        disabled={saving || !code} aria-label={t("common.copy")} title={t("common.copy")}>
        {copied && code ? <Check size={14} /> : <Copy size={14} />}
      </button>
      <em role="timer">{code ? t("codex.accountNote.otpRemaining", { seconds: remaining }) :
        t("twoFactorAuth.refreshInSeconds", { time: remaining })}</em>
    </div>
  );
}

export function CodexNoteKeyPicker({ t, records, selected, onSelect }: Translated & {
  records: MfaRecord[]; selected: string; onSelect: (secret: string) => void;
}) {
  const second = useMfaSecond(true);
  return (
    <div className="codex-account-note-mfa-picker" role="listbox" aria-label={t("mfaQuick.selectLabel")}>
      {records.map((record, index) => {
        const title = record.accountName.trim() || [t("mfaQuick.unnamedSecret"), index + 1].join(" ");
        const remark = record.remark?.trim();
        const isSelected = record.secret.trim() === selected.trim();
        const preview = codexOtpPreview(record.secret, second);
        return (
          <button key={record.id} type="button" role="option" aria-selected={isSelected}
            disabled={!preview} title={preview ? undefined : t("codex.accountNote.twoFactorSecretInvalid")}
            className={isSelected ? "codex-account-note-mfa-option is-selected" : "codex-account-note-mfa-option"}
            onClick={() => onSelect(record.secret)}>
            <span className="codex-account-note-mfa-option__main">
              <strong title={title}>{title}</strong>
              {remark && <em title={remark}>{remark}</em>}
            </span>
            <span className="codex-account-note-mfa-option__side">
              {isSelected && <Check size={14} />}
              {preview ? preview.code || t("codex.accountNote.otpRemaining", { seconds: preview.remaining }) : "—"}
            </span>
          </button>
        );
      })}
    </div>
  );
}

type GroupProps = Pick<CodexAccountsViewProps, "t" | "codexGroups" | "reloadCodexGroups"> & {
  disabled: boolean;
  onBusyChange?: (busy: boolean) => void;
} & (
  { accountId: string; target?: never; onTarget?: never } |
  { accountId?: never; target: CodexAccountGroup | null; onTarget: (id: string | null) => void }
);

export function CodexLoginGroups({
  accountId, target, onTarget, t, codexGroups, reloadCodexGroups, disabled, onBusyChange,
}: GroupProps) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const saving = useRef<{ onBusyChange?: (busy: boolean) => void } | null>(null);
  useLayoutEffect(() => {
    setName("");
    setBusy(false);
    setError("");
    return () => {
      const pending = saving.current;
      saving.current = null;
      pending?.onBusyChange?.(false);
    };
  }, [accountId]);
  const selectedNames = accountId
    ? codexGroups.filter(group => group.accountIds.includes(accountId)).map(group => group.name)
    : target ? [target.name] : [];
  const save = async (group?: CodexAccountGroup) => {
    if (disabled || saving.current || (!group && !name.trim())) return;
    if (!group && codexGroups.some(item => item.name.trim().toLowerCase() === name.trim().toLowerCase())) {
      setError(t("accounts.groups.error.duplicate"));
      return;
    }
    const pending = { onBusyChange };
    saving.current = pending;
    onBusyChange?.(true);
    setBusy(true);
    setError("");
    try {
      let changed: CodexAccountGroup | null = null;
      if (!group) {
        changed = await createCodexGroup(name.trim(), undefined, accountId ? [accountId] : []);
      } else if (accountId) {
        const write = group.accountIds.includes(accountId)
          ? removeAccountsFromCodexGroup : assignAccountsToCodexGroup;
        changed = await write(group.id, [accountId]);
      }
      await reloadCodexGroups();
      if (saving.current !== pending) return;
      if (!changed) {
        setError(t("accounts.groups.error.notFound"));
        return;
      }
      if (!group) {
        setName("");
        onTarget?.(changed.id);
      }
    } catch {
      if (saving.current === pending) setError(t("codex.token.groupFailed"));
    } finally {
      if (saving.current === pending) {
        saving.current = null;
        setBusy(false);
        pending.onBusyChange?.(false);
      }
    }
  };

  return (
    <details className="codex-login-groups">
      <summary>
        <Folder size={14} />
        {t("accounts.groups.title")}
        <span>{selectedNames.join(" · ") || t("accounts.groups.ungrouped")}</span>
      </summary>
      <div className="codex-login-group-list">
        {onTarget && (
          <button type="button" aria-pressed={!target} disabled={busy || disabled}
            onClick={() => {
              if (disabled || saving.current) return;
              setError("");
              onTarget(null);
            }}>{t("accounts.groups.ungrouped")}</button>
        )}
        {codexGroups.map(group => (
          <button type="button" key={group.id} disabled={busy || disabled}
            aria-pressed={accountId ? group.accountIds.includes(accountId) : target?.id === group.id}
            onClick={() => {
              if (disabled || saving.current) return;
              setError("");
              if (onTarget) onTarget(group.id);
              else void save(group);
            }}>
            {group.name}
          </button>
        ))}
      </div>
      <div className="codex-login-create-group">
        <input type="text" autoComplete="off" value={name} disabled={busy || disabled}
          placeholder={t("accounts.groups.newPlaceholder")} aria-label={t("accounts.groups.newPlaceholder")}
          onChange={event => { setName(event.target.value); setError(""); }}
          onKeyDown={event => {
            if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
            event.preventDefault();
            void save();
          }} />
        <button type="button" className="btn btn-sm btn-secondary"
          disabled={disabled || busy || !name.trim()} onClick={() => void save()}>
          <Plus size={14} />{t("accounts.groups.create")}
        </button>
      </div>
      {error && <span className="codex-account-note-field-error" role="alert">{error}</span>}
    </details>
  );
}
