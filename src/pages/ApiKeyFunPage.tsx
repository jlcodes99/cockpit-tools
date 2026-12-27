import { DialogSurface } from '../components/DialogFrame';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { WorkspaceSearch } from '../components/workspace/WorkspaceSearch';
import { isTauri } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import {
  BookmarkPlus,
  CheckCircle2,
  Eye,
  EyeOff,
  KeyRound,
  Play,
  Trash2,
  Copy,
  Pencil,
  RefreshCw,
  Pin,
  PinOff,
  X,
} from 'lucide-react';
import {
  listModelProviderModels,
  type ModelProviderUsageSummary,
} from '../services/modelProviderUsageService';
import {
  APIKEY_FUN_GLOBAL_ENDPOINT, APIKEY_FUN_DIRECT_ENDPOINT, relayRoute,
  buildApiKeyFunProviderBaseUrl,
} from '../utils/apikeyFunLinks';
import type { ApiKeyFunPrefillTarget } from '../utils/apiKeyFunPrefill';
import {
  formatNumber, maskKey, prefillRelayTarget, savedRelayUsage, selectedRelayKey, useApiKeyFunReadings, useRelaySelection, usagePrimaryValue,
} from '../components/apiKeyFun/useApiKeyFunReadings';
import { usePlatformLayoutStore } from '../stores/usePlatformLayoutStore';
import { isApiKeyFunGeminiModel, resolveApiKeyFunGrokModel } from '../utils/apikeyFunClientConfigs';
import { ApiKeyFunKeyConfigModal } from '../components/apiKeyFun/ApiKeyFunKeyConfigModal';
import { ApiKeyFunPromotionHeader } from '../components/apiKeyFun/ApiKeyFunPromotionHeader';
import { ModalErrorMessage, useModalErrorState } from '../components/ModalErrorMessage';
import { useRemoteConfigStore } from '../stores/useRemoteConfigStore';
import { RelayRouteSelect } from '../components/apiKeyFun/RelayRouteSelect';
import {
  exportLegacyApiKeyFunVault,
  initializeApiKeyFunVault,
  requiresApiKeyFunRecovery,
  restoreApiKeyFunVault,
  subscribeApiKeyFunVault,
  updateApiKeyFunVault,
  type ManagedApiKey,
} from '../services/apiKeyFunVault';
import { copyApiKey } from '../utils/copyApiKey';
import './ApiKeyFunPage.css';

function buildManagedKeyName(key: string): string {
  return maskKey(key);
}

function formatManagedKeyTime(timestamp: number): string {
  if (!Number.isFinite(timestamp) || timestamp <= 0) return '--';
  return new Intl.DateTimeFormat(undefined, {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  }).format(new Date(timestamp));
}

function isClaudeModelId(value: string): boolean {
  const model = value.trim().toLowerCase();
  return model.startsWith('claude-') || model.startsWith('anthropic/claude-');
}

export function ApiKeyFunPage() {
  const { t } = useTranslation();
  useRemoteConfigStore(state => state.state.relayRoutes?.revision);
  const [filterModel, setFilterModel] = useState('');
  const { mainland, setMainland, keyId, choose } = useRelaySelection();
  const pinned = usePlatformLayoutStore(state => state.apiRelaySidebarVisible);
  const setPinned = usePlatformLayoutStore(state => state.setApiRelaySidebarVisible);
  const [apiKey, setApiKey] = useState('');
  const [showApiKey, setShowApiKey] = useState(false);
  const [usageError, setUsageError] = useState<string | null>(null);
  const [saveFlash, setSaveFlash] = useState(false);
  const [managedKeys, setManagedKeys] = useState<ManagedApiKey[]>([]);
  const [vaultLoading, setVaultLoading] = useState(true);
  const [vaultLoadFailed, setVaultLoadFailed] = useState(false);
  const [vaultNeedsRecovery, setVaultNeedsRecovery] = useState(false);
  const [vaultRestoreFailed, setVaultRestoreFailed] = useState(false);
  const [vaultExporting, setVaultExporting] = useState(false);
  const [vaultExportFailed, setVaultExportFailed] = useState(false);
  const [vaultWriteFailed, setVaultWriteFailed] = useState(false);
  const [keyActionState, setKeyActionState] = useState<Record<string, {
    target: ApiKeyFunPrefillTarget;
    status: 'success' | 'error';
    message?: string;
  }>>({});
  const initialManagedKeySelectedRef = useRef(false);

  // 别名编辑状态
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editNameValue, setEditNameValue] = useState('');

  // 复制状态
  const [copyResult, setCopyResult] = useState<{ id: string; ok: boolean } | null>(null);
  const copyRequest = useRef(0);
  const copiedId = copyResult?.ok ? copyResult.id : null;
  const failedCopyId = copyResult && !copyResult.ok ? copyResult.id : null;
  const [configKey, setConfigKey] = useState<ManagedApiKey | null>(null);
  const [configModels, setConfigModels] = useState<string[]>([]);
  const configRequest = useRef(0);
  const [configModelsLoading, setConfigModelsLoading] = useState(false);
  const [pendingDeleteKey, setPendingDeleteKey] = useState<ManagedApiKey | null>(null);
  const [deletingKey, setDeletingKey] = useState(false);
  const deletingKeyRef = useRef(false);
  const deleteError = useModalErrorState();

  const claudeBaseUrl = mainland ? APIKEY_FUN_DIRECT_ENDPOINT : APIKEY_FUN_GLOBAL_ENDPOINT;
  const providerBaseUrl = buildApiKeyFunProviderBaseUrl(claudeBaseUrl);
  const maskedApiKey = useMemo(() => maskKey(apiKey), [apiKey]);
  const currentKey = apiKey.trim();
  const currentSavedKey = useMemo(
    () => managedKeys.find((item) => item.key === currentKey),
    [currentKey, managedKeys],
  );
  const loadSavedKeys = useCallback(async () => {
    setVaultLoading(true);
    setVaultLoadFailed(false);
    setVaultNeedsRecovery(false);
    setVaultRestoreFailed(false);
    try {
      await initializeApiKeyFunVault();
    } catch (error) {
      if (requiresApiKeyFunRecovery(error)) setVaultNeedsRecovery(true);
      else setVaultLoadFailed(true);
    } finally {
      setVaultLoading(false);
    }
  }, []);

  const restoreSavedKeys = async () => {
    setVaultLoading(true);
    setVaultRestoreFailed(false);
    try {
      await restoreApiKeyFunVault();
      setVaultNeedsRecovery(false);
      setVaultLoadFailed(false);
      setVaultWriteFailed(false);
    } catch (error) {
      if (String(error).includes('apikey_fun_vault_already_exists')) await loadSavedKeys();
      else setVaultRestoreFailed(true);
    } finally {
      setVaultLoading(false);
    }
  };

  const exportSavedKeys = async () => {
    setVaultExporting(true);
    setVaultExportFailed(false);
    try {
      const path = await save({
        defaultPath: 'apikey_fun_legacy_keys.json',
        filters: [{ name: 'JSON', extensions: ['json'] }],
      });
      if (path) await exportLegacyApiKeyFunVault(path);
    } catch {
      setVaultExportFailed(true);
    } finally {
      setVaultExporting(false);
    }
  };

  useEffect(() => {
    const unsubscribe = subscribeApiKeyFunVault(setManagedKeys);
    void loadSavedKeys();
    return unsubscribe;
  }, [loadSavedKeys]);

  useEffect(() => {
    if (initialManagedKeySelectedRef.current) return;
    if (apiKey.trim()) {
      initialManagedKeySelectedRef.current = true;
      return;
    }
    const firstKey = selectedRelayKey(managedKeys, keyId)?.key.trim();
    if (firstKey) {
      initialManagedKeySelectedRef.current = true;
      setApiKey(firstKey);
    }
  }, [apiKey, managedKeys, keyId]);

  const changeSavedKeys = useCallback(async (
    update: (keys: ManagedApiKey[]) => ManagedApiKey[],
    reportFailure?: (needsRecovery: boolean) => void,
  ) => {
    setVaultWriteFailed(false);
    try {
      await updateApiKeyFunVault(update);
      setVaultLoadFailed(false);
      return true;
    } catch (error) {
      const needsRecovery = requiresApiKeyFunRecovery(error);
      if (needsRecovery) setVaultNeedsRecovery(true);
      if (reportFailure) reportFailure(needsRecovery);
      else if (!needsRecovery) setVaultWriteFailed(true);
      return false;
    }
  }, []);

  useEffect(() => {
    if (!saveFlash) return undefined;
    const timer = window.setTimeout(() => setSaveFlash(false), 1500);
    return () => window.clearTimeout(timer);
  }, [saveFlash]);

  const unlimited = t('common.shared.quota.unlimited');
  const saveUsage = useCallback((key: string, next: ModelProviderUsageSummary) => {
    const reading = savedRelayUsage(next, unlimited);
    void changeSavedKeys(items => items.map(item => item.key === key
      ? { ...item, lastUsedAt: Date.now(), ...reading } : item));
  }, [changeSavedKeys, unlimited]);
  const { usage, queryingUsage, queryingModels, apiKeyFunModelCatalog, modelsError, queryError, retryAvailable, refresh } =
    useApiKeyFunReadings(currentKey, providerBaseUrl, saveUsage);
  useEffect(() => {
    if (currentSavedKey && currentSavedKey.id !== keyId) choose(currentSavedKey.id);
  }, [currentSavedKey, keyId, choose]);
  const refreshBusy = !retryAvailable && (queryingUsage || queryingModels);
  const refreshLabel = t(retryAvailable ? 'common.retry' : 'common.shared.refreshQuota');
  const shownModels = useMemo(() => {
    const needle = filterModel.toLowerCase().trim();
    return needle ? apiKeyFunModelCatalog.filter(model => model.toLowerCase().includes(needle)) : apiKeyFunModelCatalog;
  }, [apiKeyFunModelCatalog, filterModel]);
  useEffect(() => setFilterModel(''), [currentKey]);
  const modelCatalogText = useMemo(
    () => apiKeyFunModelCatalog.join('\n').toLowerCase(),
    [apiKeyFunModelCatalog],
  );
  const canAddCurrentKeyToCodex = modelCatalogText.includes('gpt');
  const canAddCurrentKeyToClaude = apiKeyFunModelCatalog.some(isClaudeModelId);
  const canAddCurrentKeyToGrok = Boolean(resolveApiKeyFunGrokModel(apiKeyFunModelCatalog));
  const geminiModels = apiKeyFunModelCatalog.filter(isApiKeyFunGeminiModel);
  const canAddCurrentKeyToGemini = geminiModels.length > 0;
  const canShowTargetActions = canAddCurrentKeyToCodex || canAddCurrentKeyToClaude || canAddCurrentKeyToGrok || canAddCurrentKeyToGemini;
  const canPrefillCurrentKey =
    Boolean(currentSavedKey) && !queryingModels && apiKeyFunModelCatalog.length > 0;

  // 保存密钥
  const handleSaveCurrentKey = useCallback(async () => {
    const key = apiKey.trim();
    if (!key) {
      setUsageError(t('apiKeyFun.error.missingApiKey', '请输入 API Key。'));
      return;
    }
    const now = Date.now();
    const reading = savedRelayUsage(usage, unlimited);
    const saved = await changeSavedKeys((items) => {
      const existing = items.find((item) => item.key === key);
      if (existing) {
        return items.map(item => item.key === key ? { ...item, lastUsedAt: now, ...reading } : item);
      }
      return [
        {
          id: `${now}-${Math.random().toString(36).slice(2, 8)}`,
          key,
          name: buildManagedKeyName(key),
          createdAt: now,
          lastUsedAt: now,
          ...reading,
        },
        ...items,
      ];
    });
    if (!saved) return;
    setUsageError(null);
    setSaveFlash(true);
  }, [apiKey, changeSavedKeys, t, unlimited, usage]);

  const setManagedKeyAction = useCallback((
    id: string,
    state: { target: ApiKeyFunPrefillTarget; status: 'success' | 'error'; message?: string },
  ) => {
    setKeyActionState((items) => ({ ...items, [id]: state }));
  }, []);

  const handlePrefillTarget = useCallback((
    target: ApiKeyFunPrefillTarget,
    item: ManagedApiKey,
  ) => {
    const key = item.key.trim();
    if (!key) {
      setManagedKeyAction(item.id, {
        target,
        status: 'error',
        message: t('apiKeyFun.error.missingApiKey', '请输入 API Key。'),
      });
      return;
    }
    const targetName = target === 'codex'
      ? 'Codex'
      : target === 'claude_desktop'
        ? 'Claude'
        : target === 'grok' ? 'Grok CLI' : 'Claude CLI';
    prefillRelayTarget(target, item, target === 'codex' || target === 'grok' ? providerBaseUrl : claudeBaseUrl, apiKeyFunModelCatalog);
    setManagedKeyAction(item.id, {
      target,
      status: 'success',
      message: t('apiKeyFun.keyManager.prefillOpened', {
        defaultValue: '已打开 {{target}} 添加弹窗，请确认保存',
        target: targetName,
      }),
    });
  }, [apiKeyFunModelCatalog, claudeBaseUrl, providerBaseUrl, setManagedKeyAction, t]);

  const handleOpenKeyConfig = useCallback(async (item: ManagedApiKey, knownModels?: string[]) => {
    const request = ++configRequest.current;
    setConfigKey(item);
    if (knownModels) {
      setConfigModels(knownModels);
      setConfigModelsLoading(false);
      return;
    }
    setConfigModels([]);
    setConfigModelsLoading(true);
    try {
      const { models } = await listModelProviderModels({
        baseUrl: providerBaseUrl,
        apiKey: item.key,
      });
      if (request !== configRequest.current) return;
      setConfigModels([...new Set(models.map((model) => model.id.trim()).filter(Boolean))]);
    } catch {
      if (request === configRequest.current) setConfigModels([]);
    } finally {
      if (request === configRequest.current) setConfigModelsLoading(false);
    }
  }, [providerBaseUrl]);

  // 切换密钥
  const handleUseManagedKey = useCallback((item: ManagedApiKey) => {
    setShowApiKey(false);
    setApiKey(item.key);
    setUsageError(null);
    void changeSavedKeys((items) => items.map((nextItem) => (
      nextItem.id === item.id ? { ...nextItem, lastUsedAt: Date.now() } : nextItem
    )));
  }, [changeSavedKeys]);

  const closeDeleteKeyDialog = () => {
    if (deletingKeyRef.current) return;
    deleteError.clear();
    setPendingDeleteKey(null);
  };

  const handleDeleteManagedKey = async () => {
    if (!pendingDeleteKey || deletingKeyRef.current) return;
    const targetId = pendingDeleteKey.id;
    deletingKeyRef.current = true;
    setDeletingKey(true);
    deleteError.clear();
    try {
      const saved = await changeSavedKeys(
        (items) => items.filter((item) => item.id !== targetId),
        (needsRecovery) => deleteError.report(t(needsRecovery
          ? 'apiKeyFun.keyManager.checkpointAvailable'
          : 'apiKeyFun.keyManager.vaultWriteFailed')),
      );
      if (saved) {
      if (currentSavedKey?.id === targetId) {
        choose(null);
        setApiKey('');
        setShowApiKey(false);
      }
      setPendingDeleteKey(null);
    }
    } finally {
      deletingKeyRef.current = false;
      setDeletingKey(false);
    }
  };

  // 行内重命名密钥管理
  const handleStartRename = useCallback((item: ManagedApiKey) => {
    setEditingId(item.id);
    setEditNameValue(item.name);
  }, []);

  const handleSaveRename = useCallback(async (id: string, e?: React.FormEvent) => {
    e?.preventDefault();
    const trimmed = editNameValue.trim();
    if (!trimmed) return;
    const saved = await changeSavedKeys((items) => items.map((item) => (
      item.id === id && item.name !== trimmed ? { ...item, name: trimmed } : item
    )));
    if (saved) setEditingId(current => current === id ? null : current);
  }, [changeSavedKeys, editNameValue]);

  const handleCancelRename = useCallback(() => {
    setEditingId(null);
  }, []);

  useEffect(() => {
    ++copyRequest.current;
    setCopyResult(null);
  }, [apiKey]);

  useEffect(() => {
    if (!copyResult?.ok) return;
    const timer = window.setTimeout(() => setCopyResult(null), 2000);
    return () => window.clearTimeout(timer);
  }, [copyResult]);

  const handleCopyToClipboard = useCallback(async (text: string, id: string) => {
    if (!text) return;
    const request = ++copyRequest.current;
    setCopyResult(null);
    const ok = await copyApiKey(text);
    if (request === copyRequest.current) setCopyResult({ id, ok });
  }, []);

  const configured = managedKeys.length > 0;
  const pinLabel = t(pinned ? 'workspaceUi.unpin' : 'workspaceUi.pin');
  return (
    <div className={configured ? "apikey-fun-page is-configured" : "apikey-fun-page"}>
      <ApiKeyFunPromotionHeader compact={configured}>
        <button type="button" className="workspace-icon-btn apikey-fun-pin" title={pinLabel} aria-label={pinLabel}
          aria-pressed={pinned} onClick={() => setPinned(!pinned)}>
          {pinned ? <PinOff size={17} /> : <Pin size={17} />}
        </button>
      </ApiKeyFunPromotionHeader>

      <div className="apikey-fun-dashboard-grid">
        <main className="apikey-fun-main-col">
          <section className="apikey-fun-dashboard-panel apikey-fun-config-panel">
            <div className="apikey-fun-panel-head">
              <div>
                <h2>{t('apiKeyFun.queryTitle', '密钥额度查询')}</h2>
              </div>
              <RelayRouteSelect value={claudeBaseUrl} root onChange={url => setMainland(relayRoute(url) === 'mainland')} />
              {currentKey && <button type="button" className="workspace-icon-btn apikey-fun-refresh"
                onClick={refresh} title={refreshLabel} aria-label={refreshLabel} disabled={refreshBusy}>
                <RefreshCw size={16} className={refreshBusy ? 'spin' : ''} />
              </button>}
            </div>

            <div className="apikey-fun-form-grid apikey-fun-form-grid-single">
              <label className="apikey-fun-field apikey-fun-field-wide">
                <span>{t('apiKeyFun.apiKeyLabel', 'API Key')}{maskedApiKey && ' · ' + maskedApiKey}</span>
                <div className="apikey-fun-secret-input">
                  <input
                    value={apiKey}
                    type={showApiKey ? 'text' : 'password'}
                    placeholder={t('apiKeyFun.apiKeyPlaceholder', '粘贴 APIKEY.FUN 控制台创建的 API Key')}
                    onChange={(event) => {
                      setApiKey(event.target.value);
                      setUsageError(null);
                    }}
                  />
                  {apiKey && (
                    <button
                      type="button"
                      className="apikey-fun-icon-button copy-btn"
                      onClick={() => void handleCopyToClipboard(apiKey, 'input')}
                      title={t('apiKeyFun.copyKey', '复制密钥')}
                    >
                      {copiedId === 'input' ? <CheckCircle2 size={16} className="success-icon" /> : <Copy size={16} />}
                    </button>
                  )}
                  {apiKey && (
                    <button
                      type="button"
                      className="apikey-fun-icon-button clear-btn"
                      onClick={() => {
                      setApiKey('');
                      setUsageError(null);
                    }}
                    title={t('apiKeyFun.clearKey', '清空输入')}
                  >
                      <X size={16} />
                    </button>
                  )}
                  <button
                    type="button"
                    className="apikey-fun-icon-button"
                    onClick={() => setShowApiKey((value) => !value)}
                    title={showApiKey ? t('apiKeyFun.hideKey', '隐藏') : t('apiKeyFun.showKey', '显示')}
                  >
                    {showApiKey ? <EyeOff size={16} /> : <Eye size={16} />}
                  </button>
                </div>
              </label>
              {failedCopyId === 'input' && (
                <span className="apikey-fun-copy-error" role="alert">{t('common.shared.export.copyFailed')}</span>
              )}
            </div>

            {!configured && !currentKey && !vaultLoading && !vaultLoadFailed && !vaultNeedsRecovery && (
              <p className="apikey-fun-connect-hint">{t('workspaceUi.relaySetup')}</p>
            )}
            <div className="apikey-fun-action-row apikey-fun-key-actions">
              <div className="apikey-fun-primary-actions">
                <button className="btn apikey-fun-save-btn" disabled={!currentKey} onClick={handleSaveCurrentKey}>
                  {currentSavedKey ? <CheckCircle2 size={16} /> : <BookmarkPlus size={16} />}
                  <span>
                    {currentSavedKey
                      ? t('apiKeyFun.keyManager.savedButton', '已保存')
                      : t('apiKeyFun.keyManager.saveButton', '保存密钥')}
                  </span>
                </button>
                {saveFlash && (
                  <span className="apikey-fun-save-flash">
                    {t('apiKeyFun.keyManager.saveFlash', '刚刚保存')}
                  </span>
                )}
              </div>
              {canShowTargetActions && (
                <div className="apikey-fun-target-actions">
                  {canAddCurrentKeyToGrok && (
                    <button
                      type="button"
                      className="btn apikey-fun-target-btn"
                      disabled={!canPrefillCurrentKey}
                      onClick={() => {
                        if (currentSavedKey) handlePrefillTarget('grok', currentSavedKey);
                      }}
                    >
                      <span>{t('apiKeyFun.keyManager.addToGrok', 'Add to Grok')}</span>
                    </button>
                  )}
                  {canAddCurrentKeyToGemini && (
                    <button
                      type="button"
                      className="btn apikey-fun-target-btn"
                      disabled={!canPrefillCurrentKey}
                      onClick={() => {
                        if (currentSavedKey) void handleOpenKeyConfig(currentSavedKey, geminiModels);
                      }}
                    >
                      <span>{t('apiKeyFun.keyManager.addToGeminiCli', '添加到 Gemini CLI')}</span>
                    </button>
                  )}
                  {canAddCurrentKeyToCodex && (
                    <button
                      type="button"
                      className="btn apikey-fun-target-btn"
                      disabled={!canPrefillCurrentKey}
                      onClick={() => {
                        if (currentSavedKey) handlePrefillTarget('codex', currentSavedKey);
                      }}
                    >
                      <span>{t('apiKeyFun.keyManager.addToCodex', '添加到 Codex')}</span>
                    </button>
                  )}
                  {canAddCurrentKeyToClaude && (
                    <button
                      type="button"
                      className="btn apikey-fun-target-btn"
                      disabled={!canPrefillCurrentKey}
                      onClick={() => {
                        if (currentSavedKey) handlePrefillTarget('claude_desktop', currentSavedKey);
                      }}
                    >
                      <span>{t('apiKeyFun.keyManager.addToClaudeDesktop', '添加到 Claude')}</span>
                    </button>
                  )}
                  {canAddCurrentKeyToClaude && (
                    <button
                      type="button"
                      className="btn apikey-fun-target-btn"
                      disabled={!canPrefillCurrentKey}
                      onClick={() => {
                        if (currentSavedKey) handlePrefillTarget('claude_cli', currentSavedKey);
                      }}
                    >
                      <span>{t('apiKeyFun.keyManager.addToClaudeCli', '添加到 Claude CLI')}</span>
                    </button>
                  )}
                </div>
              )}
            </div>

            {(usageError || queryError) && (
              <div className="apikey-fun-message error" role="alert">
                {usageError || queryError}
              </div>
            )}
          </section>

          {currentKey && <div className="apikey-fun-usage-grid">
            <div className={`apikey-fun-usage-card primary ${queryingUsage ? 'loading' : ''}`}>
              <span>{t('apiKeyFun.usage.remaining', '剩余额度')}</span>
              {queryingUsage ? (
                <div className="apikey-fun-skeleton-text" />
              ) : (
                <strong>{usagePrimaryValue(usage, unlimited)}</strong>
              )}
            </div>
            <div className={`apikey-fun-usage-card ${queryingUsage ? 'loading' : ''}`}>
              <span>{t('apiKeyFun.usage.used', '已用额度')}</span>
              {queryingUsage ? (
                <div className="apikey-fun-skeleton-text" />
              ) : (
                <strong>{formatNumber(usage?.quotaUsed ?? usage?.totalCost, usage?.unit ?? '')}</strong>
              )}
            </div>
            <div className={`apikey-fun-usage-card ${queryingUsage ? 'loading' : ''}`}>
              <span>{t('apiKeyFun.usage.todayRequests', '今日请求')}</span>
              {queryingUsage ? (
                <div className="apikey-fun-skeleton-text" />
              ) : (
                <strong>{formatNumber(usage?.todayRequests)}</strong>
              )}
            </div>
            <div className={`apikey-fun-usage-card ${queryingUsage ? 'loading' : ''}`}>
              <span>{t('apiKeyFun.usage.todayTokens', '今日 Token')}</span>
              {queryingUsage ? (
                <div className="apikey-fun-skeleton-text" />
              ) : (
                <strong>{formatNumber(usage?.todayTotalTokens)}</strong>
              )}
            </div>
            <div className={`apikey-fun-usage-card ${queryingUsage ? 'loading' : ''}`}>
              <span>{t('apiKeyFun.usage.totalRequests', '总请求')}</span>
              {queryingUsage ? (
                <div className="apikey-fun-skeleton-text" />
              ) : (
                <strong>{formatNumber(usage?.totalRequests)}</strong>
              )}
            </div>
            <div className={`apikey-fun-usage-card ${queryingUsage ? 'loading' : ''}`}>
              <span>{t('apiKeyFun.usage.totalTokens', '总 Token')}</span>
              {queryingUsage ? (
                <div className="apikey-fun-skeleton-text" />
              ) : (
                <strong>{formatNumber(usage?.totalTotalTokens)}</strong>
              )}
            </div>
          </div>}
        </main>

        <aside className="apikey-fun-sidebar-col">
          <section className="apikey-fun-dashboard-panel apikey-fun-manager-panel">
            <div className="apikey-fun-panel-head">
              <div>
                <h2>{t('apiKeyFun.keyManager.title', '密钥管理')}</h2>
                <p>{t('apiKeyFun.keyManager.desc', '保存常用 API Key，点击即可切换并自动查询额度。')}</p>
              </div>
            </div>
            {isTauri() && !vaultLoadFailed && !vaultNeedsRecovery && (
              <div>
                <button type="button" className="btn btn-secondary btn-sm"
                  disabled={vaultLoading || vaultExporting} onClick={exportSavedKeys}>
                  {t(vaultExporting ? 'common.loading' : 'apiKeyFun.keyManager.exportLegacy')}
                </button>
              </div>
            )}
            {vaultLoadFailed && (
              <div className="apikey-fun-empty-keys" role="alert">
                <span>{t('apiKeyFun.keyManager.vaultLoadFailed')}</span>
                <button className="btn btn-secondary btn-sm" onClick={() => void loadSavedKeys()}>
                  {t('common.retry')}
                </button>
              </div>
            )}
            {vaultNeedsRecovery && !pendingDeleteKey && (
              <div className="apikey-fun-empty-keys" role="alert">
                <span>{t('apiKeyFun.keyManager.checkpointAvailable')}</span>
                <button type="button" className="btn btn-secondary btn-sm" disabled={vaultLoading} onClick={restoreSavedKeys}>
                  {t('apiKeyFun.keyManager.restoreCheckpoint')}
                </button>
              </div>
            )}
            {vaultRestoreFailed && <p role="alert">{t('apiKeyFun.keyManager.checkpointRestoreFailed')}</p>}
            {vaultExportFailed && <p role="alert">{t('apiKeyFun.keyManager.legacyExportFailed')}</p>}
            {vaultWriteFailed && <p role="alert">{t('apiKeyFun.keyManager.vaultWriteFailed')}</p>}
            {vaultLoading && <p role="status">{t('common.loading')}</p>}
            {managedKeys.length === 0 ? !vaultLoading && !vaultLoadFailed && !vaultNeedsRecovery && (
              <div className="apikey-fun-empty-keys">
                <KeyRound size={16} />
                <span>{t('apiKeyFun.keyManager.empty', '暂无保存的密钥。')}</span>
              </div>
            ) : (
              <div className="apikey-fun-key-list">
                {managedKeys.map((item) => {
                  const isEditing = editingId === item.id;
                  const actionState = keyActionState[item.id];
                  return (
                    <div className={`apikey-fun-key-item ${item.key === currentKey ? 'active' : ''} ${isEditing ? 'editing' : ''}`} key={item.id}>
                      {isEditing ? (
                        <form className="apikey-fun-rename-form" onSubmit={(e) => handleSaveRename(item.id, e)}>
                          <input
                            autoFocus
                            aria-label={t('apiKeyFun.keyManager.editAlias')}
                            className="apikey-fun-rename-input"
                            value={editNameValue}
                            placeholder={t('apiKeyFun.keyManager.renamePlaceholder', '输入新别名...')}
                            onChange={(e) => setEditNameValue(e.target.value)}
                            onBlur={() => handleSaveRename(item.id)}
                            onKeyDown={(e) => {
                              if (e.key === 'Escape' && !e.nativeEvent.isComposing) handleCancelRename();
                            }}
                          />
                        </form>
                      ) : (
                        <button className="apikey-fun-key-select" onClick={() => handleUseManagedKey(item)}>
                          <span className="apikey-fun-key-name-row">
                            <span className="name-text" title={item.name}>{item.name}</span>
                          </span>
                          <span className="apikey-fun-key-meta">
                            <small>
                              {item.lastRemaining
                                ? t('apiKeyFun.keyManager.lastRemaining', {
                                    defaultValue: '上次余额 {{value}}',
                                    value: item.lastRemaining,
                                  })
                                : t('apiKeyFun.keyManager.notQueried', '未查询')}
                            </small>
                            <small>
                              {t('apiKeyFun.keyManager.createdAt', {
                                defaultValue: '添加于 {{time}}',
                                time: formatManagedKeyTime(item.createdAt),
                              })}
                            </small>
                            {failedCopyId === item.id && (
                              <span className="apikey-fun-copy-error" role="alert">{t('common.shared.export.copyFailed')}</span>
                            )}
                            {actionState?.message && (
                              <small className={`apikey-fun-key-action-state ${actionState.status}`}>
                                {actionState.message}
                              </small>
                            )}
                          </span>
                        </button>
                      )}
                      
                      <div className="apikey-fun-key-item-actions">
                        <button
                          type="button"
                          className="btn btn-ghost apikey-fun-key-rename"
                          title={t('apiKeyFun.keyManager.editAlias')}
                          aria-label={t('apiKeyFun.keyManager.editAlias')}
                          onClick={() => handleStartRename(item)}
                          disabled={isEditing}
                        >
                          <Pencil size={14} />
                        </button>
                        <button
                          type="button"
                          className="apikey-fun-key-copy"
                          title={t('apiKeyFun.keyManager.useKey', '使用密钥')}
                          onClick={(e) => {
                            e.stopPropagation();
                            void handleOpenKeyConfig(item);
                          }}
                        >
                          <Play size={14} />
                        </button>
                        <button
                          type="button"
                          className="apikey-fun-key-copy"
                          onClick={() => void handleCopyToClipboard(item.key, item.id)}
                          title={t('apiKeyFun.copyKey', '复制密钥')}
                        >
                          {copiedId === item.id ? (
                            <CheckCircle2 size={14} className="success-icon" />
                          ) : (
                            <Copy size={14} />
                          )}
                        </button>
                        <button
                          type="button"
                          className="apikey-fun-key-delete"
                          disabled={isEditing}
                          onClick={(e) => {
                            e.stopPropagation();
                            if (pendingDeleteKey) return;
                            deleteError.clear();
                            setPendingDeleteKey(item);
                          }}
                          title={t('apiKeyFun.keyManager.deleteButton', '删除')}
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </aside>
      </div>
      {currentKey && (
        <section className="apikey-fun-dashboard-panel apikey-fun-models-panel">
          <div className="apikey-fun-panel-head">
            <div>
              <h2>{t('apiKeyFun.models.title', '可用模型')}</h2>
            </div>
            <div className="apikey-fun-model-count">
              {queryingModels
                ? t('apiKeyFun.models.loading', '读取中')
                : t('apiKeyFun.models.count', {
                    defaultValue: '{{count}} 个模型',
                    count: shownModels.length,
                  })}
            </div>
            {apiKeyFunModelCatalog.length > 0 && (
              <WorkspaceSearch label={t('workspaceUi.searchModels')} value={filterModel} onChange={setFilterModel} />
            )}
          </div>
          {queryingModels ? (
            <div className="apikey-fun-model-empty">
              {t('apiKeyFun.models.loadingDesc', '正在从当前 API Key 读取模型列表...')}
            </div>
          ) : modelsError ? (
            <div className="apikey-fun-model-empty">
              {modelsError}
            </div>
          ) : apiKeyFunModelCatalog.length === 0 ? (
            <div className="apikey-fun-model-empty">
              {currentKey
                ? t('apiKeyFun.models.emptyFromKey', '当前 API Key 未返回模型列表。')
                : t('apiKeyFun.models.empty', '输入 API Key 后读取可用模型。')}
            </div>
          ) : (
            <>
              <div className="apikey-fun-model-list">
                {shownModels.map(model => {
                  const id = 'model:' + model;
                  const label = t(copiedId === id ? 'common.copied' : 'common.copy') + ' · ' + model;
                  return <button type="button" className="workspace-plain-btn workspace-relay-model"
                    key={model} title={label} aria-label={label} onClick={() => void handleCopyToClipboard(model, id)}>
                    <span className="workspace-truncate">{model}</span>
                    {copiedId === id ? <CheckCircle2 size={14} /> : <Copy size={14} />}
                  </button>;
                })}
                {!shownModels.length && <span role="status">{t('workspaceUi.noMatches')}</span>}
              </div>
              {failedCopyId?.startsWith('model:') &&
                <span className="apikey-fun-copy-error" role="alert">{t('common.shared.export.copyFailed')}</span>}
            </>
          )}
        </section>
      )}
      {configKey && (
        <ApiKeyFunKeyConfigModal
          endpoint={claudeBaseUrl}
          keyName={configKey.name}
          apiKey={configKey.key}
          models={configModels}
          modelsLoading={configModelsLoading}
          onClose={() => setConfigKey(null)}
        />
      )}
      {pendingDeleteKey && (
        <div className="modal-overlay">
          <DialogSurface onDismiss={deletingKey ? undefined : closeDeleteKeyDialog} className="modal-content apikey-fun-delete-modal" role="alertdialog" aria-modal="true" aria-labelledby="apikey-fun-delete-title" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h2 id="apikey-fun-delete-title">{t('common.delete', '删除')}</h2>
              <button
                type="button"
                className="modal-close"
                onClick={closeDeleteKeyDialog}
                disabled={deletingKey}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <p>
                {t(
                  'apiKeyFun.keyManager.deleteConfirm',
                  '确定删除已保存密钥“{{name}}”吗？此操作无法撤销。',
                  { name: pendingDeleteKey.name },
                )}
              </p>
              <ModalErrorMessage message={deleteError.message} scrollKey={deleteError.scrollKey} position="bottom" />
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={closeDeleteKeyDialog}
                disabled={deletingKey}
              >
                {t('common.cancel', '取消')}
              </button>
              <button
                type="button"
                className="btn btn-danger"
                onClick={() => void handleDeleteManagedKey()}
                disabled={deletingKey}
              >
                {deletingKey ? t('common.processing') : t('common.delete', '删除')}
              </button>
            </div>
          </DialogSurface>
        </div>
      )}
    </div>
  );
}
