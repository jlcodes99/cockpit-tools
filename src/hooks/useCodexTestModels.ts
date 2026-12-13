import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { listCodexLocalAccessTestModels } from "../services/codexLocalAccessService";
import type { CodexLocalAccessCollection } from "../types/codexLocalAccess";

/** The pool overview is not the catalog exposed to the active client key. */
export function useCodexTestModels(
  open: boolean,
  collection: CodexLocalAccessCollection | null | undefined,
  preferred: string,
) {
  const { t } = useTranslation();
  const primary = collection?.apiKeys.find(key => key.key === collection.apiKey);
  const [retry, setRetry] = useState(0);
  const [selected, select] = useState("");
  const [result, setResult] = useState<{ ids: string[]; error: string }>();
  useEffect(() => {
    setResult(undefined);
    if (!open) {
      select("");
      return;
    }
    let active = true;
    void listCodexLocalAccessTestModels().then(ids => {
      if (active) setResult({ ids, error: ids.length ? "" : "empty" });
    }, reason => {
      if (active) setResult({ ids: [], error: String(reason).replace(/^Error:\s*/, "") });
    });
    return () => { active = false; };
  }, [open, collection?.enabled, collection?.updatedAt, primary?.id, primary?.enabled, primary?.updatedAt, retry]);

  const ids = result?.ids ?? [];
  const preferredId = primary?.modelPrefix ? `${primary.modelPrefix}/${preferred}` : preferred;
  const modelId = ids.includes(selected) ? selected : ids.includes(preferredId) ? preferredId : ids[0] ?? "";
  const error = result?.error;
  const message = !error ? ""
    : error === "empty" ? t("apiKeyFun.models.emptyFromKey")
    : error === "invalid_api_key" && primary?.enabled === false
      ? `${t("codex.localAccess.apiKey")} · ${t("common.apiBudget.disabled")}`
    : error === "service_disabled" ? t("common.apiBudget.service_disabled")
    : error === "token_limit_reached" ? t("common.apiBudget.token_limit_reached")
    : error === "budget_limit_reached" ? t("common.apiBudget.budget_limit_reached")
    : `${t("common.codexUsage.serviceUnavailable")} (${error})`;
  return { ids, modelId, select, loading: open && !result, error: message, retry: () => setRetry(n => n + 1) };
}
