import { useEffect, useRef, useState, type FormEvent } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronRight, ExternalLink, Eye, EyeOff, Info, RefreshCw, Star } from "lucide-react";
import { ModalErrorMessage } from "../components/ModalErrorMessage";
import { SingleSelectDropdown } from "../components/SingleSelectDropdown";
import { RelayRouteSelect } from "../components/apiKeyFun/RelayRouteSelect";
import { OpenAIUsageKeyField } from "../components/codex/OpenAIUsageSettingsDialog";
import { isOpenAIOfficialUsageUrl, OPENAI_OFFICIAL_USAGE_BASE_URL } from "../utils/openaiOfficialUsage";
import { CODEX_API_PROVIDER_CUSTOM_ID, CODEX_API_PROVIDER_PRESETS, COCKPIT_API_PROVIDER_ID, resolveOllamaLocalPlaceholderKey } from "../utils/codexProviderPresets";
import { scrollElementIntoView } from "../utils/reducedMotion";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

export function CodexAccountApiKeyForm(props: CodexAccountsViewProps) {
  const {
    addMessage, addStatus, apiBaseUrlInput, apiKeyInput, apiKeyInputVisible, apiModelCatalogDraft,
    apiModelCatalogError, apiModelCatalogFetching, apiModelCatalogInput, apiModelCatalogSyncAvailable,
    apiProviderPresetId, apiSyncModelCatalogToCodex, formatCodexManagedApiKeyOptionLabel,
    handleApiBaseUrlInputChange, handleApiKeyInputChange, handleApiKeyLogin, handleFetchApiModelCatalog,
    handleSelectApiProviderPreset, handleSelectManagedProvider, handleSelectManagedProviderApiKey,
    managedProviderApiKeyId, managedProviders, managedProvidersLoading, newManagedProviderNameInput,
    OPENAI_OFFICIAL_PRESET_ID, page, selectedApiProviderPreset, selectedManagedProvider,
    selectedSponsorApiProviderTemplate, setApiKeyInputVisible, setApiModelCatalogError,
    setApiModelCatalogInput, setApiSyncModelCatalogToCodex, setNewManagedProviderNameInput,
    sponsorApiProviderTemplates, t,
  } = props;
  const localPlaceholderKey = resolveOllamaLocalPlaceholderKey(apiBaseUrlInput);
  const officialUsage = isOpenAIOfficialUsageUrl(apiBaseUrlInput.trim() || OPENAI_OFFICIAL_USAGE_BASE_URL);
  const [usageApiKey, setUsageApiKey] = useState("");
  useEffect(() => { setUsageApiKey(""); }, [apiKeyInput, apiBaseUrlInput]);
  const submitting = addStatus === "loading";
  const form = useRef<HTMLFormElement>(null);
  const catalog = useRef<HTMLDetailsElement>(null);
  const [error, setError] = useState<{field: "key" | "url"; message: string} | null>(null);
  const [linkError, setLinkError] = useState<string | null>(null);
  const linkAttempt = useRef(0);
  useEffect(() => {
    setLinkError(null);
    return () => { linkAttempt.current++; };
  }, [apiProviderPresetId, addStatus]);
  const handleOpenProviderLink = async (url: string) => {
    const attempt = ++linkAttempt.current;
    setLinkError(null);
    try {
      await openUrl(url);
    } catch {
      if (linkAttempt.current !== attempt) return;
      let result: string;
      try {
        await navigator.clipboard.writeText(url);
        result = t("common.copied");
      } catch {
        result = t("common.copyFailed");
      }
      if (linkAttempt.current === attempt) {
        setLinkError([t("common.openLinkFailed"), result].join(" · "));
      }
    }
  };
  useEffect(() => {
    if (!error && !apiModelCatalogError) return;
    if (apiModelCatalogError && catalog.current) catalog.current.open = true;
    const field = error ? form.current?.querySelector<HTMLElement>('[aria-invalid="true"]')
      : catalog.current?.querySelector("textarea");
    if (field) {
      field.focus({ preventScroll: true });
      scrollElementIntoView(field, { block: "center" });
    }
  }, [error, apiModelCatalogError]);

  const clearFeedback = () => {
    setError(null);
    setLinkError(null);
    if (addStatus === "success") page.beginAddAttempt();
    if (addMessage || addStatus !== "idle") {
      page.setAddStatus("idle");
      page.setAddMessage("");
    }
  };
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (submitting || apiModelCatalogFetching || !(apiKeyInput.trim() || localPlaceholderKey)) return;
    clearFeedback();
    const validation = await handleApiKeyLogin(officialUsage ? usageApiKey : undefined);
    if (validation) setError(validation);
  };

  const keyPage = selectedSponsorApiProviderTemplate?.apiKeyUrl || selectedApiProviderPreset?.apiKeyUrl;
  const saved = Boolean(selectedManagedProvider?.apiKeys.length);
  const provider = selectedManagedProvider && apiProviderPresetId === CODEX_API_PROVIDER_CUSTOM_ID
    ? "saved:" + selectedManagedProvider.id : apiProviderPresetId;
  const keyLabel = (key: NonNullable<typeof selectedManagedProvider>["apiKeys"][number]) =>
    formatCodexManagedApiKeyOptionLabel(key, t("codex.modelProviders.unnamedKey"));
  const keyError = error?.field === "key";
  const urlError = error?.field === "url";
  const selectEndpoint = (address: string) => {
    clearFeedback();
    handleApiBaseUrlInputChange(address);
  };

  return (
    <form id="codex-add-credential" className="codex-credential-form" ref={form}
      onSubmit={submit} onChangeCapture={event => {
        // Searching a portalled dropdown does not edit the current credentials.
        if (event.currentTarget.contains(event.target as Node)) clearFeedback();
      }}>
      {addStatus === "idle" && addMessage && (
        <div className="codex-credential-notice" role="status"><Info size={15} />{addMessage}</div>
      )}
      <div className="codex-credential-pair">
        <div className="codex-credential-field">
          <span>{t("codex.api.provider.label")}</span>
          <SingleSelectDropdown
            value={provider}
            disabled={submitting}
            ariaLabel={t("codex.api.provider.label")}
            search={{ label: t("codex.modelProviders.searchSavedProviders"), emptyLabel: t("workspaceUi.noMatches") }}
            onChange={(id) => {
              clearFeedback();
              if (id.startsWith("saved:")) handleSelectManagedProvider(id.slice(6));
              else handleSelectApiProviderPreset(id);
            }}
            options={[
              { value: CODEX_API_PROVIDER_CUSTOM_ID, label: t("codex.api.provider.custom") },
              ...managedProviders.map(item => ({
                value: "saved:" + item.id,
                label: item.name,
                title: item.name + " · " + item.baseUrl,
                searchText: [item.baseUrl, ...item.apiKeys.map(keyLabel)].join(" "),
                badge: <span className="codex-credential-saved">{t("common.saved")}</span>,
              })),
              ...sponsorApiProviderTemplates.map(item => ({
                value: item.id, label: item.name, searchText: item.baseUrl,
                badge: <Star size={12} className="api-provider-chip-badge" />,
              })),
              ...CODEX_API_PROVIDER_PRESETS.map(item => ({
                value: item.id, label: t(`codex.api.providers.${item.id}.name`, item.name),
                searchText: item.baseUrls.join(" "),
                badge: item.isPartner ? <Star size={12} className="api-provider-chip-badge" /> : undefined,
              })),
            ]}
          />
          {managedProvidersLoading && <small role="status">{t("common.loading")}</small>}
        </div>
        {saved && selectedManagedProvider ? (
          <div className="codex-credential-field">
            <span>{t("codex.modelProviders.selectSavedApiKey")}</span>
            <SingleSelectDropdown
              ariaLabel={t("codex.modelProviders.selectSavedApiKey")}
              search={{ label: t("codex.modelProviders.existingApiKeysSearch"), emptyLabel: t("common.shared.noMatch.desc") }}
              value={managedProviderApiKeyId}
              onChange={(id) => { clearFeedback(); handleSelectManagedProviderApiKey(id); }}
              disabled={submitting}
              options={[
                { value: "", label: t("codex.modelProviders.manualApiKeyOption") },
                ...selectedManagedProvider.apiKeys.map(key => ({ value: key.id, label: keyLabel(key) })),
              ]}
            />
          </div>
        ) : apiProviderPresetId !== COCKPIT_API_PROVIDER_ID && (
          <div className="codex-credential-field">
            <label htmlFor="codex-add-name">{t("codex.modelProviders.fields.name")} <small>{t("common.optional")}</small></label>
            <input id="codex-add-name" className="form-input" type="text" disabled={submitting}
              placeholder={t("codex.modelProviders.newProviderNamePlaceholder")}
              value={newManagedProviderNameInput} onChange={e => setNewManagedProviderNameInput(e.target.value)} />
          </div>
        )}
      </div>
      <div className="codex-credential-field">
        <label htmlFor="codex-add-url">{t("codex.api.baseUrl")}</label>
        <div className="ak-route-field">
          <input id="codex-add-url" type="text" value={apiBaseUrlInput} className="form-input"
            onChange={e => handleApiBaseUrlInputChange(e.target.value)}
            autoComplete="off" spellCheck={false} disabled={submitting}
            aria-invalid={urlError} aria-describedby={urlError ? "codex-add-url-error" : undefined}
            placeholder={t("codex.api.baseUrlPlaceholder")} />
          <RelayRouteSelect value={apiBaseUrlInput} disabled={submitting}
            partner={apiProviderPresetId === "relay:apikey-fun"} onChange={selectEndpoint} />
          {selectedApiProviderPreset && selectedApiProviderPreset.baseUrls.length > 1 && (
            <SingleSelectDropdown
              className="codex-credential-endpoints" ariaLabel={t("codex.api.provider.endpoint")}
              value={apiBaseUrlInput} placeholder={t("codex.api.provider.endpoint")}
              triggerLabel={t("codex.api.provider.endpoint")} onChange={selectEndpoint}
              disabled={submitting} menuWidth={360}
              options={selectedApiProviderPreset.baseUrls.map(url => ({ value: url, label: url }))}
            />
          )}
        </div>
        {urlError && <p id="codex-add-url-error" role="alert">{error.message}</p>}
      </div>
      <div className="codex-credential-field">
        <div className="codex-credential-label">
          <label htmlFor="codex-add-key">{t(officialUsage ? "codex.openaiUsage.callKey" : "codex.addModal.token")}</label>
          {keyPage && <button type="button" className="btn btn-link" onClick={() => void handleOpenProviderLink(keyPage)}>
            {t(apiProviderPresetId === COCKPIT_API_PROVIDER_ID ? "codex.api.provider.getApiKey" : "codex.api.provider.apiKeyPage")}
            <ExternalLink size={13} />
          </button>}
        </div>
        <div className="codex-credential-secret">
          <input id="codex-add-key" className="form-input" type={apiKeyInputVisible ? "text" : "password"}
            autoComplete="off" spellCheck={false} disabled={submitting} placeholder={localPlaceholderKey}
            aria-invalid={keyError} aria-describedby={keyError ? "codex-add-key-error" : undefined}
            value={apiKeyInput} onChange={e => handleApiKeyInputChange(e.target.value)} />
          <button type="button" className="btn btn-secondary" disabled={submitting}
            aria-label={t(apiKeyInputVisible ? "codex.api.hideApiKey" : "codex.api.showApiKey")}
            title={t(apiKeyInputVisible ? "codex.api.hideApiKey" : "codex.api.showApiKey")}
            onClick={() => setApiKeyInputVisible(visible => !visible)}>
            {apiKeyInputVisible ? <EyeOff size={16} /> : <Eye size={16} />}
          </button>
        </div>
        {keyError && <p id="codex-add-key-error" role="alert">{error.message}</p>}
        <ModalErrorMessage message={linkError} />
      </div>
      <div className="codex-credential-folds">
        {officialUsage && (
          <details className="codex-provider-fold">
            <summary><ChevronRight size={15} />{t("codex.openaiUsage.optional")}</summary>
            <OpenAIUsageKeyField value={usageApiKey} onChange={setUsageApiKey} disabled={submitting} t={t} />
          </details>
        )}
        {apiProviderPresetId !== OPENAI_OFFICIAL_PRESET_ID && (
          <details className="codex-provider-fold" ref={catalog}>
            <summary>
              <ChevronRight size={15} />{t("codex.api.modelCatalog.label")}
              <span className="codex-provider-fold-value">
                {t("codex.api.modelCatalog.count", { count: apiModelCatalogDraft.length })}
              </span>
            </summary>
            <div className="codex-provider-fold-body">
              <div className="codex-credential-field">
                <textarea id="codex-api-model-catalog-add" className="form-input" rows={5}
                  aria-label={t("codex.api.modelCatalog.label")} disabled={submitting}
                  aria-invalid={Boolean(apiModelCatalogError)}
                  aria-describedby={apiModelCatalogError ? "codex-add-catalog-error" : "codex-add-catalog-hint"}
                  value={apiModelCatalogInput} placeholder={t("codex.api.modelCatalog.placeholder")}
                  onChange={e => { setApiModelCatalogInput(e.target.value); setApiModelCatalogError(null); }} />
                {apiModelCatalogError && <p id="codex-add-catalog-error" role="alert">{apiModelCatalogError}</p>}
                <div className="codex-credential-fetch">
                  <small id="codex-add-catalog-hint">{t("codex.api.modelCatalog.editHint")}</small>
                  <button type="button" className="btn btn-secondary"
                    onClick={() => { clearFeedback(); void handleFetchApiModelCatalog(); }}
                    disabled={apiModelCatalogFetching || submitting || !(apiKeyInput.trim() || localPlaceholderKey)}>
                    <RefreshCw size={14} className={apiModelCatalogFetching ? "loading-spinner" : undefined} />
                    {t(apiModelCatalogFetching ? "codex.api.modelCatalog.fetching" : "codex.api.modelCatalog.fetch")}
                  </button>
                </div>
              </div>
              {apiModelCatalogSyncAvailable && (
                <label className="codex-import-api-service-toggle">
                  <span className="codex-import-api-service-toggle-copy">
                    <strong>{t("codex.api.modelCatalog.syncToggle")}</strong>
                    <small>{t("codex.api.modelCatalog.syncDescription")}</small>
                  </span>
                  <input type="checkbox" checked={apiSyncModelCatalogToCodex} disabled={submitting}
                    onChange={e => { setApiSyncModelCatalogToCodex(e.target.checked); setApiModelCatalogError(null); }} />
                  <span className="codex-import-api-service-switch" />
                </label>
              )}
            </div>
          </details>
        )}
      </div>
    </form>
  );
}
