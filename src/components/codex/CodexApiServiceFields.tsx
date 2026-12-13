import { useCallback, useLayoutEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Eye, EyeOff } from "lucide-react";
import { useDurableUiSetting } from "../../hooks/useDurableUiSetting";
import type { UnifiedAccountPresentation } from "../../presentation/platformAccountPresentation";
import { maskSensitiveValue } from "../../utils/privacy";

export function useApiServiceAccountMask() {
  const privacy = useDurableUiSetting("agtools.privacy_mode_enabled") === "1";
  return useCallback((value?: string | null) => {
    const text = value?.trim() || "-";
    return text === "-" || text === "—" ? text : maskSensitiveValue(text, privacy);
  }, [privacy]);
}

export function CodexApiServiceAccountLabel({ presentation, mask }: {
  presentation: UnifiedAccountPresentation;
  mask: (value: string) => string;
}) {
  const name = mask(presentation.displayName);
  return <span className="codex-api-service-identity">
    <strong title={name}>{name}</strong>
    <span className={`tier-badge codex-account-plan-badge ${presentation.planClass}`}
      title={presentation.planTitle || presentation.planLabel}>{presentation.planLabel}</span>
  </span>;
}

export function useApiServiceKeyVisibility(value: string | undefined, active: boolean) {
  const [revealed, setRevealed] = useState(false);
  // The host can keep this page mounted while another Codex page is visible.
  useLayoutEffect(() => setRevealed(false), [active, value]);
  const visible = active && revealed;
  return {
    visible,
    toggle: () => setRevealed(!visible),
    title: visible ? value : undefined,
    display: !value ? "-" : visible ? value : `${value.length > 10 ? value.slice(0, 10) : ""}••••••••••••`,
  };
}

export function CodexApiServiceKey({ value, active }: { value?: string; active: boolean }) {
  const { t } = useTranslation();
  const { visible, toggle, title, display } = useApiServiceKeyVisibility(value, active);
  const action = t(visible ? "codex.localAccess.hideKey" : "codex.localAccess.showKey");
  return <>
    <code title={title}>{display}</code>
    <button type="button" className="folder-icon-btn" disabled={!value}
      title={action} aria-label={action} onClick={toggle}>
      {visible ? <EyeOff size={14} /> : <Eye size={14} />}
    </button>
  </>;
}
