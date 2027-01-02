import { useTranslation } from "react-i18next";

// This option belongs to the API service's native Chat adapter. Both service
// routing and the member dialog edit the same collection, not a desktop profile.
type ChatOption = {
  checked: boolean;
  disabled: boolean;
  onChange: (enabled: boolean) => void;
  compact?: boolean;
};

export function CodexChatToolSearchControl(props: ChatOption) {
  const { t } = useTranslation();
  return <ChatOptionToggle {...props} label={t("codex.apiService.routing.chatToolSearch")}
    hint={t("codex.apiService.routing.chatToolSearchHint")} />;
}

export function CodexChatHistoryControl(props: ChatOption) {
  const { t } = useTranslation();
  return <ChatOptionToggle {...props} label={t("codex.apiService.routing.chatHistory")}
    hint={t("codex.apiService.routing.chatHistoryHint")} />;
}

function ChatOptionToggle({ checked, disabled, onChange, compact, label, hint }: ChatOption & {
  label: string; hint: string;
}) {
  const toggle = (
    <label className={compact ? "codex-local-access-member-toggle" : undefined} title={hint}>
      <span>{label}</span>
      <input type="checkbox" checked={checked} disabled={disabled} aria-description={hint}
        onChange={event => onChange(event.target.checked)} />
    </label>
  );
  return compact ? <div className="codex-local-access-member-setting">{toggle}</div> : toggle;
}
