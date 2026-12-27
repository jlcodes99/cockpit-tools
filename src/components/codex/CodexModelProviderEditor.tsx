import { useDialogControls } from '../../hooks/useDialogControls';
import { relayRoute } from "../../utils/apikeyFunLinks";
import { RelayRouteSelect } from "../apiKeyFun/RelayRouteSelect";
import { OpenAIUsageKeyField, OpenAIUsageSettingsButton } from "./OpenAIUsageSettingsDialog";
import { isOpenAIOfficialUsageUrl } from "../../utils/openaiOfficialUsage";
import "./CodexModelProviderEditor.css";
import { WorkspaceIdentity } from "../workspace/WorkspaceAccountSummary";
import { SingleSelectDropdown } from "../SingleSelectDropdown";
import { CodexProviderModelFetch } from "./CodexProviderModelFetch";
import { createPortal } from 'react-dom';
import { useEffect, useRef, useState } from 'react';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { CodexAnthropicProviderFields } from "./CodexAnthropicProviderFields";
import { ModalErrorMessage, useModalErrorState } from "../ModalErrorMessage";
import { Check, Copy, Eye, EyeOff, ChevronRight, HelpCircle, KeyRound, Pencil, Star, Trash2, X, Search } from "lucide-react";
import { CodexModelContextWindowTable } from "./CodexModelContextWindowTable";
import { CODEX_API_PROVIDER_CUSTOM_ID, CODEX_API_PROVIDER_PRESETS, DEEPSEEK_API_PROVIDER_ID, resolveOllamaLocalPlaceholderKey } from "../../utils/codexProviderPresets";
import { canConfigureCodexProviderVision } from "../../utils/codexProviderGateway";
import type { useCodexModelProviderManagerController } from './CodexModelProviderManager';

type Props = Pick<ReturnType<typeof useCodexModelProviderManagerController>,
  'accountEditor' | 'setAccountEditor' | 'accounts' | 'resolvePresentation' | 'providers' | 'editorModelKeyId' | 'selectEditorModelKey' | 'selectAccountEditorProvider' | 'maskAccountText' | 'closeModal' | 'currentEditingProvider' | 'editingApiKey' | 'existingApiKeySearchQuery' | 'form' | 'formError' | 'setFormError' | 'handleDeleteApiKey' | 'handleSaveApiKeyEdit' | 'handleSaveProvider' | 'handleSelectPresetEndpoint' | 'handleSelectProviderPreset' | 'handleSelectSponsorTemplate' | 'maskApiKey' | 'mutateForm' | 'parseModelCatalogText' | 'previewPaths' | 'resolveEnableModePreferenceForWireApi' | 'saving' | 'selectedPreset' | 'selectedPresetId' | 'selectedSponsorTemplate' | 'selectedSponsorTemplateId' | 'setEditingApiKey' | 'setExistingApiKeySearchQuery' | 'showModal' | 'sponsorProviderTemplates' | 't'>;

export function CodexModelProviderEditor(props: Props) {
  const { accountEditor, setAccountEditor, accounts, resolvePresentation, providers, editorModelKeyId, selectEditorModelKey, selectAccountEditorProvider, maskAccountText, closeModal, currentEditingProvider, editingApiKey, existingApiKeySearchQuery, form, formError, setFormError, handleDeleteApiKey, handleSaveApiKeyEdit, handleSaveProvider, handleSelectPresetEndpoint, handleSelectProviderPreset, handleSelectSponsorTemplate, maskApiKey, mutateForm, parseModelCatalogText, previewPaths, resolveEnableModePreferenceForWireApi, saving, selectedPreset, selectedPresetId, selectedSponsorTemplate, selectedSponsorTemplateId, setEditingApiKey, setExistingApiKeySearchQuery, showModal, sponsorProviderTemplates, t } = props;
  const editor = useDialogControls(showModal, closeModal, !saving);
  useModalScrollLock(showModal);
  const [apiKeyVisible, setApiKeyVisible] = useState(false);
  const [apiKeyCopied, setApiKeyCopied] = useState(false);
  const copyError = useModalErrorState();
  const copyVersion = useRef(0);
  useEffect(() => {
    setApiKeyVisible(false);
  }, [showModal, editingApiKey?.providerId, editingApiKey?.apiKeyId]);
  useEffect(() => {
    setApiKeyCopied(false);
    copyError.clear();
    return () => { copyVersion.current++; };
  }, [showModal, editingApiKey?.providerId, editingApiKey?.apiKeyId, editingApiKey?.apiKey, saving, copyError.clear]);
  const copyEditingApiKey = async () => {
    if (!editingApiKey) return;
    const version = ++copyVersion.current;
    copyError.clear();
    setApiKeyCopied(false);
    try {
      await navigator.clipboard.writeText(editingApiKey.apiKey);
      if (version === copyVersion.current) setApiKeyCopied(true);
    } catch {
      if (version === copyVersion.current) copyError.report(t('common.shared.export.copyFailed'));
    }
  };
  const selectedKey = currentEditingProvider?.apiKeys.find(key => key.id === (editorModelKeyId ?? accountEditor?.apiKeyId));
  const localPlaceholderKey = resolveOllamaLocalPlaceholderKey(form.baseUrl);
  const queryKey = form.newApiKey.trim() || selectedKey?.apiKey || currentEditingProvider?.apiKeys[0]?.apiKey || localPlaceholderKey;
  const boundAccount = accounts.find(account => account.id === accountEditor?.accountId);
  let officialDeepSeek = false;
  try { officialDeepSeek = new URL(form.baseUrl.trim()).hostname.toLowerCase() === "api.deepseek.com"; } catch { /* incomplete URL */ }
  const effectiveWireApi = officialDeepSeek ? "responses" : form.wireApi;
  const customResponses = effectiveWireApi === "responses" && !officialDeepSeek
    && selectedPresetId !== DEEPSEEK_API_PROVIDER_ID && selectedPresetId !== "openai_official";
  const [newKeyVisible, setNewKeyVisible] = useState(false);
  const bodyRef = useRef<HTMLDivElement>(null);
  const models = parseModelCatalogText(form.modelCatalogText);
  const keyPage = selectedSponsorTemplate?.apiKeyUrl || selectedPreset?.apiKeyUrl;
  const issue = formError?.field;
  const fieldHint = (field: NonNullable<NonNullable<Props['formError']>['field']>) =>
    issue === field && <p role="alert" className="codex-provider-field-error" id={`provider-error-${field}`}>{formError?.message}</p>;
  useEffect(() => { setNewKeyVisible(false); }, [showModal, form.providerId, editorModelKeyId]);
  useEffect(() => {
    if (!formError?.field || !showModal) return;
    const group = bodyRef.current?.querySelector<HTMLElement>(`[data-provider-field="${formError.field}"]`);
    if (!group) return;
    const section = group.closest('details');
    if (section) section.open = true;
    const input = group.querySelector<HTMLElement>('[aria-invalid="true"]') ?? group.querySelector<HTMLElement>('input, textarea');
    input?.focus({ preventScroll: true });
    (input ?? group).scrollIntoView({ block: 'center', inline: 'nearest' });
  }, [formError, showModal]);
  return showModal ? createPortal((
        <div className="modal-overlay">
          <div
            className="modal codex-provider-modal codex-provider-editor"
            {...editor} aria-labelledby="codex-provider-editor-title"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header">
              <h2 id="codex-provider-editor-title">
                {form.providerId
                  ? t("codex.modelProviders.editTitle", "编辑模型供应商")
                  : t("codex.modelProviders.createTitle", "新增模型供应商")}
              </h2>
              <button
                className="modal-close"
                onClick={closeModal}
                aria-label={t("common.close", "关闭")}
                disabled={saving}
              >
                <X />
              </button>
            </div>
            <div className="modal-body" ref={bodyRef}
              onChangeCapture={() => { copyError.clear(); if (formError) setFormError(null); }}>
              {accountEditor && <section className="form-group">
                {boundAccount
                  ? <WorkspaceIdentity platform="codex" info={resolvePresentation(boundAccount)} mask={maskAccountText} />
                  : <strong className="workspace-truncate" title={maskAccountText(accountEditor.accountId)}>{maskAccountText(accountEditor.accountId)}</strong>}
                <SingleSelectDropdown value={form.providerId ?? ""} options={providers.map(provider => ({ value: provider.id, label: provider.name }))}
                  onChange={selectAccountEditorProvider} disabled={saving} placeholder={t("codex.modelProviders.selectSavedProvider")} />
                <label>{t("codex.modelProviders.selectSavedApiKey")}</label>
                <SingleSelectDropdown value={accountEditor.apiKeyId}
                  options={[...(currentEditingProvider?.apiKeys ?? []).map(key => ({ value: key.id, label: key.name || maskApiKey(key.apiKey) })), { value: "__new__", label: t("codex.modelProviders.fields.newApiKey") }]}
                  onChange={apiKeyId => { setAccountEditor(current => current ? { ...current, apiKeyId } : null); selectEditorModelKey(apiKeyId); }} disabled={saving} />
                {effectiveWireApi === "responses" && selectedPresetId !== "openai_official" && <label className="provider-vision-toggle">
                  <span className="provider-vision-toggle-copy"><span>{t("codex.api.modelCatalog.syncToggle")}</span><small>{t("codex.api.modelCatalog.syncDescription")}</small></span>
                  <span className="provider-vision-switch"><input type="checkbox" checked={accountEditor.syncModels} onChange={event => { mutateForm({}); setAccountEditor(current => current ? { ...current, syncModels: event.target.checked } : null); }} disabled={saving} /><span className="provider-vision-switch-track" /></span>
                </label>}
              </section>}
              <div className="codex-provider-form-pair">
                <div className="form-group">
                  <label>{t("codex.api.provider.label", "供应商")}</label>
                  <SingleSelectDropdown
                    ariaLabel={t('codex.api.provider.label')}
                    value={selectedSponsorTemplateId ? `sponsor:${selectedSponsorTemplateId}` : selectedPresetId}
                    disabled={saving}
                    search={{ label: t('codex.modelProviders.searchSavedProviders'), emptyLabel: t('workspaceUi.noMatches') }}
                    options={[
                      { value: CODEX_API_PROVIDER_CUSTOM_ID, label: t('codex.api.provider.custom') },
                      ...sponsorProviderTemplates.map(template => ({
                        value: `sponsor:${template.id}`, label: template.name,
                        badge: <Star size={12} className="api-provider-chip-badge" />,
                      })),
                      ...CODEX_API_PROVIDER_PRESETS.filter(preset => !preset.isService).map(preset => ({
                        value: preset.id,
                        label: t(`codex.api.providers.${preset.id}.name`, preset.name),
                        badge: preset.isPartner ? <Star size={12} className="api-provider-chip-badge" /> : undefined,
                      })),
                    ]}
                    onChange={id => {
                      const sponsor = sponsorProviderTemplates.find(template => `sponsor:${template.id}` === id);
                      if (sponsor) handleSelectSponsorTemplate(sponsor);
                      else handleSelectProviderPreset(id);
                    }}
                  />
                </div>
                <div className="form-group" data-provider-field="name">
                  <label htmlFor="provider-name">{t('codex.modelProviders.fields.name')}</label>
                  <input id="provider-name" className="form-input" value={form.name} disabled={saving}
                    aria-invalid={issue === 'name'} aria-describedby={issue === 'name' ? 'provider-error-name' : undefined}
                    onChange={event => mutateForm({ name: event.target.value })} />
                  {fieldHint('name')}
                </div>
              </div>
              {selectedPreset && selectedPreset.baseUrls.length > 1 && (
                <div className="form-group">
                  <label>
                    {t("codex.api.provider.endpoint", "供应商端点")}
                  </label>
                  <div className="api-provider-endpoint-list">
                    {selectedPreset.baseUrls.map((baseUrl) => (
                      <button
                        key={baseUrl}
                        className={`api-provider-endpoint-chip ${form.baseUrl === baseUrl ? "active" : ""}`}
                        onClick={() => handleSelectPresetEndpoint(baseUrl)}
                        type="button"
                        disabled={saving}
                      >
                        {baseUrl}
                      </button>
                    ))}
                  </div>
                </div>
              )}
              <div className="form-group" data-provider-field="baseUrl">
                <label htmlFor="provider-url">
                  {t("codex.modelProviders.fields.baseUrl", "Base URL")}
                </label>
                <div className="ak-route-field">
                  <input
                    className="form-input"
                    id="provider-url" type="text" spellCheck={false}
                    aria-invalid={issue === 'baseUrl'} aria-describedby={issue === 'baseUrl' ? 'provider-error-baseUrl' : undefined}
                    value={form.baseUrl}
                    onChange={(event) =>
                      mutateForm({ baseUrl: event.target.value })
                    }
                    disabled={saving}
                  />
                  <RelayRouteSelect value={form.baseUrl} disabled={saving}
                    partner={selectedSponsorTemplateId === "relay:apikey-fun" || currentEditingProvider?.sourceTag === "relay:apikey-fun" || Boolean(relayRoute(currentEditingProvider?.baseUrl))}
                    onChange={baseUrl => mutateForm({ baseUrl })} />
                </div>
                {fieldHint('baseUrl')}
              </div>
              {!officialDeepSeek && <div className="form-group">
                <label className="codex-provider-label-with-help">
                  <span>{t("codex.modelProviders.fields.wireApi", "协议")}</span>
                  <span
                    className="codex-provider-inline-help"
                    title={t(
                      "codex.modelProviders.wireApi.help",
                      "大多数供应商请选择 Responses；仅当供应商明确只支持 Chat Completions 时再切换。如果不确定，优先选 Responses。",
                    )}
                    aria-label={t(
                      "codex.modelProviders.wireApi.helpAria",
                      "查看协议说明",
                    )}
                  >
                    <HelpCircle size={14} />
                  </span>
                </label>
                <div className="api-provider-chip-list" role="group" aria-label={t("codex.modelProviders.fields.wireApi")}>
                  <button
                    type="button"
                    aria-pressed={effectiveWireApi === "responses"} className={`api-provider-chip ${effectiveWireApi === "responses" ? "active" : ""}`}
                    onClick={() =>
                      mutateForm({
                        wireApi: "responses",
                        enableModePreference:
                          resolveEnableModePreferenceForWireApi(
                            "responses",
                            selectedPresetId,
                          ),
                      })
                    }
                    disabled={saving}
                  >
                    <span>
                      {t("codex.modelProviders.wireApi.responses", "Responses 原生")}
                    </span>
                  </button>
                  <button
                    type="button"
                    aria-pressed={effectiveWireApi === "chat_completions"} className={`api-provider-chip ${effectiveWireApi === "chat_completions" ? "active" : ""}`}
                    onClick={() =>
                      mutateForm({
                        wireApi: "chat_completions",
                        supportsWebsockets: false,
                        enableModePreference:
                          resolveEnableModePreferenceForWireApi(
                            "chat_completions",
                            selectedPresetId,
                          ),
                      })
                    }
                    disabled={saving}
                  >
                    <span>
                      {t(
                        "codex.modelProviders.wireApi.chatCompletions",
                        "Chat Completions 协议",
                      )}
                    </span>
                  </button>
                  <button type="button" aria-pressed={effectiveWireApi === "anthropic"} className={`api-provider-chip ${effectiveWireApi === "anthropic" ? "active" : ""}`}
                    disabled={saving} onClick={() => mutateForm({ wireApi: "anthropic", supportsWebsockets: false, enableModePreference: "gateway" })}>
                    {t("codex.modelProviders.wireApi.anthropic")}
                  </button>
                </div>
                {selectedPresetId === DEEPSEEK_API_PROVIDER_ID && (
                  <p className="api-provider-hint">
                    {effectiveWireApi === "responses"
                      ? t(
                          "codex.modelProviders.wireApi.deepseekResponsesHint",
                          "原生 Responses 直连官方 API，写入官方 models.json（工具/shell/apply_patch），默认模型 deepseek-flash。",
                        )
                      : t(
                          "codex.modelProviders.wireApi.deepseekChatHint",
                          "DeepSeek Chat Completions 走本地网关协议转换，适合兼容旧链路；需要官方 Codex 工具形态时请选 Responses。",
                        )}
                  </p>
                )}
              </div>}
              {effectiveWireApi === "chat_completions" && (
                <p className="api-provider-hint">
                  {t(
                    "codex.modelProviders.gatewayHint",
                    "第三方供应商启动时会使用本地网关隔离实例并完成协议转换；OpenAI 官方供应商保持直连。",
                  )}
                </p>
              )}
              {currentEditingProvider &&
                currentEditingProvider.apiKeys.length > 0 && (
                  <div className="form-group">
                    <label>
                      {t(
                        "codex.modelProviders.existingApiKeys",
                        "现有 API Keys",
                      )}
                    </label>
                    {currentEditingProvider.apiKeys.length > 5 && (
                      <div className="search-box codex-provider-key-search">
                        <Search className="search-icon" size={16} />
                        <input
                          type="text"
                          placeholder={t(
                            "codex.modelProviders.existingApiKeysSearch",
                            "搜索已有 API Key…",
                          )}
                          value={existingApiKeySearchQuery}
                          onChange={(event) =>
                            setExistingApiKeySearchQuery(event.target.value)
                          }
                          disabled={saving}
                        />
                      </div>
                    )}
                    <div className="codex-provider-key-list inline">
                      {currentEditingProvider.apiKeys
                        .filter((item) => {
                          const query = existingApiKeySearchQuery
                            .trim()
                            .toLowerCase();
                          if (!query) return true;
                          const label = (
                            item.name ||
                            t("codex.modelProviders.unnamedKey", "未命名 Key")
                          ).toLowerCase();
                          const masked = maskApiKey(item.apiKey).toLowerCase();
                          return (
                            label.includes(query) ||
                            masked.includes(query) ||
                            item.apiKey.toLowerCase().includes(query)
                          );
                        })
                        .map((item) => {
                          const isEditing = editingApiKey?.apiKeyId === item.id;
                          if (isEditing && editingApiKey) {
                            return (
                              <div
                                className="codex-provider-key-row is-editing"
                                key={item.id}
                              >
                                <div className="codex-provider-key-edit-fields" data-provider-field="existingKey">
                                  <input
                                    className="form-input"
                                    type="text"
                                    value={editingApiKey.name}
                                    onChange={(event) =>
                                      setEditingApiKey((current) =>
                                        current
                                          ? { ...current, name: event.target.value }
                                          : current,
                                      )
                                    }
                                    placeholder={t(
                                      "codex.modelProviders.fields.newApiKeyName",
                                      "API Key name (optional)",
                                    )}
                                    disabled={saving}
                                  />
                                  <div className="codex-provider-key-input">
                                    <input
                                      className="form-input"
                                      type={apiKeyVisible ? "text" : "password"}
                                      aria-label={t("codex.addModal.token")}
                                      aria-invalid={issue === 'existingKey'}
                                      value={editingApiKey.apiKey}
                                      onChange={(event) =>
                                        setEditingApiKey((current) =>
                                          current
                                            ? { ...current, apiKey: event.target.value }
                                            : current,
                                        )
                                      }
                                      placeholder={t("codex.addModal.token")}
                                      autoComplete="off"
                                      spellCheck={false}
                                      disabled={saving}
                                    />
                                    <button
                                      type="button"
                                      className="btn btn-secondary"
                                      onClick={() => { copyError.clear(); setApiKeyVisible(current => !current); }}
                                      disabled={saving}
                                      title={t(apiKeyVisible ? "codex.api.hideApiKey" : "codex.api.showApiKey")}
                                      aria-label={t(apiKeyVisible ? "codex.api.hideApiKey" : "codex.api.showApiKey")}
                                      aria-pressed={apiKeyVisible}
                                    >
                                      {apiKeyVisible ? <EyeOff size={16} /> : <Eye size={16} />}
                                    </button>
                                    <button
                                      type="button"
                                      className="btn btn-secondary"
                                      onClick={() => void copyEditingApiKey()}
                                      disabled={saving}
                                      title={t(apiKeyCopied ? "common.copied" : "common.copy")}
                                      aria-label={t(apiKeyCopied ? "common.copied" : "common.copy")}
                                    >
                                      {apiKeyCopied ? <Check size={16} /> : <Copy size={16} />}
                                    </button>
                                  </div>
                                  {fieldHint('existingKey')}
                                </div>
                                <div className="codex-provider-key-edit-actions">
                                  <button
                                    type="button"
                                    className="action-btn success"
                                    onClick={() => { copyError.clear(); void handleSaveApiKeyEdit(); }}
                                    disabled={saving}
                                    title={t("common.save", "Save")}
                                  >
                                    <Check size={12} />
                                  </button>
                                  <button
                                    type="button"
                                    className="action-btn"
                                    onClick={() => setEditingApiKey(null)}
                                    disabled={saving}
                                    title={t("common.cancel", "Cancel")}
                                  >
                                    <X size={12} />
                                  </button>
                                </div>
                              </div>
                            );
                          }
                          return (
                            <div className="codex-provider-key-row" key={item.id}>
                          <div className="codex-provider-key-text">
                            <span className="codex-provider-key-name">
                              {item.name ||
                                t(
                                  "codex.modelProviders.unnamedKey",
                                  "未命名 Key",
                                )}
                            </span>
                            <code>{maskApiKey(item.apiKey)}</code>
                          </div>
                          <button
                            type="button"
                            className="action-btn"
                            onClick={() =>
                              setEditingApiKey({
                                providerId: currentEditingProvider.id,
                                apiKeyId: item.id,
                                originalApiKey: item.apiKey,
                                apiKey: item.apiKey,
                                name: item.name,
                              })
                            }
                            disabled={saving}
                            title={t("codex.modelProviders.editApiKey")}
                          >
                            <KeyRound size={12} />
                          </button>
                          <button
                            type="button"
                            className="action-btn"
                            onClick={() =>
                              setEditingApiKey({ providerId: currentEditingProvider.id, apiKeyId: item.id,
                                originalApiKey: item.apiKey, apiKey: item.apiKey, name: item.name })
                            }
                            disabled={saving}
                            title={t("common.rename", "重命名")}
                          >
                            <Pencil size={12} />
                          </button>
                          <button
                            type="button"
                            className="action-btn danger"
                            onClick={() =>
                              void handleDeleteApiKey(
                                currentEditingProvider,
                                item,
                              )
                            }
                            disabled={saving}
                            title={t("common.delete", "删除")}
                          >
                            <Trash2 size={12} />
                          </button>
                            </div>
                          );
                        })}
                    </div>
                  </div>
                )}
              <div className="codex-provider-form-pair codex-provider-credential">
                <div className="form-group" data-provider-field="newKey">
                  <div className="codex-provider-key-label">
                    <label htmlFor="provider-new-key">
                      {t(isOpenAIOfficialUsageUrl(form.baseUrl) ? 'codex.openaiUsage.callKey'
                        : currentEditingProvider ? 'codex.modelProviders.fields.newApiKey' : 'codex.addModal.token')}
                    </label>
                    {keyPage && <a href={keyPage} target="_blank" rel="noreferrer">
                      <KeyRound size={13} />{t('codex.api.provider.apiKeyPage')}
                    </a>}
                  </div>
                  <div className="codex-provider-key-input">
                    <input className="form-input" id="provider-new-key" type={newKeyVisible ? 'text' : 'password'}
                      autoComplete="off" spellCheck={false} value={form.newApiKey} placeholder={localPlaceholderKey}
                      aria-invalid={issue === 'newKey'} aria-describedby={issue === 'newKey' ? 'provider-error-newKey' : undefined}
                      onChange={event => mutateForm({ newApiKey: event.target.value, newUsageApiKey: '' })} disabled={saving} />
                    <button type="button" className="btn btn-secondary" disabled={saving} aria-pressed={newKeyVisible}
                      title={t(newKeyVisible ? 'codex.api.hideApiKey' : 'codex.api.showApiKey')}
                      onClick={() => setNewKeyVisible(visible => !visible)}>
                      {newKeyVisible ? <EyeOff size={15} /> : <Eye size={15} />}
                    </button>
                  </div>
                  {fieldHint('newKey')}
                </div>
                <div className="form-group">
                  <label htmlFor="provider-key-name">{t('codex.modelProviders.fields.newApiKeyName')}</label>
                  <input className="form-input" id="provider-key-name" value={form.newApiKeyName} disabled={saving}
                    onChange={event => mutateForm({ newApiKeyName: event.target.value })} />
                </div>
              </div>
              {effectiveWireApi === "anthropic" && <CodexAnthropicProviderFields
                baseUrl={form.baseUrl} apiKey={queryKey}
                authScheme={form.authScheme} disabled={saving}
                onAuthScheme={authScheme => mutateForm({ authScheme })}
                onImport={config => mutateForm({ baseUrl: config.baseUrl, newApiKey: config.apiKey, authScheme: config.authScheme,
                  modelCatalogText: config.models.join("\n"), supportsWebsockets: false, enableModePreference: "gateway" })}
                onModels={models => mutateForm({ modelCatalogText: [...new Set([...parseModelCatalogText(form.modelCatalogText), ...models])].join("\n") })} />}
              <div className="codex-provider-folds">
                <details className="codex-provider-fold">
                  <summary>
                    <ChevronRight size={15} />
                    <span>{t('codex.apiService.tabs.models')}</span>
                    <span className="codex-provider-fold-value">{t('codex.api.modelCatalog.count', { count: models.length })}</span>
                  </summary>
                  <div className="codex-provider-fold-body">
                    {currentEditingProvider && <div className="form-group">
                      <label>{t("codex.modelProviders.editor.modelScope")}</label>
                      <SingleSelectDropdown value={editorModelKeyId ?? ""} options={[{ value: "", label: t("codex.modelProviders.editor.providerDefault") }, ...currentEditingProvider.apiKeys.map(key => ({ value: key.id, label: key.name || maskApiKey(key.apiKey) })), { value: "__new__", label: t("codex.modelProviders.fields.newApiKey") }]}
                        onChange={selectEditorModelKey} disabled={saving} />
                      <p className="api-provider-hint">{t("codex.modelProviders.editor.sharedSettings")}</p>
                    </div>}
                    <div className="form-group" data-provider-field="models">
                      <label htmlFor="provider-model-catalog">{t('codex.modelProviders.fields.modelCatalog')}</label>
                      <textarea id="provider-model-catalog" className="form-input" rows={4} value={form.modelCatalogText}
                        aria-invalid={issue === 'models' && !formError?.model} placeholder={t('codex.api.modelCatalog.placeholder')}
                        onChange={event => mutateForm({ modelCatalogText: event.target.value })} disabled={saving} />
                      {effectiveWireApi !== "anthropic" && <CodexProviderModelFetch baseUrl={form.baseUrl} apiKey={queryKey} wireApi={effectiveWireApi} authScheme={form.authScheme} disabled={saving}
                        onModels={models => mutateForm({ modelCatalogText: models.join("\n") })} />}
                      <CodexModelContextWindowTable
                        models={models} invalidModel={formError?.model}
                        drafts={form.modelContextWindowsDraft}
                        showContextWindow={true}
                        onChange={(model, value) =>
                          mutateForm({
                            modelContextWindowsDraft: {
                              ...form.modelContextWindowsDraft,
                              [model]: value,
                            },
                          })
                        }
                        visionStates={form.visionModelStates}
                        visionDefault={form.supportsVision}
                        audioStates={form.audioModelStates}
                        onAudioChange={customResponses ? (model, value) =>
                          mutateForm({ audioModelStates: { ...form.audioModelStates, [model]: value } }) : undefined}
                        onVisionChange={(model, value) =>
                          mutateForm({
                            visionModelStates: {
                              ...form.visionModelStates,
                              [model]: value,
                            },
                          })
                        }
                        disabled={saving}
                      />
                      {customResponses && models.length > 0 && <p className="api-provider-hint">{t("codex.modelProviders.fields.audioInputHint")}</p>}
                      {fieldHint('models')}
                    </div>
                    {/* DeepSeek Responses 只保留逐模型能力；其他第三方协议均可配置默认值。 */}
                    {canConfigureCodexProviderVision({ presetId: selectedPresetId, wireApi: effectiveWireApi }) && (
                      <>
                        <div className="form-group">
                          <label>
                            {t(
                              "codex.modelProviders.fields.visionCapability",
                              "图片输入能力",
                            )}
                          </label>
                          <label className="provider-vision-toggle">
                            <span className="provider-vision-toggle-copy">
                              <span className="provider-vision-toggle-title">
                                {t(
                                  "codex.modelProviders.vision.allModels",
                                  "图片输入",
                                )}
                              </span>
                              <span className="provider-vision-toggle-desc">
                                {t(
                                  "codex.modelProviders.vision.providerDefaultHint",
                                  "未单独设置的模型使用此默认值，GPT-5.6 Sol、GPT-5.6 Luna 等模型默认支持图片。可在模型列表中单独关闭。网关无法匹配视觉模型时会省略图片并继续处理文本。",
                                )}
                              </span>
                            </span>
                            <span className="provider-vision-switch">
                              <input
                                type="checkbox"
                                checked={form.supportsVision}
                                onChange={(event) =>
                                  mutateForm({ supportsVision: event.target.checked })
                                }
                                disabled={saving}
                              />
                              <span className="provider-vision-switch-track" />
                            </span>
                          </label>
                        </div>
                        {models.length === 0 && (
                          <div className="form-group">
                            <label>
                              {t(
                                "codex.modelProviders.fields.visionModels",
                                "支持图片的模型",
                              )}
                            </label>
                            <textarea
                              className="form-input"
                              rows={3}
                              value={form.visionModelText}
                              onChange={(event) =>
                                mutateForm({ visionModelText: event.target.value })
                              }
                              placeholder={"qwen-vl-plus\ngpt-6.1-sol"}
                              disabled={saving}
                            />
                            <p className="api-provider-hint">
                              {t(
                                "codex.modelProviders.vision.modelsHint",
                                "每行一个模型名。适合同一供应商里只有部分视觉模型支持粘贴图片的情况。",
                              )}
                            </p>
                          </div>
                        )}
                        <div className="form-group">
                          <label>
                            {t(
                              "codex.modelProviders.fields.visionRoutingModel",
                              "图片请求默认模型",
                            )}
                          </label>
                          <input
                            className="form-input"
                            value={form.visionRoutingModel}
                            onChange={(event) =>
                              mutateForm({ visionRoutingModel: event.target.value })
                            }
                            placeholder={"mimo-v2.5"}
                            disabled={saving}
                          />
                          <p className="api-provider-hint">
                            {t(
                              "codex.modelProviders.vision.routingModelHint",
                              "当前模型不支持图片时，网关会改用该模型；留空时自动使用唯一视觉模型，否则省略图片并继续处理文本。",
                            )}
                          </p>
                        </div>
                      </>
                    )}
                  </div>
                </details>
                <details className="codex-provider-fold">
                  <summary><ChevronRight size={15} /><span>{t('common.advancedSettings')}</span></summary>
                  <div className="codex-provider-fold-body">
                    {/* DeepSeek 官方 Responses 强制直连、不支持 WebSocket：不展示该开关。 */}
                    {effectiveWireApi === "responses" &&
                      selectedPresetId !== DEEPSEEK_API_PROVIDER_ID && (
                      <div className="form-group">
                        <label>
                          {t(
                            "codex.modelProviders.fields.supportsWebsockets",
                            "WebSocket 传输",
                          )}
                        </label>
                        <label className="provider-vision-toggle">
                          <span className="provider-vision-toggle-copy">
                            <span className="provider-vision-toggle-title">
                              {t(
                                "codex.modelProviders.websockets.title",
                                "允许 Codex 使用 Responses WebSocket",
                              )}
                            </span>
                            <span className="provider-vision-toggle-desc">
                              {t(
                                "codex.modelProviders.websockets.help",
                                "仅在供应商明确支持 Responses WebSocket 时开启；连接方式可通过 Codex 或代理服务日志确认。",
                              )}
                            </span>
                          </span>
                          <span className="provider-vision-switch">
                            <input
                              type="checkbox"
                              checked={form.supportsWebsockets}
                              onChange={(event) =>
                                mutateForm({ supportsWebsockets: event.target.checked })
                              }
                              disabled={
                                saving ||
                                selectedPresetId === "openai_official" ||
                                selectedPresetId === DEEPSEEK_API_PROVIDER_ID
                              }
                            />
                            <span className="provider-vision-switch-track" />
                          </span>
                        </label>
                      </div>
                    )}
                    {customResponses && (
                      <div className="form-group">
                        <label>{t("codex.modelProviders.responsesTools.title")}</label>
                        <div className="api-provider-chip-list" role="group" aria-label={t("codex.modelProviders.responsesTools.title")}>
                          {(["auto", "search", "code_mode_only"] as const).map(mode => (
                            <button key={mode} type="button" disabled={saving}
                              className={`api-provider-chip ${form.responsesTools === mode ? "active" : ""}`}
                              aria-pressed={form.responsesTools === mode}
                              onClick={() => mutateForm({ responsesTools: mode })}>
                              {t(`codex.modelProviders.responsesTools.${mode}`)}
                            </button>
                          ))}
                        </div>
                        <p className="api-provider-hint">{t("codex.modelProviders.responsesTools.hint")}</p>
                      </div>
                    )}
                    <div className="form-group" data-provider-field="apiKeyUrl">
                      <label htmlFor="provider-api-key-url">
                        {t(
                          "codex.modelProviders.fields.apiKeyUrl",
                          "API Key 页面（可选）",
                        )}
                      </label>
                      <input
                        className="form-input"
                        type="text"
                        id="provider-api-key-url" value={form.apiKeyUrl} aria-invalid={issue === "apiKeyUrl"}
                        onChange={(event) =>
                          mutateForm({ apiKeyUrl: event.target.value })
                        }
                        disabled={saving}
                      />
                      {fieldHint('apiKeyUrl')}
                    </div>
                    <div className="codex-provider-storage-path">
                      <span>{t('codex.modelProviders.preview.providerStoreTitle')}</span>
                      <code title={previewPaths.providerStorePath}>{previewPaths.providerStorePath}</code>
                    </div>
                  </div>
                </details>
                {isOpenAIOfficialUsageUrl(form.baseUrl) && <details className="codex-provider-fold">
                  <summary><ChevronRight size={15} />{t('codex.openaiUsage.optional')}</summary>
                  {form.newApiKey.trim() || !currentEditingProvider
                    ? <OpenAIUsageKeyField value={form.newUsageApiKey} onChange={newUsageApiKey => mutateForm({ newUsageApiKey })} disabled={saving} t={t} />
                    : <OpenAIUsageSettingsButton provider={currentEditingProvider} apiKey={queryKey} t={t} />}
                </details>}

                {!accountEditor && !isOpenAIOfficialUsageUrl(form.baseUrl) && <details className="codex-provider-fold">
                  <summary><ChevronRight size={15} />{t("codex.customProviderUsage.title", "自定义额度查询")}</summary>
                  <div className="form-group" data-provider-field="usage">
                    <label htmlFor="codex-custom-provider-usage">{t("codex.customProviderUsage.settings", "查询设置（JSON）")}</label>
                    <textarea
                      id="codex-custom-provider-usage"
                      className="form-input"
                      rows={7}
                      disabled={saving}
                      aria-invalid={issue === "usage"} value={form.customUsageText}
                      onChange={event => mutateForm({ customUsageText: event.target.value })}
                      placeholder={'{\n  "endpoint": "/v1/usage",\n  "mappings": {"remaining": "remaining | quota.remaining | balance"},\n  "unit": "CNY"\n}'}
                    />
                    {fieldHint('usage')}
                    <p className="api-provider-hint">{t("codex.customProviderUsage.hint", "留空使用自动查询。可填写 headers 添加请求头。字段路径用 | 连接时按顺序取第一个有值的字段。")}</p>
                  </div>
                </details>}
              </div>
              <p className="codex-provider-save-note">{t('codex.modelProviders.editor.saveScope')}</p>
            </div>
            <ModalErrorMessage className="codex-provider-submit-error"
              message={copyError.message || (!issue && formError?.message) || null} scrollKey={copyError.scrollKey} />
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={closeModal}
                disabled={saving}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                className="btn btn-primary codex-provider-save-button"
                onClick={() => { copyError.clear(); void handleSaveProvider(); }}
                disabled={saving}
              >
                <span className="codex-provider-save-button-label">
                  <span aria-hidden={saving}>
                    {t("common.save", "保存")}
                  </span>
                  <span aria-hidden={!saving}>
                    {t("common.saving", "保存中...")}
                  </span>
                </span>
              </button>
            </div>
          </div>
        </div>
      ), document.body) : null;
}
