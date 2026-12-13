import { useTranslation } from "react-i18next";
import type { SwitchNoticeMode } from "../../types/codexLocalAccess";
import { SingleSelectDropdown } from "../SingleSelectDropdown";
import "./SwitchNoticeSelect.css";

type Props = { disabled: boolean } & (
  | { defaultMode?: undefined; value: SwitchNoticeMode; onChange: (mode: SwitchNoticeMode) => void }
  | { defaultMode: SwitchNoticeMode; value: SwitchNoticeMode | "inherit"; onChange: (mode: SwitchNoticeMode | "inherit") => void }
);

export function SwitchNoticeSelect(props: Props) {
  const { t } = useTranslation();
  const labels = {
    off: t("switchNotice.off"),
    simple: t("switchNotice.simple"),
    detailed: t("switchNotice.detailed"),
    full: t("switchNotice.full"),
  };
  const options = Object.entries(labels).map(([value, label]) => ({ value, label }));
  if (props.defaultMode) {
    options.unshift({ value: "inherit", label: t("switchNotice.inherit", { mode: labels[props.defaultMode] }) });
  }
  const label = t("switchNotice.label");
  const full = (props.value === "inherit" ? props.defaultMode : props.value) === "full";
  return (
    <label className="codex-switch-notice" title={t("switchNotice.hint")}>
      <span>{label}</span>
      <div className="codex-switch-notice-field">
        <SingleSelectDropdown
          value={props.value}
          options={options}
          disabled={props.disabled}
          ariaLabel={label}
          onChange={value => {
            if (value === "inherit" && props.defaultMode) props.onChange("inherit");
            else if (value in labels) props.onChange(value as SwitchNoticeMode);
          }}
        />
        {full && <small>{t("switchNotice.privacy")}</small>}
      </div>
    </label>
  );
}
