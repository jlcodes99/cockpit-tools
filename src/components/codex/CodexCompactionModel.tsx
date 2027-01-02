import { useCallback, useEffect, useRef, useState } from "react";
import { Minimize2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  getCodexLocalAccessState,
  updateCodexLocalAccessModelRules,
} from "../../services/codexLocalAccessService";
import { compactionModelIds, withModelRulesTimeout } from "../../utils/codexCompactionModel";
import { subscribeCodexLocalAccessStateUpdates } from "../../utils/codexLocalAccessStateUpdates";
import { ModalErrorMessage } from "../ModalErrorMessage";
import { SingleSelectDropdown } from "../SingleSelectDropdown";

interface ModelSelectProps {
  ids: string[];
  value: string;
  disabled: boolean;
  saving?: boolean;
  onChange: (value: string) => void;
}

export function CodexCompactionModelSelect({ ids, value, disabled, saving, onChange }: ModelSelectProps) {
  const { t } = useTranslation();
  return (
    <SingleSelectDropdown
      className="codex-compaction-select"
      variant="compact"
      ariaLabel={t("codex.apiService.models.compactionModel")}
      disabled={disabled || saving}
      value={value}
      triggerLabel={saving ? t("common.saving") : undefined}
      onChange={onChange}
      search={{
        label: t("codex.apiService.models.compactionPlaceholder"),
        emptyLabel: t("workspaceUi.noMatches"),
        customLabel: (model) => t("codex.apiService.models.compactionCustom", { model }),
      }}
      menuWidth={304}
      menuMaxHeight={280}
      options={[
        { value: "", label: t("codex.apiService.models.compactionFollow") },
        ...compactionModelIds(ids, value).map((id) => ({ value: id, label: id })),
      ]}
    />
  );
}

type Selection = { model: string; ids: string[] };

export function CodexLaunchCompactionSetting({ disabled }: { disabled: boolean }) {
  const { t } = useTranslation();
  const [selection, setSelection] = useState<Selection | null>();
  const [error, setError] = useState<{ message: string; retryModel?: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const revision = useRef(0);
  const writing = useRef(false);

  const sync = useCallback(async (model?: string) => {
    if (writing.current) return;
    const request = ++revision.current;
    const save = model !== undefined;
    writing.current = save;
    setSaving(save);
    setError(null);
    try {
      const { collection, modelIds } = await withModelRulesTimeout(
        save ? updateCodexLocalAccessModelRules({ compactionModel: model }) : getCodexLocalAccessState(),
        t("common.configSaveTimeout"),
      );
      if (revision.current !== request) return;
      setSelection(collection?.gatewayMode === "native"
        ? { model: collection.compactionModel ?? "", ids: modelIds }
        : null);
    } catch (cause) {
      if (revision.current !== request) return;
      const detail = cause instanceof Error ? cause.message : String(cause);
      const timeout = detail === t("common.configSaveTimeout");
      setError({
        message: timeout ? detail : t(save ? "quickSettings.error.saveFailed" : "quickSettings.error.loadFailed", {
          error: detail,
        }),
        // A timed-out write may already have succeeded, so reread before another edit.
        retryModel: timeout ? undefined : model,
      });
    } finally {
      if (revision.current === request) {
        writing.current = false;
        setSaving(false);
      }
    }
  }, [t]);

  useEffect(() => {
    void sync();
    const unsubscribe = subscribeCodexLocalAccessStateUpdates(() => sync());
    return () => {
      revision.current++;
      writing.current = false;
      unsubscribe();
    };
  }, [sync]);

  if (selection === null) return null;
  return (
    <section className="codex-launch-preview-tool-row">
      <div className="codex-launch-preview-tool-icon"><Minimize2 size={16} /></div>
      <div className="codex-launch-preview-tool-copy">
        <h3>{t("codex.apiService.models.compactionModel")}</h3>
        <p>
          <strong>{t("codex.apiService.models.compactionImmediate")}</strong>
          {" · "}{t("codex.apiService.models.compactionHint")}
        </p>
        {selection === undefined && !error && <p role="status">{t("common.loading")}</p>}
        {error && (
          <div className="codex-launch-preview-tool-meta">
            <ModalErrorMessage message={error.message} position="bottom" />
            <button type="button" className="btn btn-secondary btn-sm"
              onClick={() => void sync(error.retryModel)}>
              {t("common.retry")}
            </button>
          </div>
        )}
      </div>
      {selection && (
        <CodexCompactionModelSelect ids={selection.ids} value={selection.model}
          disabled={disabled} saving={saving}
          onChange={(model) => { if (selection.model !== model) void sync(model); }} />
      )}
    </section>
  );
}
