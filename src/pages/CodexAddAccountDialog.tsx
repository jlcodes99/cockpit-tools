import { isCodexLoginEmail, savedCodexLoginChoices } from "../utils/codexSavedLogin";
import { CodexLoginPicker } from "./CodexLoginPicker";
import { CodexLoginGroups, CodexLoginOtp } from "./CodexLoginDetails";
import { CodexAccountPaste } from "./CodexAccountPaste";
import { CodexEdgeSetup } from "./CodexEdgeSetup";
import { shouldReviewCodexAccountPaste } from "../utils/codexAccountPaste";
import { RelayRouteSelect } from "../components/apiKeyFun/RelayRouteSelect";
import { OpenAIUsageKeyField } from "../components/codex/OpenAIUsageSettingsDialog";
import { isOpenAIOfficialUsageUrl, OPENAI_OFFICIAL_USAGE_BASE_URL } from "../utils/openaiOfficialUsage";
import { createPortal } from "react-dom";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { RefreshCw, Download, X, Globe, KeyRound, Database, Copy, Check, RotateCw, CircleAlert, Info, Star, Eye, EyeOff, FileUp, FileText, ExternalLink, FolderPlus, Monitor, Terminal, ShieldCheck, Search } from "lucide-react";
import { AuthorizationBrowserButton } from "../components/authorization/AuthorizationBrowserButton";
import { ModalErrorMessage } from "../components/ModalErrorMessage";
import { AuthorizationLinkField } from "../components/AuthorizationLinkField";
import { scrollElementIntoView } from "../utils/reducedMotion";
import { MfaQuickCodeSelect } from "../components/MfaQuickCodeSelect";
import { SingleSelectDropdown } from "../components/SingleSelectDropdown";
import { useEscCloseTopmost } from "../hooks/useEscClose";
import { usePlatformRuntimeSupport } from "../hooks/usePlatformRuntimeSupport";
import { useModalScrollLock } from "../hooks/useModalScrollLock";
import "./CodexAccountDialogs.css";
import { CODEX_TEMP_LOGIN_STEPS } from "../services/codexTempLoginService";
import { CODEX_API_PROVIDER_CUSTOM_ID, CODEX_API_PROVIDER_PRESETS, COCKPIT_API_PROVIDER_ID, resolveOllamaLocalPlaceholderKey } from "../utils/codexProviderPresets";
import { canUseCodexOAuthAccountProxy } from "../utils/codexAccountProxy";
import type { CodexAccountsViewProps } from "./CodexAccountsView";
import { filterCodexSavedProviders } from "./codexAccountsControllerModel";

/** 渲染 CodexAccountsOverviewPanel 的 expr:showAddModal && 业务面板。 */
export function CodexAddAccountDialog(props: CodexAccountsViewProps) {
  const {
    addMessage,
    addStatus,
    addTab,
    apiBaseUrlInput,
    apiKeyInput,
    apiKeyInputVisible,
    apiModelCatalogDraft,
    apiModelCatalogError,
    apiModelCatalogFetching,
    apiModelCatalogInput,
    apiModelCatalogSyncAvailable,
    apiProviderPresetId,
    apiSyncModelCatalogToCodex,
    closeCodexAddModal,
    CODEX_TOKEN_BATCH_EXAMPLE,
    CODEX_TOKEN_SESSION_EXAMPLE,
    CODEX_TOKEN_SINGLE_EXAMPLE,
    codexAddTargetGroup,
    deviceAuthError,
    deviceAuthInfo,
    deviceAuthStarting,
    deviceCodeCopied,
    formatCodexManagedApiKeyOptionLabel,
    handleApiBaseUrlInputChange,
    handleApiKeyInputChange,
    handleApiKeyLogin,
    handleCopyDeviceCode,
    handleCopyOauthUrl,
    handleCopyReauthEmail,
    handleFetchApiModelCatalog,
    handleCloseLocalImportInstancePicker,
    handleImportFromFiles,
    handleImportFromLocal,
    handleCancelCodexTempLogin,
    handleOpenCodexSecuritySettings,
    handleOpenAuthorizationBrowser,
    handleOpenOauthIncognitoWindow,
    handleOpenOauthUrl,
    handleOauthProxyToggle,
    handleOauthProxyInputChange,
    handleOauthProxyStart,
    handleOpenProviderLink,
    handlePendingOAuthEmailInputChange,
    handleReleaseOauthPort,
    handleRetryOauthAfterTimeout,
    handleRetryOauthTokenExchange,
    handleSavePendingOAuthAccount,
    handleSelectApiProviderPreset,
    handleSelectLocalImportInstance,
    handleSelectManagedProvider,
    handleSelectManagedProviderApiKey,
    handleStartDeviceAuth,
    handleStartCodexTempLogin,
    handleSubmitOauthCallbackUrl,
    handleSwitchBrowserOAuth,
    handleSyncImportedToApiServiceChange,
    handleTokenImport,
    savePastedAccounts,
    importing,
    isMacOS,
    isOauthTimeoutState,
    oauthRetryAction,
    localImportBusy,
    localImportError,
    localImportInstances,
    managedProviderApiKeyId,
    managedProviderId,
    managedProviders,
    managedProvidersLoading,
    newManagedProviderNameInput,
    oauthCallbackError,
    oauthCallbackInput,
    oauthCallbackSubmitting,
    oauthCompletingRef,
    oauthLoginIdRef,
    oauthSelectedBrowser,
    savedLoginPicker,
    oauthMethod,
    oauthProxyEnabled,
    oauthProxyInput,
    oauthProxyReady,
    oauthProxyFieldError,
    oauthProxyUsesAccountExit,
    oauthProxyExitLabel,
    oauthPortInUse,
    oauthPrepareError,
    oauthUrl,
    oauthUrlCopied,
    OPENAI_OFFICIAL_PRESET_ID,
    openCodexAddModal,
    openPendingOAuthNoteModal,
    pendingOAuthEmailInput,
    pendingOAuthFieldErrors,
    pendingOAuthHasNoteDetails,
    reauthEmailCopied,
    reauthTargetAccount,
    reauthTargetEmail,
    renderAccountNoteButton,
    savingPendingOAuthAccount,
    selectedApiProviderPreset,
    selectedManagedProvider,
    selectedSponsorApiProviderTemplate,
    setApiKeyInputVisible,
    setApiModelCatalogError,
    setApiModelCatalogInput,
    setApiSyncModelCatalogToCodex,
    setNewManagedProviderNameInput,
    setOauthCallbackInput,
    setTokenInput,
    shouldShowPendingOAuthDraftForm,
    showAddModal,
    sponsorApiProviderTemplates,
    syncImportedToApiService,
    t,
    tempLoginRecoverable,
    tempLoginCancelling,
    tempLoginNotice,
    tempLoginPhase,
    tempLoginPhaseMessage,
    tempLoginRunning,
    tokenImportProgress,
    tokenInput,
  } = props;
  const [groupBusy, setGroupBusy] = useState(false);
  const importBusy = importing || groupBusy || savingPendingOAuthAccount;
  const selectedId = savedLoginPicker.selected?.id;
  const selectedOrdinal = useMemo(() => selectedId
    ? savedCodexLoginChoices(props.accounts, props.codexGroups).find(row => row.id === selectedId)?.ordinal
    : undefined, [props.accounts, props.codexGroups, selectedId]);
  const loginBusy = groupBusy || savingPendingOAuthAccount || oauthCallbackSubmitting ||
    oauthSelectedBrowser.opening || deviceAuthStarting || oauthCompletingRef.current ||
    addStatus === "loading" || addStatus === "success" || savedLoginPicker.changing;
  const unavailable = savedLoginPicker.missing || savedLoginPicker.changing;
  const editSelectedLogin = () => {
    const account = savedLoginPicker.account;
    if (loginBusy || unavailable || !account || account.id !== selectedId) return;
    props.openAccountNoteModal(account);
  };
  const showOtherImportMethods = addTab === "import" && !tokenInput.trim() && !props.ungroupedPaste.length;
  // A port conflict and an unconfirmed proxy have their own recovery buttons.
  const canRetryPreparation = !oauthPortInUse && (!oauthProxyEnabled || oauthProxyReady);
  const localPlaceholderKey = resolveOllamaLocalPlaceholderKey(apiBaseUrlInput);
  const hasApiKeyInput = Boolean(apiKeyInput.trim() || localPlaceholderKey);
  const handleAccountRowsPaste = (event: React.ClipboardEvent<HTMLTextAreaElement>) => {
    const field = event.currentTarget;
    // Preserve partial edits. The submit handler also checks the final text.
    if (importing || field.selectionStart !== 0 || field.selectionEnd !== field.value.length) return;
    const input = event.clipboardData.getData("text/plain");
    if (!shouldReviewCodexAccountPaste(input)) return;
    event.preventDefault();
    openCodexAddModal("import");
    setTokenInput(input);
  };
  const [usageApiKeyDraft, setUsageApiKeyDraft] = useState('');

  useEffect(() => { setUsageApiKeyDraft(''); }, [showAddModal, apiKeyInput, apiBaseUrlInput]);
  const [savedProviderSearch, setSavedProviderSearch] = useState("");
  useEffect(() => {
    if (!showAddModal) setSavedProviderSearch("");
  }, [showAddModal]);
  const visibleManagedProviders = filterCodexSavedProviders(managedProviders, savedProviderSearch);
  const officialUsage = isOpenAIOfficialUsageUrl(apiBaseUrlInput.trim() || OPENAI_OFFICIAL_USAGE_BASE_URL);
  const isWindows = usePlatformRuntimeSupport("windows-only");
  const addStatusRef = useRef<HTMLDivElement>(null);
  const oauthCallbackInputRef = useRef<HTMLInputElement>(null);
  const addDialogRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!showAddModal) return;
    const tab = addDialogRef.current?.querySelector(".modal-tabs > .modal-tab.active");
    scrollElementIntoView(tab, { block: "nearest", inline: "nearest", behavior: "auto" });
  }, [showAddModal, addTab]);
  const instancePickerDialogRef = useRef<HTMLDivElement>(null);
  const browserModeDialogRef = useRef<HTMLDivElement>(null);
  const [browserModeDialog, setBrowserModeDialog] = useState<{
    target: "oauth" | "device";
    opening?: "normal" | "incognito";
    error?: string;
  } | null>(null);
  const browserLoginModeTarget = browserModeDialog?.target;
  const openAuthorizationBrowser = async (opening: "normal" | "incognito") => {
    if (!browserModeDialog || browserModeDialog.opening) return;
    const attempt = { target: browserModeDialog.target, opening };
    setBrowserModeDialog(attempt);
    try {
      await handleOpenAuthorizationBrowser(attempt.target, opening === "incognito", oauthSelectedBrowser.browser?.id);
      setBrowserModeDialog((current) => current === attempt ? null : current);
    } catch (error) {
      const message = error instanceof Error ? error.message : t("common.shared.authorizationBrowser.launchFailed");
      setBrowserModeDialog((current) => current === attempt ? { target: attempt.target, error: message } : current);
    }
  };
  useEffect(() => {
    if (
      !showAddModal ||
      addTab !== "oauth" ||
      oauthProxyEnabled ||
      (browserLoginModeTarget === "oauth" && (unavailable || !oauthUrl || isOauthTimeoutState)) ||
      (browserLoginModeTarget === "device" && !deviceAuthInfo?.verificationUrl)
    ) {
      setBrowserModeDialog(null);
    }
  }, [
    showAddModal,
    addTab,
    oauthProxyEnabled,
    browserLoginModeTarget,
    unavailable,
    oauthUrl,
    isOauthTimeoutState,
    deviceAuthInfo?.verificationUrl,
  ]);
  useEffect(() => {
    if (!showAddModal || addStatus !== "error" || !addMessage) return;
    const frame = window.requestAnimationFrame(() => {
      if (addStatusRef.current) scrollElementIntoView(addStatusRef.current, { block: "end" });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [showAddModal, addStatus, addMessage]);
  useEffect(() => {
    if (oauthCallbackError) oauthCallbackInputRef.current?.focus();
  }, [oauthCallbackError]);
  useEffect(() => {
    if (oauthProxyFieldError) {
      document.getElementById("codex-oauth-proxy-url")?.focus();
    }
  }, [oauthProxyFieldError]);
  // 选实例弹框叠加在添加账号弹框之上：只让最上层响应 ESC。
  useEscCloseTopmost(
    Boolean(localImportInstances),
    handleCloseLocalImportInstancePicker, instancePickerDialogRef,
  );
  useEscCloseTopmost(
    Boolean(browserLoginModeTarget),
    () => setBrowserModeDialog(null),
    browserModeDialogRef,
  );
  useModalScrollLock(Boolean(showAddModal));
  // Prevent the shared Escape handler from discarding unprocessed rows mid-write.
  useEscCloseTopmost(showAddModal && (groupBusy || savingPendingOAuthAccount || (addTab === "import" && importing)),
    () => {}, addDialogRef);
  // 官方登录进行中时，ESC 先取消登录再关闭弹框，避免留下无人接管的临时 profile。
  useEscCloseTopmost(tempLoginRunning, () => {
    void handleCancelCodexTempLogin();
    closeCodexAddModal();
  }, addDialogRef);
  const feedback = addStatus !== "idle" && (
    <div ref={addStatusRef} role={addStatus === "error" ? "alert" : "status"} className={`add-status ${addStatus}`}>
      {addStatus === "success" ? (
        <Check size={16} />
      ) : addStatus === "loading" ? (
        <RefreshCw size={16} className="loading-spinner" />
      ) : (
        <CircleAlert size={16} />
      )}
      <span>{addMessage}</span>
      {addTab === "oauth" &&
        addStatus === "error" &&
        !unavailable && oauthRetryAction &&
        oauthLoginIdRef.current && (
          <button
            className="btn btn-sm btn-outline"
            onClick={() =>
              oauthRetryAction === "restart"
                ? void handleRetryOauthAfterTimeout()
                : void handleRetryOauthTokenExchange()
            }
            disabled={oauthCallbackSubmitting}
          >
            {oauthCallbackSubmitting ? (
              <RefreshCw
                size={14}
                className="loading-spinner"
              />
            ) : (
              <RotateCw size={14} />
            )}
            {t(oauthRetryAction === "restart"
              ? "codex.oauth.timeoutRetry"
              : "accounts.oauth.continue")}
          </button>
        )}
    </div>
  );
  return showAddModal &&
            createPortal(
              <>
                <div className="modal-overlay codex-account-dialog-overlay">
                <div
                  className="modal-content codex-add-modal codex-account-add-modal codex-provider-modal codex-account-dialog"
                  ref={addDialogRef}
                  onClick={(e) => e.stopPropagation()}
                >
                  <div className="modal-header">
                    <h2>{t("codex.addModal.title", "添加 Codex 账号")}</h2>
                    <button
                      className="modal-close"
                      onClick={
                        tempLoginRunning
                          ? () => {
                              void handleCancelCodexTempLogin();
                              closeCodexAddModal();
                            }
                          : closeCodexAddModal
                      }
                      disabled={importBusy || tempLoginCancelling}
                      aria-label={t("common.close", "关闭")}
                    >
                      <X />
                    </button>
                  </div>
                  <div data-guide-methods className="modal-tabs">
                    <button
                      className={`modal-tab ${addTab === "tempLogin" ? "active" : ""}`}
                      onClick={() => openCodexAddModal("tempLogin")}
                      disabled={importBusy || tempLoginRunning}
                    >
                      <Monitor size={14} />
                      <span className="modal-tab-label">
                        {t("codex.tempLogin.tab", "官方登录")}
                      </span>
                    </button>
                    <button
                      className={`modal-tab ${addTab === "oauth" ? "active" : ""}`}
                      onClick={() => { if (addTab !== "oauth") openCodexAddModal("oauth"); }}
                      disabled={importBusy || tempLoginRunning}
                    >
                      <Globe size={14} />
                      <span className="modal-tab-label">
                        {t(
                          "common.shared.addModal.oauth",
                          "OAuth Authorization",
                        )}
                      </span>
                    </button>
                    <button
                      className={`modal-tab ${addTab === "token" ? "active" : ""}`}
                      onClick={() => openCodexAddModal("token")}
                      disabled={importBusy || tempLoginRunning}
                    >
                      <FileText size={14} />
                      <span className="modal-tab-label">
                        {t("common.shared.addModal.token", "Token / JSON")}
                      </span>
                    </button>
                    <button
                      className={`modal-tab ${addTab === "apikey" ? "active" : ""}`}
                      onClick={() => openCodexAddModal("apikey")}
                      disabled={importBusy || tempLoginRunning}
                    >
                      <KeyRound size={14} />
                      <span className="modal-tab-label">
                        {t(officialUsage ? "codex.openaiUsage.callKey" : "codex.addModal.token")}
                      </span>
                    </button>
                    <button
                      className={`modal-tab ${addTab === "import" ? "active" : ""}`}
                      onClick={() => { if (addTab !== "import") openCodexAddModal("import"); }}
                      disabled={importBusy || tempLoginRunning}
                    >
                      <Database size={14} />
                      <span className="modal-tab-label">
                        {t("codex.token.importTab", "导入账号")}
                      </span>
                    </button>
                  </div>
                  <div className="modal-body">
                    {codexAddTargetGroup && !reauthTargetAccount && addTab !== "import" && (
                      <div className="codex-add-target-group-hint">
                        <FolderPlus size={14} />
                        <span>
                          {t("common.shared.addAccountTargetGroup", {
                            defaultValue: "将添加到分组：{{group}}",
                            group: codexAddTargetGroup.name,
                          })}
                        </span>
                      </div>
                    )}
                    {addTab === "oauth" && savedLoginPicker.selected && (
                      <div className="codex-pending-oauth-draft codex-selected-login">
                        <div className="codex-login-selection">
                          <div>
                            <span>{t("codex.token.selectedLogin")}</span>
                            <strong dir="ltr">{props.maskAccountText(savedLoginPicker.selected.email)}
                              {selectedOrdinal && ` · #${selectedOrdinal}`}</strong>
                          </div>
                          <button type="button" className="btn btn-secondary btn-sm"
                            disabled={loginBusy} onClick={() => void savedLoginPicker.select(null)}>
                            {t("codex.token.changeSaved")}
                          </button>
                        </div>
                        {savedLoginPicker.missing && (
                          <span className="codex-account-note-field-error" role="alert">{t("codex.token.selectionGone")}</span>
                        )}
                        {savedLoginPicker.account && !unavailable && (
                          <>
                            <div className="codex-login-actions">
                              <button type="button" className="btn btn-secondary btn-sm"
                                disabled={loginBusy} onClick={editSelectedLogin}>
                                <FileText size={14} />
                                {t("codex.token.editSavedLogin")}
                              </button>
                              {savedLoginPicker.account.two_factor_secret && (
                                <CodexLoginOtp key={savedLoginPicker.account.id}
                                  secret={savedLoginPicker.account.two_factor_secret} t={t} />
                              )}
                            </div>
                            <CodexLoginGroups key={savedLoginPicker.account.id} t={t}
                              codexGroups={props.codexGroups} reloadCodexGroups={props.reloadCodexGroups}
                              accountId={savedLoginPicker.account.id} disabled={loginBusy}
                              onBusyChange={setGroupBusy} />
                          </>
                        )}
                      </div>
                    )}
                    {reauthTargetAccount && !savedLoginPicker.selected && (
                      <div className="codex-reauth-target-summary">
                        {reauthTargetEmail && (
                          <div className="oauth-link codex-reauth-email-block">
                            <label>
                              {t(
                                "codex.oauth.reauthEmailLabel",
                                "本次重新授权账号",
                              )}
                            </label>
                            <div className="oauth-url-box">
                              <input
                                type="text"
                                value={props.maskAccountText(reauthTargetEmail)}
                                readOnly
                                aria-label={t(
                                  "codex.oauth.reauthEmailLabel",
                                  "本次重新授权账号",
                                )}
                              />
                              <button
                                type="button"
                                onClick={() => void handleCopyReauthEmail()}
                                title={
                                  reauthEmailCopied
                                    ? t("common.copied", "已复制")
                                    : t("common.copy", "复制")
                                }
                                aria-label={
                                  reauthEmailCopied
                                    ? t("common.copied", "已复制")
                                    : t("common.copy", "复制")
                                }
                              >
                                {reauthEmailCopied ? (
                                  <Check size={16} />
                                ) : (
                                  <Copy size={16} />
                                )}
                              </button>
                            </div>
                            <p className="section-desc">{t("codex.oauth.reauthEmailChangeHint")}</p>
                          </div>
                        )}
                        <div className="codex-reauth-note-summary">
                          {renderAccountNoteButton(reauthTargetAccount)}
                        </div>
                      </div>
                    )}
                    {addTab !== "oauth" && addTab !== "import" && <MfaQuickCodeSelect />}
                    {addTab === "tempLogin" && (
                      <div className="add-section">
                        <p className="section-desc">
                          {t(
                            "codex.tempLogin.desc",
                            "由官方客户端打开浏览器完成登录并处理授权回调。Cockpit 在临时客户端关闭后读取最终凭据并导入。",
                          )}
                        </p>
                        <ol className="codex-temp-login-steps">
                          {CODEX_TEMP_LOGIN_STEPS.map((step, index) => {
                            const currentIndex = tempLoginPhase
                              ? CODEX_TEMP_LOGIN_STEPS.indexOf(tempLoginPhase)
                              : -1;
                            const state =
                              currentIndex < 0
                                ? "idle"
                                : index < currentIndex
                                  ? "done"
                                  : index === currentIndex
                                    ? "active"
                                    : "idle";
                            return (
                              <li
                                key={step}
                                className={`codex-temp-login-step ${state}`}
                              >
                                <span className="codex-temp-login-step-index">
                                  {index + 1}
                                </span>
                                <span className="codex-temp-login-step-label">
                                  {tempLoginPhaseMessage(step)}
                                </span>
                              </li>
                            );
                          })}
                        </ol>
                        {tempLoginRunning && !tempLoginCancelling && (
                          <p className="section-desc codex-temp-login-hint">
                            {t(
                              "codex.tempLogin.waitingHint",
                              "请在官方客户端打开的浏览器中完成登录；检测到完整凭据后会自动关闭临时客户端并导入（最长等待 10 分钟）。",
                            )}
                          </p>
                        )}
                        {tempLoginNotice && (
                          <p className="section-desc codex-temp-login-hint">
                            {tempLoginNotice}
                          </p>
                        )}
                        <button
                          className="btn btn-primary btn-full"
                          onClick={() => void handleStartCodexTempLogin()}
                          disabled={tempLoginRunning || importing}
                        >
                          {tempLoginRunning ? (
                            <RefreshCw size={16} className="loading-spinner" />
                          ) : (
                            <Monitor size={16} />
                          )}
                          {tempLoginRecoverable ? t("codex.tempLogin.retryImport") : t("codex.tempLogin.start", "打开官方客户端并登录")}
                        </button>
                        {tempLoginRecoverable && !tempLoginRunning && (
                          <button className="btn btn-secondary btn-full" onClick={() => void handleStartCodexTempLogin(true)} disabled={importing}>
                            <Monitor size={16} />
                            {t("codex.tempLogin.start", "打开官方客户端并登录")}
                          </button>
                        )}
                        {tempLoginRunning && (
                          <button
                            className="btn btn-secondary btn-full"
                            onClick={() => void handleCancelCodexTempLogin()}
                            disabled={tempLoginCancelling}
                          >
                            {tempLoginCancelling ? (
                              <RefreshCw size={16} className="loading-spinner" />
                            ) : (
                              <X size={16} />
                            )}
                            {t("codex.tempLogin.cancel", "取消登录")}
                          </button>
                        )}
                        <p className="section-desc codex-temp-login-note">
                          {t(
                            "codex.tempLogin.note",
                            "导入成功后清理临时配置与认证条目；导入失败保留凭据供重试。默认实例和多开实例不受影响。",
                          )}
                        </p>
                      </div>
                    )}
                    {addTab === "oauth" && (
                      <div className="add-section">
                        {shouldShowPendingOAuthDraftForm && (
                          <div className="codex-pending-oauth-draft">
                            <div className="oauth-link">
                              <label>
                                {t(
                                  "codex.pendingAuth.emailLabel",
                                  "待授权账号",
                                )}
                              </label>
                              <CodexLoginPicker
                                accounts={props.accounts} codexGroups={props.codexGroups}
                                t={t} maskAccountText={props.maskAccountText}
                                pendingOAuthEmailInput={pendingOAuthEmailInput}
                                handlePendingOAuthEmailInputChange={handlePendingOAuthEmailInputChange}
                                disabled={loginBusy} allowSelection={oauthMethod === "browser"}
                                onSelect={choice => void savedLoginPicker.select(choice)}
                                onPasteRows={text => {
                                  openCodexAddModal("import");
                                  setTokenInput(text);
                                }}
                              />
                              {pendingOAuthFieldErrors.email && (
                                <span className="codex-account-note-field-error">
                                  {pendingOAuthFieldErrors.email}
                                </span>
                              )}
                              {pendingOAuthFieldErrors.twoFactorSecret && (
                                <span className="codex-account-note-field-error">
                                  {pendingOAuthFieldErrors.twoFactorSecret}
                                </span>
                              )}
                            </div>
                            <div className="codex-login-actions">
                              {!pendingOAuthHasNoteDetails && !pendingOAuthEmailInput.trim() && (
                                <button type="button" className="btn btn-secondary btn-sm codex-login-paste"
                                  disabled={loginBusy} onClick={() => openCodexAddModal("import")}>
                                  <FileUp size={14} />{t("codex.token.pasteShortcut")}
                                </button>
                              )}
                              <button
                                type="button"
                                className={`codex-account-note-chip ${pendingOAuthHasNoteDetails ? "has-note" : "empty-note"}`}
                                onClick={openPendingOAuthNoteModal}
                                disabled={loginBusy}
                              >
                                <FileText size={12} />
                                <span>
                                  {pendingOAuthHasNoteDetails
                                    ? t("codex.accountNote.short", "账号备注")
                                    : t("codex.accountNote.addShort", "加备注")}
                                </span>
                              </button>
                              {pendingOAuthHasNoteDetails && pendingOAuthFieldErrors.email && (
                                <button type="button" className="btn btn-secondary btn-sm"
                                  disabled={loginBusy} onClick={savedLoginPicker.clearDraftDetails}>
                                  {t("codex.pendingAuth.clearDraftDetails")}
                                </button>
                              )}
                            </div>
                            {(pendingOAuthEmailInput.trim() || pendingOAuthHasNoteDetails) && <button
                              type="button"
                              className="btn btn-secondary btn-full"
                              onClick={() =>
                                void handleSavePendingOAuthAccount()
                              }
                              disabled={
                                loginBusy ||
                                Boolean(pendingOAuthFieldErrors.email) ||
                                !isCodexLoginEmail(pendingOAuthEmailInput)
                              }
                            >
                              {savingPendingOAuthAccount ? (
                                <RefreshCw
                                  size={16}
                                  className="loading-spinner"
                                />
                              ) : (
                                <FileText size={16} />
                              )}
                              {t(
                                "codex.pendingAuth.saveDraft",
                                "保存待授权卡片",
                              )}
                            </button>}
                          </div>
                        )}
                        {savedLoginPicker.changing && <div className="oauth-loading" role="status">
                          <RefreshCw size={18} className="loading-spinner" />{t("codex.oauth.preparing")}
                        </div>}
                        {!unavailable && <>
                        <p className="section-desc">
                          {t(
                            "codex.oauth.desc",
                            "通过 OpenAI 官方 OAuth 授权您的 Codex 账号。",
                          )}
                        </p>
                        {/* 重新授权已有账号时，只有后端确认了实际出口或出现错误才显示代理区，
                            避免在没有生效出口时闪出一个用不上的开关。 */}
                        {(!reauthTargetAccount ||
                          (!isMacOS &&
                            (Boolean(oauthProxyExitLabel) ||
                              Boolean(oauthPrepareError) ||
                              (oauthProxyEnabled && !oauthProxyUsesAccountExit)))) && (
                          <div className="codex-oauth-proxy-setup">
                            <label className="codex-import-api-service-toggle">
                              <span className="codex-import-api-service-toggle-copy">
                                <strong>{t("codex.oauthProxy.toggle")}</strong>
                                <small>
                                  {reauthTargetAccount
                                    ? t("codex.oauthProxy.hint")
                                    : t(isMacOS ? "codex.oauthProxy.macUnavailable" : "codex.oauthProxy.hint")}
                                </small>
                              </span>
                              <input
                                type="checkbox"
                                checked={oauthProxyEnabled}
                                disabled={isMacOS || deviceAuthStarting || oauthCompletingRef.current}
                                onChange={(event) => void handleOauthProxyToggle(event.target.checked)}
                              />
                              <span className="codex-import-api-service-switch" />
                            </label>
                            {oauthProxyEnabled && (
                              <>
                                {oauthProxyExitLabel && oauthProxyUsesAccountExit && (
                                  <p className="section-desc">
                                    {t("codex.oauthProxy.reauthExit", { name: oauthProxyExitLabel })}
                                  </p>
                                )}
                                <div className="codex-oauth-proxy-field">
                                  <label htmlFor="codex-oauth-proxy-url">{t("codex.oauthProxy.urlLabel")}</label>
                                  <input
                                    id="codex-oauth-proxy-url"
                                    className={oauthProxyFieldError ? "input-error" : ""}
                                    type="password"
                                    autoComplete="off"
                                    spellCheck={false}
                                    value={oauthProxyInput}
                                    onChange={(event) => handleOauthProxyInputChange(event.target.value)}
                                    placeholder={t("codex.oauthProxy.urlPlaceholder")}
                                    aria-invalid={Boolean(oauthProxyFieldError)}
                                    aria-describedby={oauthProxyFieldError ? "codex-oauth-proxy-error" : undefined}
                                  />
                                  {oauthProxyFieldError && <span id="codex-oauth-proxy-error" className="field-error">{oauthProxyFieldError}</span>}
                                  <button
                                    type="button"
                                    className="btn btn-secondary"
                                    onClick={handleOauthProxyStart}
                                    disabled={oauthProxyReady || oauthCompletingRef.current}
                                  >
                                    {t(oauthProxyReady ? "codex.oauthProxy.active" : "codex.oauthProxy.start")}
                                  </button>
                                </div>
                              </>
                            )}
                          </div>
                        )}
                        {/* macOS 当前构建不支持内置授权窗口代理：如实说明，不让重新授权看起来已走该出口。 */}
                        {reauthTargetAccount &&
                          isMacOS &&
                          canUseCodexOAuthAccountProxy(reauthTargetAccount) && (
                            <p className="section-desc">
                              {t("codex.oauthProxy.macUnavailable")}
                            </p>
                          )}
                        {!savedLoginPicker.selected && <div
                          className="codex-oauth-method-switch"
                          role="tablist"
                        >
                          <button
                            type="button"
                            className={
                              oauthMethod === "browser" ? "active" : ""
                            }
                            onClick={() => void handleSwitchBrowserOAuth()}
                            role="tab"
                            aria-selected={oauthMethod === "browser"}
                          >
                            <Globe size={15} />
                            <span>
                              {t(
                                "common.shared.oauth.browserAuth",
                                "浏览器授权",
                              )}
                            </span>
                          </button>
                          <button
                            type="button"
                            className={oauthMethod === "device" ? "active" : ""}
                            onClick={() => void handleStartDeviceAuth()}
                            disabled={
                              deviceAuthStarting || oauthCompletingRef.current || oauthProxyEnabled || Boolean(savedLoginPicker.selected)
                            }
                            role="tab"
                            aria-selected={oauthMethod === "device"}
                          >
                            {deviceAuthStarting ? (
                              <RefreshCw
                                size={15}
                                className="loading-spinner"
                              />
                            ) : (
                              <Terminal size={15} />
                            )}
                            <span>
                              {t("common.shared.oauth.deviceAuth", "设备授权")}
                            </span>
                          </button>
                        </div>}
                        {oauthMethod === "device" && (
                          <div className="codex-device-auth-notice">
                            <Info size={15} />
                            <span>
                              {t(
                                "common.shared.oauth.deviceAuthPrerequisite",
                                "如果提示未启用设备代码授权，请先在 ChatGPT 安全设置中为 Codex 开启设备代码授权。",
                              )}
                            </span>
                            <button
                              type="button"
                              onClick={() =>
                                void handleOpenCodexSecuritySettings()
                              }
                            >
                              {t(
                                "common.shared.oauth.openSecuritySettings",
                                "打开设置",
                              )}
                            </button>
                          </div>
                        )}
                        {deviceAuthError && addStatus !== "error" && (
                          <div className="add-status error">
                            <CircleAlert size={16} />
                            <span>{deviceAuthError}</span>
                          </div>
                        )}
                        {deviceAuthInfo && (
                          <div className="oauth-link codex-device-auth-panel">
                            <div className="codex-device-auth-header">
                              <div>
                                <strong>
                                  {t(
                                    "common.shared.oauth.deviceAuth",
                                    "设备授权",
                                  )}
                                </strong>
                                <span>
                                  {t(
                                    "common.shared.oauth.deviceAuthWaiting",
                                    "请完成以下步骤，完成后会自动继续",
                                  )}
                                </span>
                              </div>
                              <span className="codex-device-auth-status">
                                {t("common.shared.oauth.waiting", "等待授权")}
                              </span>
                            </div>
                            <AuthorizationLinkField
                              key={deviceAuthInfo.loginId}
                              url={deviceAuthInfo.verificationUrl}
                            />
                            <label>
                              {t(
                                "common.shared.oauth.deviceCode",
                                "设备验证码",
                              )}
                            </label>
                            <div className="oauth-url-box codex-device-user-code">
                              <input
                                type="text"
                                value={deviceAuthInfo.userCode}
                                readOnly
                              />
                              <button
                                type="button"
                                onClick={() => void handleCopyDeviceCode()}
                                title={
                                  deviceCodeCopied
                                    ? t("common.copied", "已复制")
                                    : t("common.copy", "复制")
                                }
                                aria-label={
                                  deviceCodeCopied
                                    ? t("common.copied", "已复制")
                                    : t("common.copy", "复制")
                                }
                              >
                                {deviceCodeCopied ? (
                                  <Check size={16} />
                                ) : (
                                  <Copy size={16} />
                                )}
                              </button>
                            </div>
                            <button
                              type="button"
                              className="btn btn-primary btn-full"
                              onClick={() => setBrowserModeDialog({ target: "device" })}
                            >
                              <ExternalLink size={16} />
                              {t(
                                "common.shared.oauth.openBrowser",
                                "打开授权页面",
                              )}
                            </button>
                            <p className="codex-device-auth-footnote">
                              {t(
                                "common.shared.oauth.deviceAuthFootnote",
                                "设备授权不占用本地 1455 回调端口。",
                              )}
                            </p>
                          </div>
                        )}
                        {oauthMethod === "browser" &&
                          (deviceAuthInfo ||
                          deviceAuthStarting ||
                          deviceAuthError ||
                          oauthRetryAction === "restart" ? null : oauthPrepareError ? (
                            <div className="add-status error">
                              <CircleAlert size={16} />
                              <span>{oauthPrepareError}</span>
                              {!oauthProxyEnabled && !savedLoginPicker.selected && (
                                <button
                                  type="button"
                                  className="btn btn-sm btn-outline"
                                  disabled={oauthCompletingRef.current}
                                  onClick={() => void handleStartDeviceAuth()}
                                >
                                  {t("common.shared.oauth.deviceAuth", "设备授权")}
                                </button>
                              )}
                              {oauthPortInUse && (
                                <button
                                  className="btn btn-sm btn-outline"
                                  onClick={handleReleaseOauthPort}
                                >
                                  {t(
                                    "codex.oauth.portInUseAction",
                                    "Close port and retry",
                                  )}
                                </button>
                              )}
                              {canRetryPreparation && (
                                <button
                                  type="button"
                                  className="btn btn-sm btn-outline"
                                  disabled={loginBusy}
                                  onClick={handleRetryOauthAfterTimeout}
                                >
                                  {t(
                                    "codex.oauth.timeoutRetry",
                                    "刷新授权链接",
                                  )}
                                </button>
                              )}
                            </div>
                          ) : oauthUrl ? (
                            <div className="oauth-url-section">
                              {isOauthTimeoutState || oauthProxyEnabled ? (
                                <button
                                  type="button"
                                  className="btn btn-primary btn-full"
                                  onClick={isOauthTimeoutState ? handleRetryOauthAfterTimeout : handleOpenOauthUrl}
                                  disabled={loginBusy}
                                >
                                  {isOauthTimeoutState ? <RefreshCw size={16} /> : <Globe size={16} />}
                                  {isOauthTimeoutState
                                    ? t("codex.oauth.timeoutRetry", "刷新授权链接")
                                    : t("codex.oauthProxy.openWindow")}
                                </button>
                              ) : (
                                <AuthorizationBrowserButton
                                  label={t("common.shared.oauth.openBrowser")}
                                  busy={loginBusy}
                                  browser={oauthSelectedBrowser.browser}
                                  remember={oauthSelectedBrowser.remember}
                                  onSelect={oauthSelectedBrowser.select}
                                  onRemember={oauthSelectedBrowser.setRemember}
                                  onOpenAuthorization={() => void oauthSelectedBrowser.open(oauthSelectedBrowser.browser?.id ?? null)}
                                />
                              )}
                              {oauthSelectedBrowser.error && !oauthProxyEnabled &&
                                <p className="authorization-browser-error" role="alert">{oauthSelectedBrowser.error}</p>}
                              {!isOauthTimeoutState && (isMacOS || reauthTargetAccount) && !oauthProxyEnabled && (
                                <button
                                  type="button"
                                  className="btn btn-secondary btn-full"
                                  disabled={loginBusy}
                                  onClick={() => void handleOpenOauthIncognitoWindow()}
                                >
                                  <ShieldCheck size={16} />
                                  {t(reauthTargetAccount ? "codex.token.openInCockpit" : "common.shared.oauth.incognitoWindow")}
                                </button>
                              )}
                              {!isOauthTimeoutState && !isMacOS && !oauthProxyEnabled && (
                                <button
                                  type="button"
                                  className="btn btn-secondary btn-full"
                                  disabled={loginBusy}
                                  onClick={() => {
                                    void handleOpenAuthorizationBrowser("oauth", true, oauthSelectedBrowser.browser?.id).catch((error: unknown) => {
                                      setBrowserModeDialog({
                                        target: "oauth",
                                        error: error instanceof Error ? error.message : t("common.shared.authorizationBrowser.launchFailed"),
                                      });
                                    });
                                  }}
                                >
                                  <ShieldCheck size={16} />
                                  {isWindows && oauthSelectedBrowser.browser?.id === "edge"
                                    ? "Microsoft Edge InPrivate"
                                    : t(reauthTargetAccount ? "codex.token.externalPrivate" : "common.shared.oauth.incognitoWindow")}
                                </button>
                              )}
                              {!isOauthTimeoutState && isWindows && reauthTargetAccount && (
                                <p className="section-desc">{t("codex.token.loginMenu")}</p>
                              )}
                              <details key={selectedId || "manual"} className="codex-login-secondary"
                                open={!savedLoginPicker.selected || Boolean(oauthCallbackError)}>
                                <summary>
                                  {!oauthProxyEnabled && <>{t("accounts.oauth.linkLabel")} · </>}
                                  {t("common.shared.oauth.manualCallbackLabel")}
                                </summary>
                                {!oauthProxyEnabled && <div className="oauth-link">
                                  <div className="oauth-url-box">
                                    <input type="text" value={oauthUrl} readOnly
                                      aria-label={t("accounts.oauth.linkLabel")} />
                                    <button type="button" onClick={handleCopyOauthUrl}
                                      aria-label={t(oauthUrlCopied ? "common.copied" : "common.copy")}>
                                      {oauthUrlCopied ? <Check size={16} /> : <Copy size={16} />}
                                    </button>
                                  </div>
                                </div>}
                                <div className="oauth-link">
                                  <label>
                                    {t(
                                      "common.shared.oauth.manualCallbackLabel",
                                      "手动输入回调地址",
                                    )}
                                  </label>
                                  <div className="oauth-url-box oauth-manual-input">
                                    <input
                                      type="text"
                                      value={oauthCallbackInput}
                                      ref={oauthCallbackInputRef}
                                      aria-label={t("common.shared.oauth.manualCallbackLabel")}
                                      aria-invalid={Boolean(oauthCallbackError)}
                                      aria-describedby={oauthCallbackError ? "codex-oauth-callback-error" : undefined}
                                      onChange={(e) =>
                                        setOauthCallbackInput(e.target.value)
                                      }
                                      placeholder={t(
                                        "common.shared.oauth.manualCallbackPlaceholder",
                                        "粘贴完整回调地址，例如：http://localhost:1455/auth/callback?code=...&state=...",
                                      )}
                                    />
                                    <button
                                      className="oauth-copy-button"
                                      onClick={() =>
                                        void handleSubmitOauthCallbackUrl()
                                      }
                                      disabled={
                                        oauthCallbackSubmitting ||
                                        !oauthCallbackInput.trim()
                                      }
                                    >
                                      {oauthCallbackSubmitting ? (
                                        <RefreshCw
                                          size={16}
                                          className="loading-spinner"
                                        />
                                      ) : (
                                        <Check size={16} />
                                      )}
                                      <span className="oauth-copy-button-label">
                                        {t(
                                          "accounts.oauth.continue",
                                          "我已授权，继续",
                                        )}
                                      </span>
                                    </button>
                                  </div>
                                </div>
                                {oauthCallbackError && (
                                  <div id="codex-oauth-callback-error" className="add-status error">
                                    <CircleAlert size={16} />
                                    <span>{oauthCallbackError}</span>
                                  </div>
                                )}
                              </details>
                              {isOauthTimeoutState && (
                                <div className="add-status error">
                                  <CircleAlert size={16} />
                                  <span>
                                    {t(
                                      "codex.oauth.timeout",
                                      '授权超时，请点击"刷新授权链接"后重试。',
                                    )}
                                  </span>
                                </div>
                              )}
                              <div className="codex-oauth-auto-update-note">
                                <Info size={14} />
                                {t(
                                  "common.shared.oauth.hint",
                                  "授权完成后，此窗口会自动更新",
                                )}
                              </div>
                            </div>
                          ) : oauthProxyEnabled && !oauthProxyReady ? null : (
                            <div className="oauth-loading">
                              <RefreshCw
                                size={24}
                                className="loading-spinner"
                              />
                              <span>
                                {t(
                                  "codex.oauth.preparing",
                                  "正在准备授权链接...",
                                )}
                              </span>
                            </div>
                          ))}
                        {oauthMethod === "browser" && isWindows && !oauthProxyEnabled &&
                          (oauthSelectedBrowser.needsEdgeSetup || !oauthSelectedBrowser.browser || oauthSelectedBrowser.browser.id === "edge") && (
                            <CodexEdgeSetup t={t} disabled={loginBusy} missed={oauthSelectedBrowser.needsEdgeSetup} />
                        )}
                        </>}
                      </div>
                    )}
                    {addTab === "apikey" && (
                      <div className="add-section">
                        <div className="oauth-link">
                          <label>
                            {t(
                              "codex.modelProviders.selectSavedProvider",
                              "已保存供应商",
                            )}
                          </label>
                          {managedProvidersLoading ? (
                            <div className="section-desc">
                              {t("common.loading", "加载中...")}
                            </div>
                          ) : managedProviders.length === 0 ? (
                            <div className="section-desc">
                              {t(
                                "codex.modelProviders.noSavedProviders",
                                "暂无已保存供应商，可直接填写后自动保存。",
                              )}
                            </div>
                          ) : (
                            <>
                              <div className="search-box codex-saved-provider-search">
                                <Search size={16} className="search-icon" aria-hidden="true" />
                                <input
                                  type="text"
                                  value={savedProviderSearch}
                                  onChange={(event) => setSavedProviderSearch(event.target.value)}
                                  placeholder={t("codex.modelProviders.searchSavedProviders")}
                                  aria-label={t("codex.modelProviders.searchSavedProviders")}
                                />
                              </div>
                              {visibleManagedProviders.length > 0 ? (
                                <div className="api-provider-chip-list">
                                  {visibleManagedProviders.map((provider) => (
                                    <button
                                      key={provider.id}
                                      className={`api-provider-chip ${managedProviderId === provider.id ? "active" : ""}`}
                                      onClick={() => handleSelectManagedProvider(provider.id)}
                                      type="button"
                                    >
                                      <span>{provider.name}</span>
                                    </button>
                                  ))}
                                </div>
                              ) : (
                                <div className="section-desc" role="status">
                                  {t("codex.modelProviders.noMatchingSavedProviders")}
                                </div>
                              )}
                            </>
                          )}
                        </div>
                        {selectedManagedProvider &&
                          selectedManagedProvider.apiKeys.length > 0 && (
                            <div className="oauth-link">
                              <label>
                                {t(
                                  "codex.modelProviders.selectSavedApiKey",
                                  "已保存 API Key",
                                )}
                              </label>
                              <SingleSelectDropdown
                                className="codex-managed-api-key-select"
                                value={managedProviderApiKeyId}
                                search={{
                                  label: t("codex.modelProviders.existingApiKeysSearch"),
                                  emptyLabel: t("common.shared.noMatch.desc"),
                                }}
                                options={[
                                  {
                                    value: "",
                                    label: t(
                                      "codex.modelProviders.manualApiKeyOption",
                                      "手动输入新 Key",
                                    ),
                                  },
                                  ...selectedManagedProvider.apiKeys.map(
                                    (item) => ({
                                      value: item.id,
                                      label:
                                        formatCodexManagedApiKeyOptionLabel(
                                          item,
                                          t(
                                            "codex.modelProviders.unnamedKey",
                                            "未命名 Key",
                                          ),
                                        ),
                                    }),
                                  ),
                                ]}
                                onChange={handleSelectManagedProviderApiKey}
                                placeholder={t(
                                  "codex.modelProviders.selectSavedApiKeyPlaceholder",
                                  "选择 API Key",
                                )}
                                ariaLabel={t(
                                  "codex.modelProviders.selectSavedApiKey",
                                  "已保存 API Key",
                                )}
                              />
                              {selectedManagedProvider.apiKeys.length > 1 && (
                                <p className="api-provider-hint">
                                  {t(
                                    "codex.modelProviders.selectSavedApiKeyHint",
                                    "该供应商有多个 API Key，可在此切换选择。",
                                  )}
                                </p>
                              )}
                            </div>
                          )}
                        <div className="oauth-link">
                          <label>
                            {t("codex.api.provider.label", "供应商")}
                          </label>
                          <div className="api-provider-chip-list">
                            <button
                              className={`api-provider-chip ${apiProviderPresetId === CODEX_API_PROVIDER_CUSTOM_ID ? "active" : ""}`}
                              onClick={() =>
                                handleSelectApiProviderPreset(
                                  CODEX_API_PROVIDER_CUSTOM_ID,
                                )
                              }
                              type="button"
                            >
                              <span>
                                {t("codex.api.provider.custom", "自定义")}
                              </span>
                            </button>
                            {sponsorApiProviderTemplates.map((template) => (
                              <button
                                key={template.id}
                                className={`api-provider-chip sponsor ${apiProviderPresetId === template.id ? "active" : ""}`}
                                onClick={() =>
                                  handleSelectApiProviderPreset(template.id)
                                }
                                type="button"
                              >
                                <span>{template.name}</span>
                                <Star
                                  size={12}
                                  className="api-provider-chip-badge"
                                />
                              </button>
                            ))}
                            {CODEX_API_PROVIDER_PRESETS.map((preset) => (
                              <button
                                key={preset.id}
                                className={`api-provider-chip ${apiProviderPresetId === preset.id ? "active" : ""}`}
                                onClick={() =>
                                  handleSelectApiProviderPreset(preset.id)
                                }
                                type="button"
                              >
                                <span>
                                  {t(
                                    `codex.api.providers.${preset.id}.name`,
                                    preset.name,
                                  )}
                                </span>
                                {preset.isPartner && (
                                  <Star
                                    size={12}
                                    className="api-provider-chip-badge"
                                  />
                                )}
                              </button>
                            ))}
                          </div>
                        </div>
                        {selectedSponsorApiProviderTemplate && (
                          <div className="api-provider-hint-block sponsor">
                            <p className="api-provider-hint">
                              {t(
                                "codex.modelProviders.sponsorHint",
                                "已按专属中转站配置自动填写兼容服务地址。输入 API Key 后，卡片会自动查询余额和用量。",
                              )}
                            </p>
                            <div className="api-provider-links">
                              {selectedSponsorApiProviderTemplate.website && (
                                <button
                                  className="btn btn-secondary"
                                  onClick={() =>
                                    void handleOpenProviderLink(
                                      selectedSponsorApiProviderTemplate.website,
                                    )
                                  }
                                >
                                  <ExternalLink size={14} />
                                  {t("codex.api.provider.website", "官网")}
                                </button>
                              )}
                              {selectedSponsorApiProviderTemplate.apiKeyUrl && (
                                <button
                                  className="btn btn-secondary"
                                  onClick={() =>
                                    void handleOpenProviderLink(
                                      selectedSponsorApiProviderTemplate.apiKeyUrl,
                                    )
                                  }
                                >
                                  <KeyRound size={14} />
                                  {t(
                                    "codex.api.provider.apiKeyPage",
                                    "API Key 页面",
                                  )}
                                </button>
                              )}
                            </div>
                          </div>
                        )}
                        {selectedApiProviderPreset &&
                          selectedApiProviderPreset.baseUrls.length > 1 && (
                            <div className="oauth-link">
                              <label>
                                {t("codex.api.provider.endpoint", "供应商端点")}
                              </label>
                              <div className="api-provider-endpoint-list">
                                {selectedApiProviderPreset.baseUrls.map(
                                  (baseUrl) => (
                                    <button
                                      key={baseUrl}
                                      className={`api-provider-endpoint-chip ${apiBaseUrlInput === baseUrl ? "active" : ""}`}
                                      onClick={() =>
                                        handleApiBaseUrlInputChange(baseUrl)
                                      }
                                      type="button"
                                    >
                                      {baseUrl}
                                    </button>
                                  ),
                                )}
                              </div>
                            </div>
                          )}
                        {selectedApiProviderPreset && (
                          <div className="api-provider-hint-block">
                            <p className="api-provider-hint">
                              {t(
                                "codex.api.provider.hint",
                                "已自动填写兼容 Base URL，可继续手动调整。",
                              )}
                            </p>
                            <div className="api-provider-links">
                              {selectedApiProviderPreset.website && (
                                <button
                                  className="btn btn-secondary"
                                  onClick={() =>
                                    void handleOpenProviderLink(
                                      selectedApiProviderPreset.website || "",
                                    )
                                  }
                                >
                                  <ExternalLink size={14} />
                                  {t("codex.api.provider.website", "官网")}
                                </button>
                              )}
                              {selectedApiProviderPreset.apiKeyUrl && (
                                <button
                                  className="btn btn-secondary"
                                  onClick={() =>
                                    void handleOpenProviderLink(
                                      selectedApiProviderPreset.apiKeyUrl || "",
                                    )
                                  }
                                >
                                  <KeyRound size={14} />
                                  {selectedApiProviderPreset.id ===
                                  COCKPIT_API_PROVIDER_ID
                                    ? t(
                                        "codex.api.provider.getApiKey",
                                        "获取秘钥",
                                      )
                                    : t(
                                        "codex.api.provider.apiKeyPage",
                                        "API Key 页面",
                                      )}
                                </button>
                              )}
                            </div>
                          </div>
                        )}
                        <div className="oauth-link">
                          <label>{t(officialUsage ? "codex.openaiUsage.callKey" : "codex.addModal.token")}</label>
                          <div className="oauth-url-box oauth-manual-input codex-secret-input">
                            <input
                              type={apiKeyInputVisible ? "text" : "password"}
                              value={apiKeyInput}
                              placeholder={localPlaceholderKey}
                              onChange={(e) =>
                                handleApiKeyInputChange(e.target.value)
                              }
                              autoComplete="off"
                              spellCheck={false}
                            />
                            <button
                              type="button"
                              className="codex-secret-toggle-btn"
                              onClick={() =>
                                setApiKeyInputVisible((visible) => !visible)
                              }
                              title={
                                apiKeyInputVisible
                                  ? t("codex.api.hideApiKey", "隐藏 API Key")
                                  : t("codex.api.showApiKey", "显示 API Key")
                              }
                              aria-label={
                                apiKeyInputVisible
                                  ? t("codex.api.hideApiKey", "隐藏 API Key")
                                  : t("codex.api.showApiKey", "显示 API Key")
                              }
                            >
                              {apiKeyInputVisible ? (
                                <EyeOff size={16} />
                              ) : (
                                <Eye size={16} />
                              )}
                            </button>
                          </div>
                        </div>
                        <div className="oauth-link">
                          <label>{t("codex.api.baseUrl", "Base URL")}</label>
                          <div className="ak-route-field oauth-url-box oauth-manual-input">
                            <input
                              type="text"
                              value={apiBaseUrlInput}
                              onChange={(e) =>
                                handleApiBaseUrlInputChange(e.target.value)
                              }
                              placeholder={t(
                                "codex.api.baseUrlPlaceholder",
                                "不填写则是官方默认",
                              )}
                            />
                            <RelayRouteSelect value={apiBaseUrlInput} partner={apiProviderPresetId === "relay:apikey-fun"} onChange={handleApiBaseUrlInputChange} />
                          </div>
                        </div>
                        {apiProviderPresetId !== COCKPIT_API_PROVIDER_ID && (
                          <div className="oauth-link">
                            <label>
                              {t(
                                "codex.modelProviders.newProviderName",
                                "供应商名称（自动保存时使用，可选）",
                              )}
                            </label>
                            <div className="oauth-url-box oauth-manual-input">
                              <input
                                type="text"
                                value={newManagedProviderNameInput}
                                onChange={(e) =>
                                  setNewManagedProviderNameInput(e.target.value)
                                }
                                placeholder={t(
                                  "codex.modelProviders.newProviderNamePlaceholder",
                                  "不填则按域名自动生成",
                                )}
                              />
                            </div>
                          </div>
                        )}
                        {officialUsage && <details className="openai-usage-optional">
                          <summary>{t('codex.openaiUsage.optional')}</summary>
                          <OpenAIUsageKeyField value={usageApiKeyDraft} onChange={setUsageApiKeyDraft} disabled={addStatus === 'loading'} t={t} />
                        </details>}
                        {apiProviderPresetId !== OPENAI_OFFICIAL_PRESET_ID && (
                          <>
                            <div className="api-model-catalog-panel">
                              <div className="api-model-catalog-header">
                                <label htmlFor="codex-api-model-catalog-add">
                                  {t(
                                    "codex.api.modelCatalog.label",
                                    "模型列表",
                                  )}
                                </label>
                                <span className="api-model-catalog-count">
                                  {t("codex.api.modelCatalog.count", {
                                    defaultValue: "{{count}} 个模型",
                                    count: apiModelCatalogDraft.length,
                                  })}
                                </span>
                              </div>
                              <textarea
                                id="codex-api-model-catalog-add"
                                className="form-input api-model-catalog-input"
                                rows={6}
                                value={apiModelCatalogInput}
                                onChange={(event) => {
                                  setApiModelCatalogInput(event.target.value);
                                  setApiModelCatalogError(null);
                                }}
                                placeholder={t(
                                  "codex.api.modelCatalog.placeholder",
                                  "每行填写一个模型 ID，也可以使用逗号分隔。",
                                )}
                                disabled={addStatus === "loading"}
                                aria-describedby="codex-api-model-catalog-add-hint"
                              />
                              <div className="api-model-catalog-toolbar">
                                <p
                                  id="codex-api-model-catalog-add-hint"
                                  className="api-model-catalog-hint"
                                >
                                  {t(
                                    "codex.api.modelCatalog.editHint",
                                    "上游结果仅填入当前草稿，可在保存前删除、补充或调整模型。",
                                  )}
                                </p>
                                <button
                                  type="button"
                                  className="btn btn-secondary api-model-catalog-fetch"
                                  onClick={() =>
                                    void handleFetchApiModelCatalog()
                                  }
                                  disabled={
                                    apiModelCatalogFetching ||
                                    addStatus === "loading" ||
                                    !hasApiKeyInput
                                  }
                                >
                                  <RefreshCw
                                    size={14}
                                    className={
                                      apiModelCatalogFetching
                                        ? "loading-spinner"
                                        : undefined
                                    }
                                  />
                                  {apiModelCatalogFetching
                                    ? t(
                                        "codex.api.modelCatalog.fetching",
                                        "获取中...",
                                      )
                                    : t(
                                        "codex.api.modelCatalog.fetch",
                                        "从上游获取",
                                      )}
                                </button>
                              </div>
                              {apiModelCatalogError && (
                                <div className="add-status error api-model-catalog-error">
                                  <CircleAlert size={16} />
                                  <span>{apiModelCatalogError}</span>
                                </div>
                              )}
                            </div>
                            {apiModelCatalogSyncAvailable && (
                              <label className="codex-import-api-service-toggle api-model-catalog-sync-toggle">
                                <span className="codex-import-api-service-toggle-copy">
                                  <strong>
                                    {t(
                                      "codex.api.modelCatalog.syncToggle",
                                      "同步供应商模型到 Codex",
                                    )}
                                  </strong>
                                  <small>
                                    {t(
                                      "codex.api.modelCatalog.syncDescription",
                                      "在 Cockpit 中用此账号启动 Codex 时应用此模型列表。已有自定义目录时优先使用该目录。",
                                    )}
                                  </small>
                                </span>
                                <input
                                  type="checkbox"
                                  checked={apiSyncModelCatalogToCodex}
                                  disabled={addStatus === "loading"}
                                  onChange={(event) => {
                                    setApiSyncModelCatalogToCodex(
                                      event.target.checked,
                                    );
                                    setApiModelCatalogError(null);
                                  }}
                                />
                                <span className="codex-import-api-service-switch" />
                              </label>
                            )}
                          </>
                        )}
                      </div>
                    )}
                    {addTab === "token" && (
                      <div className="add-section">
                        <p className="section-desc">
                          {t(
                            "codex.token.desc",
                            "粘贴 auth.json、账号 JSON、Sub2API JSON、accessToken、个人访问令牌 at-… 或 refresh_token。",
                          )}
                        </p>
                        <details className="token-format-collapse">
                          <summary className="token-format-collapse-summary">
                            {t(
                              "codex.token.formatSummary",
                              "必填字段与示例（点击展开）",
                            )}
                          </summary>
                          <div className="token-format">
                            <p className="token-format-required">
                              {t(
                                "codex.token.formatRequired",
                                "支持 session JSON、完整 tokens（id_token + access_token）、Sub2API 导出 JSON、仅 accessToken、个人访问令牌 at-… / personal_access_token，或仅 refresh_token。仅 refresh_token 会先联网换取完整凭据；无 refresh 的 at-… 按 personal_access_token 形态落盘。",
                              )}
                            </p>
                            <div className="token-format-group">
                              <div className="token-format-label">
                                {t(
                                  "codex.token.formatSingleLabel",
                                  "完整 tokens 示例",
                                )}
                              </div>
                              <pre className="token-format-code">
                                {CODEX_TOKEN_SINGLE_EXAMPLE}
                              </pre>
                            </div>
                            <div className="token-format-group">
                              <div className="token-format-label">
                                {t(
                                  "codex.token.formatRefreshOnlyLabel",
                                  "session / accessToken / at- / refresh_token 示例",
                                )}
                              </div>
                              <pre className="token-format-code">
                                {CODEX_TOKEN_SESSION_EXAMPLE}
                              </pre>
                            </div>
                            <div className="token-format-group">
                              <div className="token-format-label">
                                {t("codex.token.formatBatchLabel", "批量示例")}
                              </div>
                              <pre className="token-format-code">
                                {CODEX_TOKEN_BATCH_EXAMPLE}
                              </pre>
                            </div>
                          </div>
                        </details>
                        <textarea
                          className="token-input"
                          value={tokenInput}
                          onPaste={handleAccountRowsPaste}
                          onChange={(e) => setTokenInput(e.target.value)}
                          disabled={importing}
                          placeholder={t(
                            "codex.token.placeholder",
                            '示例：session JSON、accessToken、at-… 个人访问令牌、Sub2API JSON，或 {"personal_access_token":"at-..."}',
                          )}
                        />
                        <label className="codex-import-api-service-toggle">
                          <span className="codex-import-api-service-toggle-copy">
                            <strong>
                              {t(
                                "codex.importApiService.toggle",
                                "同步加入 API 服务",
                              )}
                            </strong>
                            <small>
                              {t(
                                "codex.importApiService.description",
                                "导入成功后，将符合条件的账号加入 API 服务账号池。",
                              )}
                            </small>
                          </span>
                          <input
                            type="checkbox"
                            checked={syncImportedToApiService}
                            disabled={importBusy}
                            onChange={(event) =>
                              handleSyncImportedToApiServiceChange(
                                event.target.checked,
                              )
                            }
                          />
                          <span className="codex-import-api-service-switch" />
                        </label>
                        <button
                          className="btn btn-primary btn-full"
                          onClick={handleTokenImport}
                          disabled={importing || !tokenInput.trim()}
                        >
                          {importing ? (
                            <RefreshCw size={16} className="loading-spinner" />
                          ) : (
                            <Download size={16} />
                          )}
                          {tokenImportProgress
                            ? `${tokenImportProgress.current}/${tokenImportProgress.total}`
                            : t("common.shared.token.import", "Import")}
                        </button>
                      </div>
                    )}
                    {addTab === "import" && (
                      <div className="add-section">
                        <CodexAccountPaste
                          t={t}
                          showEdgeSetup={isWindows}
                          maskAccountText={props.maskAccountText}
                          accounts={props.accounts}
                          openPendingAccountLogin={props.openPendingAccountLogin}
                          groupControl={<CodexLoginGroups t={t} codexGroups={props.codexGroups}
                            reloadCodexGroups={props.reloadCodexGroups} disabled={importBusy}
                            onBusyChange={setGroupBusy}
                            target={codexAddTargetGroup} onTarget={props.setCodexAddTargetGroupId} />}
                          retryGroup={props.ungroupedPaste.length > 0 ? props.retryPastedAccountGroup : undefined}
                          canRetryGroup={Boolean(codexAddTargetGroup)}
                          tokenInput={tokenInput}
                          setTokenInput={(next) => {
                            props.page.setAddStatus("idle");
                            props.page.setAddMessage("");
                            setTokenInput(next);
                          }}
                          importing={importBusy}
                          tokenImportProgress={tokenImportProgress}
                          savePastedAccounts={savePastedAccounts}
                        />
                        {feedback}
                        {showOtherImportMethods && <>
                          <div style={{ height: 12 }} />
                          <p className="section-desc">
                            {t(
                              "codex.import.localDesc",
                              "从本地已登录的会话中导入 Codex 账号。",
                            )}
                          </p>
                          <button
                            className="btn btn-primary btn-full"
                            onClick={handleImportFromLocal}
                            disabled={importBusy}
                          >
                            {importing ? (
                              <RefreshCw size={16} className="loading-spinner" />
                            ) : (
                              <Database size={16} />
                            )}
                            {t("codex.local.import", "Get Local Account")}
                          </button>
                          <div style={{ height: 12 }} />
                          <p className="section-desc">
                            {t("modals.import.fromFilesDesc")}
                          </p>
                          <label className="codex-import-api-service-toggle">
                            <span className="codex-import-api-service-toggle-copy">
                              <strong>
                                {t(
                                  "codex.importApiService.toggle",
                                  "同步加入 API 服务",
                                )}
                              </strong>
                              <small>
                                {t(
                                  "codex.importApiService.description",
                                  "导入成功后，将符合条件的账号加入 API 服务账号池。",
                                )}
                              </small>
                            </span>
                            <input
                              type="checkbox"
                              checked={syncImportedToApiService}
                              disabled={importBusy}
                              onChange={(event) =>
                                handleSyncImportedToApiServiceChange(
                                  event.target.checked,
                                )
                              }
                            />
                            <span className="codex-import-api-service-switch" />
                          </label>
                          <button
                            className="btn btn-secondary btn-full"
                            onClick={handleImportFromFiles}
                            disabled={importBusy}
                          >
                            {importing ? (
                              <RefreshCw size={16} className="loading-spinner" />
                            ) : (
                              <FileUp size={16} />
                            )}
                            {t("modals.import.fromFiles")}
                          </button>
                        </>}
                      </div>
                    )}
                    {addTab !== "import" && feedback}
                  </div>
                {addTab === "apikey" && (
                  <div className="modal-footer api-key-add-actions">
                    <button
                      type="button"
                      className="btn btn-secondary"
                      onClick={closeCodexAddModal}
                      disabled={importing || addStatus === "loading"}
                    >
                      {t("common.cancel", "取消")}
                    </button>
                    <button
                      className="btn btn-primary"
                      onClick={() => void handleApiKeyLogin(officialUsage ? usageApiKeyDraft : undefined)}
                      disabled={importing || addStatus === "loading" || apiModelCatalogFetching || !hasApiKeyInput}
                    >
                      {addStatus === "loading" ? <RefreshCw size={16} className="loading-spinner" /> : <KeyRound size={16} />}
                      {t("common.shared.addAccount", "添加账号")}
                    </button>
                  </div>
                )}
                </div>
              </div>
              {localImportInstances ? (
                <div className="modal-overlay codex-local-import-instance-overlay">
                  <div
                    className="modal codex-local-import-instance-modal"
                    ref={instancePickerDialogRef}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="modal-header">
                      <h2>
                        {t("codex.import.localInstanceTitle", "选择实例")}
                      </h2>
                      <button
                        className="modal-close"
                        onClick={handleCloseLocalImportInstancePicker}
                        disabled={localImportBusy}
                        aria-label={t("common.close", "关闭")}
                      >
                        <X />
                      </button>
                    </div>
                    <div className="modal-body">
                      <ModalErrorMessage message={localImportError} />
                      <p className="codex-local-import-instance-modal__hint">
                        {t(
                          "codex.import.localInstanceDesc",
                          "检测到多个 Codex 实例，请选择要从哪个实例获取本地账号：",
                        )}
                      </p>
                      {localImportBusy ? (
                        <div className="codex-local-import-instance-modal__busy">
                          <RefreshCw size={14} className="loading-spinner" />
                          <span>
                            {t(
                              "codex.import.importing",
                              "正在导入本地账号...",
                            )}
                          </span>
                        </div>
                      ) : null}
                      <div className="codex-local-import-instance-modal__list">
                        {localImportInstances.map((instance) => (
                          <button
                            key={instance.id}
                            className="codex-local-import-instance-modal__option"
                            type="button"
                            onClick={() =>
                              void handleSelectLocalImportInstance(instance.id)
                            }
                            disabled={localImportBusy}
                          >
                            <span className="codex-local-import-instance-modal__option-name">
                              {instance.isDefault
                                ? t("instances.defaultName", "默认实例")
                                : instance.name ||
                                  t("instances.defaultName", "默认实例")}
                            </span>
                            <span className="codex-local-import-instance-modal__option-dir">
                              {instance.userDataDir}
                            </span>
                            {instance.running ? (
                              <span className="codex-local-import-instance-modal__option-badge">
                                {t(
                                  "codex.sessionManager.locationPicker.running",
                                  "运行中",
                                )}
                              </span>
                            ) : null}
                          </button>
                        ))}
                      </div>
                    </div>
                    <div className="modal-footer">
                      <button
                        className="btn btn-secondary"
                        type="button"
                        onClick={handleCloseLocalImportInstancePicker}
                        disabled={localImportBusy}
                      >
                        {t("common.cancel", "取消")}
                      </button>
                    </div>
                  </div>
                </div>
              ) : null}
              {browserModeDialog ? (
                <div className="modal-overlay codex-browser-login-mode-overlay">
                  <div
                    className="modal codex-browser-login-mode-modal"
                    ref={browserModeDialogRef}
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="codex-browser-login-mode-title"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="modal-header">
                      <h2 id="codex-browser-login-mode-title">
                        {t("codex.oauth.browserMode.title", "选择浏览器登录模式")}
                      </h2>
                      <button
                        className="modal-close"
                        type="button"
                        onClick={() => setBrowserModeDialog(null)}
                        aria-label={t("common.close", "关闭")}
                      >
                        <X />
                      </button>
                    </div>
                    <div className="modal-body">
                      <p className="codex-browser-login-mode-warning">
                        {t(
                          "codex.oauth.browserMode.warning",
                          "非无痕模式登录会导致之前登录的账号被 OpenAI 退出，建议采用无痕模式。",
                        )}
                      </p>
                      <ModalErrorMessage
                        className="codex-browser-login-mode-error"
                        message={browserModeDialog.error ?? oauthSelectedBrowser.error}
                        position="bottom"
                      />
                    </div>
                    <div className="modal-footer codex-browser-login-mode-actions" aria-busy={Boolean(browserModeDialog.opening)}>
                      <AuthorizationBrowserButton
                        label={t("codex.oauth.browserMode.normal")}
                        variant="danger"
                        busy={browserModeDialog.opening === "normal"}
                        disabled={browserModeDialog.opening === "incognito"}
                        browser={oauthSelectedBrowser.browser}
                        remember={oauthSelectedBrowser.remember}
                        onSelect={(browser) => {
                          oauthSelectedBrowser.select(browser);
                          setBrowserModeDialog(current => current && { ...current, error: undefined });
                        }}
                        onRemember={oauthSelectedBrowser.setRemember}
                        onOpenAuthorization={() => void openAuthorizationBrowser("normal")}
                      />
                      <button
                        type="button"
                        className="btn btn-primary"
                        autoFocus
                        disabled={Boolean(browserModeDialog.opening)}
                        onClick={() => void openAuthorizationBrowser("incognito")}
                      >
                        {browserModeDialog.opening === "incognito"
                          ? <RefreshCw size={16} className="loading-spinner" />
                          : <ShieldCheck size={16} />}
                        {t("codex.oauth.browserMode.incognito", "无痕模式")}
                      </button>
                    </div>
                  </div>
                </div>
              ) : null}
              </>,
              document.body,
            );
}
