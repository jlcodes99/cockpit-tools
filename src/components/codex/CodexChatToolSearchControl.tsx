import { useTranslation } from "react-i18next";

// This option belongs to the API service's native Chat adapter. Both service
// routing and the member dialog edit the same collection, not a desktop profile.
export function CodexChatToolSearchControl({ checked, disabled, onChange, compact = false }: {
  checked: boolean;
  disabled: boolean;
  onChange: (enabled: boolean) => void;
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const label = t("codex.apiService.routing.chatToolSearch");
  const hint = t("codex.apiService.routing.chatToolSearchHint");
  const toggle = (
    <label className={compact ? "codex-local-access-member-toggle" : undefined} title={hint}>
      <span>{label}</span>
      <input type="checkbox" checked={checked} disabled={disabled} aria-description={hint}
        onChange={event => onChange(event.target.checked)} />
    </label>
  );
  return compact ? <div className="codex-local-access-member-setting">{toggle}</div> : toggle;
}
