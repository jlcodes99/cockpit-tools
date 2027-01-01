import "../../pages/CodexAccountDialogs.css";
import "./CodexServicePanelModal.css";
import { Check, Copy, Eye, EyeOff, X } from "lucide-react";
import { useRef, type ReactNode } from "react";
import { useEscCloseTopmost } from "../../hooks/useEscClose";
import { useModalFocusTrap } from "../../hooks/useModalFocusTrap";
import { useClipboardFeedback } from "../../hooks/useClipboardFeedback";
import { ModalErrorMessage } from "../ModalErrorMessage";
import { useTranslation } from "react-i18next";

export interface CodexServicePanelMetricItem {
  key: string;
  label: string;
  value: string;
  meta?: string;
  rawKey?: string;
}

export interface CodexServicePanelActionItem {
  key: string;
  label: string;
  variant?: "primary" | "secondary";
  icon?: ReactNode;
  disabled?: boolean;
  onClick: () => void;
}

interface CodexServicePanelModalProps {
  open: boolean;
  title: string;
  subtitle?: string;
  baseUrl: string;
  apiKeyDisplay: string;
  rawApiKey?: string;
  apiKeyVisible?: boolean;
  onClose: () => void;
  onToggleApiKeyVisible?: () => void;
  coreMetrics: CodexServicePanelMetricItem[];
  detailMetrics: CodexServicePanelMetricItem[];
  actions: CodexServicePanelActionItem[];
  connectionExtra?: ReactNode;
  emptyDetailText?: string;
}

type ConnectionProps = Pick<CodexServicePanelModalProps,
  "baseUrl" | "rawApiKey" | "apiKeyDisplay" | "apiKeyVisible" | "onToggleApiKeyVisible" | "connectionExtra"
>;

export function CodexServiceConnection({
  baseUrl, apiKeyDisplay, rawApiKey, apiKeyVisible, onToggleApiKeyVisible, connectionExtra,
}: ConnectionProps) {
  const { t } = useTranslation();
  const { copy, copied, failed } = useClipboardFeedback();
  const copyButton = (item: "address" | "key", value: string | undefined) => {
    const name = item === "address" ? t("codex.localAccess.baseUrl") : t("codex.localAccess.apiKey");
    const label = [t("common.copy"), name].join(" · ");
    return (
      <button
        type="button"
        className="folder-icon-btn cockpit-api-icon-btn"
        onClick={() => value && void copy(item, value)}
        disabled={!value}
        title={copied === item ? t("common.copied") : label}
        aria-label={label}
      >
        {copied === item ? <Check size={14} /> : <Copy size={14} />}
      </button>
    );
  };
  return (
    <section className="cockpit-api-connection-card">
      <div className="cockpit-api-connection-row">
        <span>{t("codex.localAccess.baseUrl")}</span>
        <code title={baseUrl}>{baseUrl}</code>
        {copyButton("address", baseUrl)}
      </div>
      <div className="cockpit-api-connection-row">
        <span>{t("codex.localAccess.apiKey")}</span>
        <code title={apiKeyVisible ? rawApiKey : undefined}>{apiKeyDisplay}</code>
        <div className="cockpit-api-connection-actions">
          {onToggleApiKeyVisible && (
            <button
              type="button"
              className="folder-icon-btn cockpit-api-icon-btn"
              onClick={onToggleApiKeyVisible}
              title={apiKeyVisible ? t("codex.localAccess.hideKey") : t("codex.localAccess.showKey")}
            >
              {apiKeyVisible ? <EyeOff size={14} /> : <Eye size={14} />}
            </button>
          )}
          {copyButton("key", rawApiKey)}
        </div>
      </div>
      <ModalErrorMessage message={failed ? t("common.copyFailed") : null} />
      {connectionExtra}
    </section>
  );
}

export function CodexServicePanelModal({
  open,
  title,
  subtitle,
  baseUrl,
  apiKeyDisplay,
  rawApiKey,
  apiKeyVisible = false,
  onClose,
  onToggleApiKeyVisible,
  coreMetrics,
  detailMetrics,
  actions,
  connectionExtra,
  emptyDetailText,
}: CodexServicePanelModalProps) {
  const { t } = useTranslation();
  const dialog = useRef<HTMLDivElement>(null);
  useModalFocusTrap(dialog, open);
  useEscCloseTopmost(open, onClose, dialog);
  if (!open) return null;

  return (
    <div className="modal-overlay">
      <div
        className="modal-content codex-account-dialog codex-service-details"
        ref={dialog}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
        onClick={(event) => event.stopPropagation()}
      >
        <div className="modal-header">
          <div className="codex-service-details-heading">
            <h2>{title}</h2>
            {subtitle ? (
              <span className="workspace-truncate" title={subtitle}>{subtitle}</span>
            ) : null}
          </div>
          <button
            className="modal-close"
            onClick={onClose}
            aria-label={t("common.close", "关闭")}
          >
            <X />
          </button>
        </div>

        <div className="modal-body">
          <CodexServiceConnection
            baseUrl={baseUrl}
            apiKeyDisplay={apiKeyDisplay}
            rawApiKey={rawApiKey}
            apiKeyVisible={apiKeyVisible}
            onToggleApiKeyVisible={onToggleApiKeyVisible}
            connectionExtra={connectionExtra}
          />

          {coreMetrics.length > 0 && <section className="codex-service-detail-totals">
            {coreMetrics.map((item) => (
              <div key={item.key}>
                <span className="codex-service-field-label">{item.label}</span>
                <strong>{item.value}</strong>
                {item.meta ? <small>{item.meta}</small> : null}
              </div>
            ))}
          </section>}

          <section className="codex-service-fields">
            <h3>{t("codex.modelProviders.usage.rawFields")}</h3>
            {detailMetrics.length ? (
              <dl>
                {detailMetrics.map(item => (
                  <div key={item.key}>
                    <dt title={item.rawKey}>{item.label}</dt>
                    <dd dir="auto">{item.value}</dd>
                  </div>
                ))}
              </dl>
            ) : <p>{emptyDetailText || t("codex.cockpitApi.noStats")}</p>}
          </section>
        </div>

        <div className="modal-footer">
          {[...actions].sort((a, b) => Number(a.variant === "primary") - Number(b.variant === "primary")).map((action) => (
            <button
              key={action.key}
              className={`btn ${action.variant === "primary" ? "btn-primary" : "btn-secondary"}`}
              onClick={action.onClick}
              disabled={action.disabled}
            >
              {action.icon}
              {action.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
