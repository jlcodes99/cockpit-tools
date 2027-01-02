import { CodexImportProxyPicker } from "../components/codex/CodexImportProxyPicker";
import { CodexAccountApiKeyForm } from "./CodexAccountApiKeyForm";
import { useModalFocusTrap } from "../hooks/useModalFocusTrap";
import { OAuthCopyButton } from "../components/authorization/OAuthCopyButton";
import { createPortal } from "react-dom";
import { useEffect, useRef, useState } from "react";
import { RefreshCw, Download, X, Globe, KeyRound, Database, Copy, Check, RotateCw, CircleAlert, Info, FileUp, FileText, FolderPlus, Monitor, Terminal, ShieldCheck, ExternalLink } from "lucide-react";
import { AuthorizationBrowserButton } from "../components/authorization/AuthorizationBrowserButton";
import { ModalErrorMessage } from "../components/ModalErrorMessage";
import { AuthorizationLinkField } from "../components/AuthorizationLinkField";
import { scrollElementIntoView } from "../utils/reducedMotion";
import { MfaQuickCodeSelect } from "../components/MfaQuickCodeSelect";
import { useEscCloseTopmost } from "../hooks/useEscClose";
import { useModalScrollLock } from "../hooks/useModalScrollLock";
import "./CodexAccountDialogs.css";
import { CODEX_TEMP_LOGIN_STEPS } from "../services/codexTempLoginService";
import { resolveOllamaLocalPlaceholderKey } from "../utils/codexProviderPresets";
import { canUseCodexOAuthAccountProxy } from "../utils/codexAccountProxy";
import type { CodexAccountsViewProps } from "./CodexAccountsView";

const CODEX_MFA_ISSUERS = ["openai", "chatgpt", "codex"];

/** 各页签共用的添加账号、API Key 预填和重新授权弹框。 */
export function CodexAddAccountDialog(props: CodexAccountsViewProps) {
  const {
    addMessage,
    addStatus,
    addTab,
    apiBaseUrlInput,
    apiKeyInput,
    apiModelCatalogFetching,
    changeCodexSignInTab,
    closeCodexAddModal,
    CODEX_TOKEN_BATCH_EXAMPLE,
    CODEX_TOKEN_SESSION_EXAMPLE,
    CODEX_TOKEN_SINGLE_EXAMPLE,
    codexAddTargetGroup,
    deviceAuthError,
    deviceAuthInfo,
    deviceAuthStarting,
    deviceCodeCopied,
    handleCopyDeviceCode,
    handleCopyOauthUrl,
    handleCopyReauthEmail,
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
    handlePendingOAuthEmailInputChange,
    handleReleaseOauthPort,
    handleRetryOauthAfterTimeout,
    handleRetryOauthTokenExchange,
    handleSavePendingOAuthAccount,
    handleSelectLocalImportInstance,
    handleStartDeviceAuth,
    handleStartCodexTempLogin,
    handleSubmitOauthCallbackUrl,
    handleSwitchBrowserOAuth,
    handleSyncImportedToApiServiceChange,
    handleTokenImport,
    importing,
    isMacOS,
    isOauthTimeoutState,
    oauthRetryAction,
    localImportBusy,
    localImportError,
    localImportInstances,
    oauthCallbackError,
    oauthCallbackInput,
    oauthCallbackSubmitting,
    oauthCompletingRef,
    oauthLoginIdRef,
    oauthSelectedBrowser,
    oauthMethod,
    oauthProxySupported,
    oauthProxyEnabled,
    oauthProxyInput,
    oauthProxyReady,
    oauthProxyFieldError,
    oauthProxyUsesAccountExit,
    oauthProxyExitLabel,
    oauthPortInUse,
    oauthCancelFailed,
    oauthPrepareError,
    oauthTimeoutInfo,
    oauthUrl,
    oauthUrlCopied,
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
    setOauthCallbackInput,
    setTokenInput,
    shouldShowPendingOAuthDraftForm,
    showAddModal,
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
    importProxy,
    setImportProxy,
  } = props;
  const importProxyIncomplete = typeof importProxy === "string" ? !importProxy.trim()
    : importProxy !== null && !importProxy.itemId;
  const proxyPicker = <CodexImportProxyPicker value={importProxy} onChange={setImportProxy}
    busy={importing || localImportBusy} />;
  const localPlaceholderKey = resolveOllamaLocalPlaceholderKey(apiBaseUrlInput);
  const hasApiKeyInput = Boolean(apiKeyInput.trim() || localPlaceholderKey);
  const addStatusRef = useRef<HTMLDivElement>(null);
  const oauthCallbackInputRef = useRef<HTMLInputElement>(null);
  const addDialogRef = useRef<HTMLDivElement>(null);
  const instancePickerDialogRef = useRef<HTMLDivElement>(null);
  const browserModeDialogRef = useRef<HTMLDivElement>(null);
  const [browserModeDialog, setBrowserModeDialog] = useState<{
    target: "oauth" | "device";
    opening?: "normal" | "incognito";
    error?: string;
  } | null>(null);
  const [issuedBrowserLoginId, setIssuedBrowserLoginId] = useState<string | null>(null);
  const [backgroundLoginId, setBackgroundLoginId] = useState<string | null>(null);
  const loginId = oauthLoginIdRef.current;
  const backgroundOAuth = showAddModal && addTab === "oauth" && backgroundLoginId !== null
    && (loginId === backgroundLoginId || addStatus === "success");
  const dialogVisible = showAddModal && !backgroundOAuth;
  const canBackgroundOAuth = addTab === "oauth" && oauthMethod === "browser"
    && loginId !== null && Boolean(oauthUrl) && !isOauthTimeoutState
    && (issuedBrowserLoginId === loginId || oauthCompletingRef.current);
  const trackBrowserLink = () => {
    if (oauthLoginIdRef.current === loginId) setIssuedBrowserLoginId(loginId);
  };
  const issueBrowserLink = async (issue: () => Promise<boolean | undefined>) => {
    if (await issue()) trackBrowserLink();
  };
  useEffect(() => {
    if (!showAddModal || addTab !== "oauth") {
      setBackgroundLoginId(null);
      setIssuedBrowserLoginId(null);
    } else if (loginId && backgroundLoginId && loginId !== backgroundLoginId) {
      setBackgroundLoginId(null);
    }
  }, [showAddModal, addTab, loginId, backgroundLoginId]);
  const browserLoginModeTarget = browserModeDialog?.target;
  const openAuthorizationBrowser = async (opening: "normal" | "incognito") => {
    if (!browserModeDialog || browserModeDialog.opening) return;
    const attempt = { target: browserModeDialog.target, opening };
    setBrowserModeDialog(attempt);
    try {
      await handleOpenAuthorizationBrowser(attempt.target, opening === "incognito", oauthSelectedBrowser.browser?.id);
      if (attempt.target === "oauth") trackBrowserLink();
      setBrowserModeDialog((current) => current === attempt ? null : current);
    } catch (error) {
      const message = error instanceof Error ? error.message : t("common.shared.authorizationBrowser.launchFailed");
      setBrowserModeDialog((current) => current === attempt ? { target: attempt.target, error: message } : current);
    }
  };
  useEffect(() => {
    if (
      !dialogVisible ||
      addTab !== "oauth" ||
      oauthProxyEnabled ||
      (browserLoginModeTarget === "oauth" && (!oauthUrl || isOauthTimeoutState)) ||
      (browserLoginModeTarget === "device" && !deviceAuthInfo?.verificationUrl)
    ) {
      setBrowserModeDialog(null);
    }
  }, [
    dialogVisible,
    addTab,
    oauthProxyEnabled,
    browserLoginModeTarget,
    oauthUrl,
    isOauthTimeoutState,
    deviceAuthInfo?.verificationUrl,
  ]);
  useEffect(() => {
    if (!dialogVisible || addStatus !== "error" || !addMessage) return;
    const frame = window.requestAnimationFrame(() => {
      if (addStatusRef.current) scrollElementIntoView(addStatusRef.current, { block: "end" });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [dialogVisible, addStatus, addMessage]);
  useEffect(() => {
    if (oauthCallbackError) oauthCallbackInputRef.current?.focus();
  }, [oauthCallbackError]);
  useEffect(() => {
    if (oauthProxyFieldError) {
      document.getElementById("codex-oauth-proxy-url")?.focus();
    }
  }, [oauthProxyFieldError]);
  // Keyboard dismissal and the header button must run the same cleanup, including temporary profiles.
  const closeDialog = () => {
    if (importing || tempLoginCancelling) return;
    if (canBackgroundOAuth) {
      setBackgroundLoginId(loginId);
      return;
    }
    if (tempLoginRunning) void handleCancelCodexTempLogin();
    closeCodexAddModal();
  };
  const pickingInstance = Boolean(dialogVisible && localImportInstances);
  const pickingBrowser = Boolean(dialogVisible && browserLoginModeTarget);
  useModalScrollLock(dialogVisible);
  useModalFocusTrap(addDialogRef, dialogVisible, true, !pickingInstance && !pickingBrowser);
  useEscCloseTopmost(dialogVisible && !pickingInstance && !pickingBrowser, closeDialog, addDialogRef);
  useModalFocusTrap(instancePickerDialogRef, pickingInstance);
  useEscCloseTopmost(pickingInstance && !localImportBusy, handleCloseLocalImportInstancePicker, instancePickerDialogRef);
  useModalFocusTrap(browserModeDialogRef, pickingBrowser);
  useEscCloseTopmost(pickingBrowser, () => setBrowserModeDialog(null), browserModeDialogRef);
  if (backgroundOAuth) {
    return createPortal(
      <div className="codex-oauth-background">
        <strong>{t("nav.codex")}</strong>
        <span role="status">
          {addMessage || t(isOauthTimeoutState
            ? "codex.oauth.browserMode.sessionInvalid"
            : "common.shared.oauth.waiting")}
        </span>
        {addStatus !== "success" && (
          <>
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => setBackgroundLoginId(null)}>
              {t("common.detail")}
            </button>
            <button type="button" className="btn btn-secondary btn-sm" disabled={addStatus === "loading" || importing}
              onClick={() => { setBackgroundLoginId(null); closeCodexAddModal(); }}>
              {t("common.cancel")}
            </button>
          </>
        )}
      </div>,
      document.body,
    );
  }
  return dialogVisible &&
            createPortal(
              <>
                <div className="modal-overlay codex-account-dialog-overlay">
                <div
                  className="modal-content codex-add-modal codex-account-add-modal codex-provider-modal codex-account-dialog"
                  data-method={addTab}
                  ref={addDialogRef} role="dialog" tabIndex={-1} aria-modal="true"
                  aria-labelledby="codex-add-account-title"
                  onClick={(e) => e.stopPropagation()}
                >
                  <div className="modal-header">
                    <h2 id="codex-add-account-title">{t("codex.addModal.title", "添加 Codex 账号")}</h2>
                    <button
                      className="modal-close"
                      type="button" onClick={closeDialog}
                      disabled={importing || tempLoginCancelling}
                      title={canBackgroundOAuth ? t("codex.oauth.runInBackground") : undefined}
                      aria-label={canBackgroundOAuth ? t("codex.oauth.runInBackground") : t("common.close", "关闭")}
                    >
                      <X />
                    </button>
                  </div>
                  <div data-guide-methods className="modal-tabs">
                    <button
                      className={`modal-tab ${addTab === "tempLogin" ? "active" : ""}`}
                      onClick={() => changeCodexSignInTab("tempLogin")}
                      disabled={importing || tempLoginRunning}
                    >
                      <Monitor size={14} />
                      <span className="modal-tab-label">
                        {t("codex.tempLogin.tab", "官方登录")}
                      </span>
                    </button>
                    <button
                      className={`modal-tab ${addTab === "oauth" ? "active" : ""}`}
                      onClick={() => changeCodexSignInTab("oauth")}
                      disabled={importing || tempLoginRunning}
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
                      disabled={importing || tempLoginRunning}
                    >
                      <FileText size={14} />
                      <span className="modal-tab-label">
                        {t("common.shared.addModal.token", "Token / JSON")}
                      </span>
                    </button>
                    <button
                      className={`modal-tab ${addTab === "apikey" ? "active" : ""}`}
                      onClick={() => openCodexAddModal("apikey")}
                      disabled={importing || tempLoginRunning}
                    >
                      <KeyRound size={14} />
                      <span className="modal-tab-label">
                        {t("codex.addModal.token")}
                      </span>
                    </button>
                    <button
                      className={`modal-tab ${addTab === "import" ? "active" : ""}`}
                      onClick={() => openCodexAddModal("import")}
                      disabled={importing || tempLoginRunning}
                    >
                      <Database size={14} />
                      <span className="modal-tab-label">
                        {t("accounts.tabs.import", "本地导入")}
                      </span>
                    </button>
                  </div>
                  <div className="modal-body">
                    {codexAddTargetGroup && !reauthTargetAccount && (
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
                    {reauthTargetAccount && (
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
                                value={reauthTargetEmail}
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
                    {(addTab === "tempLogin" || (addTab === "oauth" && reauthTargetAccount)) && (
                      <MfaQuickCodeSelect
                        key={reauthTargetAccount?.id}
                        preferredAccount={reauthTargetAccount ? {
                          name: reauthTargetEmail,
                          secret: reauthTargetAccount.two_factor_secret,
                          issuers: CODEX_MFA_ISSUERS,
                        } : undefined}
                      />
                    )}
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
                                aria-current={state === 'active' ? 'step' : undefined}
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
                              <div className="oauth-url-box oauth-manual-input">
                                <input
                                  type="email"
                                  value={pendingOAuthEmailInput}
                                  onChange={(event) => {
                                    handlePendingOAuthEmailInputChange(
                                      event.target.value,
                                    );
                                  }}
                                  placeholder={t(
                                    "codex.pendingAuth.emailPlaceholder",
                                    "输入 OpenAI 账号邮箱",
                                  )}
                                  disabled={savingPendingOAuthAccount}
                                />
                              </div>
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
                            <button
                              type="button"
                              className={`codex-account-note-chip ${pendingOAuthHasNoteDetails ? "has-note" : "empty-note"}`}
                              onClick={openPendingOAuthNoteModal}
                              disabled={savingPendingOAuthAccount}
                            >
                              <FileText size={12} />
                              <span>
                                {pendingOAuthHasNoteDetails
                                  ? t("codex.accountNote.short", "账号备注")
                                  : t("codex.accountNote.addShort", "加备注")}
                              </span>
                            </button>
                            <button
                              type="button"
                              className="btn btn-secondary btn-full"
                              onClick={() =>
                                void handleSavePendingOAuthAccount()
                              }
                              disabled={
                                savingPendingOAuthAccount ||
                                !pendingOAuthEmailInput.trim()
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
                            </button>
                          </div>
                        )}
                        <p className="section-desc">
                          {t(
                            "codex.oauth.desc",
                            "通过 OpenAI 官方 OAuth 授权您的 Codex 账号。",
                          )}
                        </p>
                        {/* 重新授权已有账号时，只有后端确认了实际出口或出现错误才显示代理区，
                            避免在没有生效出口时闪出一个用不上的开关。 */}
                        {(!reauthTargetAccount ||
                          (oauthProxySupported &&
                            (Boolean(oauthProxyExitLabel) ||
                              Boolean(oauthPrepareError) ||
                              (oauthProxyEnabled && !oauthProxyUsesAccountExit)))) && (
                          <div className="codex-oauth-proxy-setup">
                            <label className="codex-import-api-service-toggle">
                              <span className="codex-import-api-service-toggle-copy">
                                <strong>{t("codex.oauthProxy.toggle")}</strong>
                                <small>
                                  {t(oauthProxySupported === false ? "codex.oauthProxy.macUnavailable" : "codex.oauthProxy.hint")}
                                </small>
                              </span>
                              <input
                                type="checkbox"
                                checked={oauthProxyEnabled}
                                disabled={!oauthProxySupported || deviceAuthStarting || oauthCompletingRef.current}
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
                                    disabled={deviceAuthStarting || oauthCompletingRef.current}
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
                                    disabled={oauthProxyReady || deviceAuthStarting || oauthCompletingRef.current}
                                  >
                                    {t(oauthProxyReady ? "codex.oauthProxy.active" : "codex.oauthProxy.start")}
                                  </button>
                                </div>
                              </>
                            )}
                          </div>
                        )}
                        {/* 旧版 WebKit 无法设置代理，保留手动授权入口。 */}
                        {reauthTargetAccount &&
                          oauthProxySupported === false &&
                          canUseCodexOAuthAccountProxy(reauthTargetAccount) && (
                            <p className="section-desc">
                              {t("codex.oauthProxy.macUnavailable")}
                            </p>
                          )}
                        <div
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
                              deviceAuthStarting || oauthCompletingRef.current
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
                        </div>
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
                            {!oauthProxyEnabled && <AuthorizationLinkField
                              key={deviceAuthInfo.loginId}
                              url={deviceAuthInfo.verificationUrl}
                            />}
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
                              onClick={() => oauthProxyEnabled
                                ? void handleOpenOauthIncognitoWindow()
                                : setBrowserModeDialog({ target: "device" })}
                            >
                              <ExternalLink size={16} />
                              {oauthProxyEnabled ? t("codex.oauthProxy.openWindow") : t(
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
                              {!oauthProxyEnabled && (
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
                              {!oauthPortInUse && (oauthCancelFailed || oauthTimeoutInfo || oauthProxySupported === null) && (
                                <button
                                  className="btn btn-sm btn-outline"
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
                              {!oauthProxyEnabled && <div className="oauth-link">
                                <label>
                                  {t("accounts.oauth.linkLabel", "授权链接")}
                                </label>
                                <div className="oauth-url-box">
                                  <input
                                    type="text"
                                    aria-label={t("accounts.oauth.linkLabel")}
                                    value={oauthUrl}
                                    readOnly
                                    onCopy={trackBrowserLink}
                                  />
                                  <OAuthCopyButton item="link" copied={oauthUrlCopied}
                                    onCopy={() => void issueBrowserLink(handleCopyOauthUrl)} />
                                </div>
                              </div>}
                              {isOauthTimeoutState || oauthProxyEnabled ? (
                                <button
                                  type="button"
                                  className="btn btn-primary btn-full"
                                  onClick={isOauthTimeoutState ? handleRetryOauthAfterTimeout
                                    : () => void issueBrowserLink(handleOpenOauthUrl)}
                                >
                                  {isOauthTimeoutState ? <RefreshCw size={16} /> : <Globe size={16} />}
                                  {isOauthTimeoutState
                                    ? t("codex.oauth.timeoutRetry", "刷新授权链接")
                                    : t("codex.oauthProxy.openWindow")}
                                </button>
                              ) : (
                                <AuthorizationBrowserButton
                                  label={t("common.shared.oauth.openBrowser")}
                                  busy={addStatus === "loading" || oauthSelectedBrowser.opening}
                                  browser={oauthSelectedBrowser.browser}
                                  remember={oauthSelectedBrowser.remember}
                                  onSelect={oauthSelectedBrowser.select}
                                  onRemember={oauthSelectedBrowser.setRemember}
                                  onOpenAuthorization={() => void issueBrowserLink(
                                    () => oauthSelectedBrowser.open(oauthSelectedBrowser.browser?.id ?? null),
                                  )}
                                />
                              )}
                              {oauthSelectedBrowser.error && !oauthProxyEnabled &&
                                <p className="authorization-browser-error" role="alert">{oauthSelectedBrowser.error}</p>}
                              {!isOauthTimeoutState && isMacOS && !oauthProxyEnabled && (
                                <button
                                  type="button"
                                  className="btn btn-secondary btn-full"
                                  onClick={() => void issueBrowserLink(handleOpenOauthIncognitoWindow)}
                                >
                                  <ShieldCheck size={16} />
                                  {t(
                                    "common.shared.oauth.incognitoWindow",
                                    "无痕窗口",
                                  )}
                                </button>
                              )}
                              {!isOauthTimeoutState && !isMacOS && !oauthProxyEnabled && (
                                <button
                                  type="button"
                                  className="btn btn-secondary btn-full"
                                  onClick={() => {
                                    void handleOpenAuthorizationBrowser("oauth", true)
                                      .then(trackBrowserLink)
                                      .catch((error: unknown) => {
                                        setBrowserModeDialog({
                                          target: "oauth",
                                          error: error instanceof Error ? error.message : t("common.shared.authorizationBrowser.launchFailed"),
                                        });
                                      });
                                  }}
                                >
                                  <ShieldCheck size={16} />
                                  {t("common.shared.oauth.incognitoWindow")}
                                </button>
                              )}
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
                      </div>
                    )}
                    {addTab === "apikey" && <CodexAccountApiKeyForm {...props} />}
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
                            disabled={importing}
                            onChange={(event) =>
                              handleSyncImportedToApiServiceChange(
                                event.target.checked,
                              )
                            }
                          />
                          <span className="codex-import-api-service-switch" />
                        </label>
                        {proxyPicker}
                        <button
                          className="btn btn-primary btn-full"
                          onClick={handleTokenImport}
                          disabled={importing || !tokenInput.trim() || importProxyIncomplete}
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
                        <p className="section-desc">
                          {t(
                            "codex.import.localDesc",
                            "从本地已登录的会话中导入 Codex 账号。",
                          )}
                        </p>
                        {proxyPicker}
                        <button
                          className="btn btn-primary btn-full"
                          onClick={handleImportFromLocal}
                          disabled={importing || importProxyIncomplete}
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
                            disabled={importing}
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
                          disabled={importing}
                        >
                          {importing ? (
                            <RefreshCw size={16} className="loading-spinner" />
                          ) : (
                            <FileUp size={16} />
                          )}
                          {t("modals.import.fromFiles")}
                        </button>
                      </div>
                    )}
                    {addStatus !== "idle" && (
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
                          oauthRetryAction &&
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
                    )}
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
                      type="submit" form="codex-add-credential"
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
                    ref={instancePickerDialogRef} role="dialog" tabIndex={-1} aria-modal="true"
                    aria-labelledby="codex-import-instance-title"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="modal-header">
                      <h2 id="codex-import-instance-title">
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
                    ref={browserModeDialogRef} tabIndex={-1}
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
