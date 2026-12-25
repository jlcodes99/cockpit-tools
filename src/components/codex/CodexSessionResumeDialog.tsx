import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useEscCloseTopmost } from "../../hooks/useEscClose";
import { useModalFocusTrap } from "../../hooks/useModalFocusTrap";
import type { InstanceProfile } from "../../types/instance";
import {
  getCodexSessionResumeSettings,
  quotaResumeQueue,
  saveCodexSessionResumeSettings,
  type CodexSessionResumeSettings,
  type CodexSessionResumeTarget,
} from "../../services/codexInstanceService";
import { ModalErrorMessage } from "../ModalErrorMessage";
import { SingleSelectDropdown } from "../SingleSelectDropdown";

const waitOptions = [25, 60, 120] as const;
const uuidPattern = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

function ResumeForm({ instanceId, cli, defaultInstance, onSaving }: {
  instanceId: string;
  cli: boolean;
  defaultInstance: boolean;
  onSaving: (saving: boolean) => void;
}) {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<CodexSessionResumeSettings>();
  const [error, setError] = useState<string>();
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);
  const field = useId();
  const [queue, setQueue] = useState<Awaited<ReturnType<typeof quotaResumeQueue>>>([]);
  useEffect(() => {
    if (cli || !settings?.onQuotaReset) return;
    let disposed = false;
    let timer: number;
    const read = async () => {
      try {
        const items = await quotaResumeQueue(instanceId);
        if (!disposed) setQueue(items);
      } catch (reason) {
        if (!disposed) setError(String(reason));
      }
      if (!disposed) timer = window.setTimeout(read, 5000);
    };
    void read();
    return () => { disposed = true; window.clearTimeout(timer); };
  }, [cli, instanceId, settings?.onQuotaReset]);

  useEffect(() => {
    let active = true;
    void getCodexSessionResumeSettings(instanceId).then((data) => {
      if (active) setSettings(data);
    }, (reason) => {
      if (active) setError(String(reason));
    });
    return () => { active = false; };
  }, [instanceId]);

  function edit(next: CodexSessionResumeSettings) {
    setSettings(next.onQuotaReset || !next.enabled || next.target !== "specific"
      ? { ...next, resumeAfterQuotaReset: false }
      : next);
    setSaved(false);
    setError(undefined);
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!settings || saving) return;
    const threadId = settings.threadId?.trim() || null;
    const hasValidThread = threadId != null && uuidPattern.test(threadId);
    if (settings.enabled && settings.target === "specific" && !hasValidThread) {
      setError(t("codex.instances.sessionResume.invalidId"));
      return;
    }
    if ((settings.enabled || settings.onQuotaReset) && !settings.prompt.trim()) {
      setError(t("codex.instances.sessionResume.promptRequired"));
      return;
    }
    setError(undefined);
    setSaved(false);
    setSaving(true);
    onSaving(true);
    try {
      const next = {
        ...settings, threadId: hasValidThread ? threadId : null,
        resumeAfterQuotaReset: Boolean(defaultInstance && !cli && settings.enabled &&
          settings.target === "specific" && settings.resumeAfterQuotaReset),
      };
      await saveCodexSessionResumeSettings(instanceId, next);
      setSettings(next);
      setSaved(true);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
      onSaving(false);
    }
  }

  return (
    <form onSubmit={(event) => void save(event)}>
      {!settings && !error && <p role="status">{t("common.loading")}</p>}
      {settings && (
        <>
          <div className="form-group">
            <label>
              <input type="checkbox" checked={settings.enabled} disabled={saving}
                onChange={(event) => edit({ ...settings, enabled: event.target.checked })} />
              {" "}{t("codex.instances.sessionResume.enabled")}
            </label>
          </div>
          {settings.enabled && (
            <>
              {cli && <p>{t("codex.instances.sessionResume.cliHint")}</p>}
              <div className="form-group">
                <label>{t("codex.instances.sessionResume.target")}</label>
                <SingleSelectDropdown
                  value={settings.target}
                  options={([
                    "recentActivity", "lastCreated", "previousDesktopSession", "specific", "allRunning",
                  ] as CodexSessionResumeTarget[]).filter(value =>
                    !cli || value !== "allRunning" || settings.target === value
                  ).map((value) => ({
                    value, label: t(`codex.instances.sessionResume.${value}`),
                  }))}
                  onChange={(target) => edit({ ...settings, target: target as CodexSessionResumeTarget })}
                  disabled={saving}
                  ariaLabel={t("codex.instances.sessionResume.target")}
                />
                {settings.target === "allRunning" && <p>{t("codex.instances.sessionResume.allRunningHint")}</p>}
              </div>
              {settings.target === "specific" && (
                <div className="form-group">
                  <label htmlFor={`${field}-thread`}>{t("codex.instances.sessionResume.threadId")}</label>
                  <input id={`${field}-thread`} className="form-input" disabled={saving}
                    value={settings.threadId ?? ""}
                    onChange={(event) => edit({ ...settings, threadId: event.target.value })} />
                </div>
              )}
              {!cli && (
                <div className="form-group">
                  <label>{t("codex.instances.sessionResume.waitSeconds")}</label>
                  <SingleSelectDropdown
                    value={String(settings.waitSeconds ?? 25)}
                    options={waitOptions.map(seconds => ({ value: String(seconds), label: String(seconds) }))}
                    onChange={(value) => {
                      const waitSeconds = waitOptions.find(seconds => String(seconds) === value);
                      if (waitSeconds !== undefined) edit({ ...settings, waitSeconds });
                    }}
                    disabled={saving}
                    ariaLabel={t("codex.instances.sessionResume.waitSeconds")}
                  />
                </div>
              )}
              {defaultInstance && !cli && settings.target === "specific" && (
                <div className="form-group">
                  <label>
                    <input type="checkbox" checked={settings.resumeAfterQuotaReset} disabled={saving || settings.onQuotaReset}
                      onChange={(event) => edit({ ...settings, resumeAfterQuotaReset: event.target.checked })} />
                    {" "}{t("codex.instances.sessionResume.quotaRecovery")}
                  </label>
                  <p>{t("codex.instances.sessionResume.quotaRecoveryHint")}</p>
                </div>
              )}
            </>
          )}
          {!cli && <div className="form-group">
            <button type="button" aria-pressed={!!settings.onQuotaReset} disabled={saving || (settings.enabled && settings.target === "specific" && settings.resumeAfterQuotaReset)}
              className={settings.onQuotaReset ? "btn btn-primary btn-sm" : "btn btn-secondary btn-sm"}
              onClick={() => edit({...settings, onQuotaReset: !settings.onQuotaReset})}>
              {t("codex.instances.sessionResume.quotaResume")}
            </button>
            {settings.onQuotaReset && queue.map(item => (
              <div key={item.turn} className="codex-quota-resume-item">
                <span title={item.thread}>{item.thread}</span>
                <time>{item.reset ? new Date(item.reset * 1000).toLocaleString() : "—"}</time>
                <button type="button" className="btn btn-secondary btn-sm"
                  onClick={() => void quotaResumeQueue(instanceId, item.turn).then(setQueue, e => setError(String(e)))}>
                  {t("common.cancel")}
                </button>
              </div>
            ))}
          </div>}
          {(settings.enabled || (!cli && settings.onQuotaReset)) && (
            <div className="form-group">
              <label htmlFor={`${field}-prompt`}>{t("codex.instances.sessionResume.prompt")}</label>
              <textarea id={`${field}-prompt`} className="form-input" rows={3} disabled={saving}
                value={settings.prompt}
                onChange={(event) => edit({ ...settings, prompt: event.target.value })} />
            </div>
          )}
          <div className="form-group">
            <button type="submit" className="btn btn-primary" disabled={saving}>
              {t(saving ? "common.loading" : "common.save")}
            </button>
            {saved && <p role="status">{t("common.saved")}</p>}
          </div>
        </>
      )}
      <ModalErrorMessage message={error} position="bottom" />
    </form>
  );
}

export function CodexSessionResumeDialog({ instances, onClose }: {
  instances: InstanceProfile[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const title = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const [saving, setSaving] = useState(false);
  const [instanceId, setInstanceId] = useState(instances[0]?.id ?? "");
  const selected = instances.find((instance) => instance.id === instanceId) ?? instances[0];

  useEscCloseTopmost(true, () => { if (!saving) onClose(); }, dialog);
  useModalFocusTrap(dialog, true);

  return (
    <div className="modal-overlay">
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby={title} tabIndex={-1} ref={dialog}>
        <div className="modal-header">
          <h2 id={title}>{t("codex.instances.sessionResume.title")}</h2>
          <button type="button" className="modal-close" onClick={onClose} disabled={saving}
            aria-label={t("common.close")}><X size={18} /></button>
        </div>
        <div className="modal-body">
          {selected && (
            <>
              <div className="form-group">
                <label>{t("instances.columns.instance")}</label>
                <SingleSelectDropdown
                  value={selected.id}
                  options={instances.map((instance) => ({ value: instance.id, label: instance.isDefault ? t("instances.defaultName") : instance.name }))}
                  onChange={setInstanceId}
                  disabled={saving}
                  ariaLabel={t("instances.columns.instance")}
                />
              </div>
              <ResumeForm key={selected.id} instanceId={selected.id} cli={selected.launchMode === "cli"}
                defaultInstance={selected.isDefault === true} onSaving={setSaving} />
            </>
          )}
        </div>
      </div>
    </div>
  );
}
