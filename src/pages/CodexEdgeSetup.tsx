import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { resolveResource } from "@tauri-apps/api/path";
import { openPath } from "@tauri-apps/plugin-opener";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

type Props = Pick<CodexAccountsViewProps, "t"> & { disabled: boolean; missed?: boolean };
type SetupState = "idle" | "busy" | "opened" | "manual" | "failed" | "registration" | "unsupported";

// This optional connection check is independent of account selection and import.
export function CodexEdgeSetup({ t, disabled, missed }: Props) {
  const [setup, setSetup] = useState<SetupState>("idle");
  const opening = useRef(false);
  const openSetup = async () => {
    if (opening.current || disabled) return;
    opening.current = true;
    setSetup("busy");
    try {
      const launched = await invoke<boolean>("configure_edge_host");
      try {
        const folder = await resolveResource("resources/cockpit-edge");
        await openPath(folder);
        setSetup(launched ? "opened" : "manual");
      } catch {
        setSetup("failed");
      }
    } catch (error) {
      setSetup(error === "unsupported" ? "unsupported" : "registration");
    } finally {
      opening.current = false;
    }
  };

  return (
    <details className="codex-edge-setup" open={missed || undefined}>
      <summary>{t("codex.token.edgeSetup")}</summary>
      {missed && <p role="alert">{t("codex.token.edgeNotConnected")}</p>}
      <p>{t("codex.token.edgeScope")}</p>
      <button type="button" className="btn btn-secondary btn-sm"
        disabled={disabled || setup === "busy"} onClick={openSetup}>
        {t(setup === "busy" ? "common.loading" : "codex.token.edgeFolder")}
      </button>
      {setup === "manual" && <p role="alert">{t("codex.token.edgeManual")}</p>}
      {(setup === "opened" || setup === "manual") && <p role="status">{t("codex.token.edgeSteps")}</p>}
      {setup === "registration" && <p role="alert">{t("codex.token.edgeRegistration")}</p>}
      {setup === "unsupported" && <p role="alert">{t("codex.token.edgeUnsupported")}</p>}
      {setup === "failed" && <p role="alert">{t("codex.token.edgeMissing")}</p>}
    </details>
  );
}
