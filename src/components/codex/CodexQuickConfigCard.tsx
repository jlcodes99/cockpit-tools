import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CircleAlert, FolderOpen, Save, X } from 'lucide-react';
import { confirm as confirmDialog } from '@tauri-apps/plugin-dialog';
import {
  getCodexConfigTomlPath,
  getCodexQuickConfig,
  openCodexConfigToml,
  saveCodexQuickConfig,
} from '../../services/codexService';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import type { CodexExperimentalModelDefinition, CodexQuickConfig } from '../../types/codex';
import { getCodexExperimentalModelErrorMessage, getCodexModelSourceDescription } from '../../utils/codexExperimentalModel';
import { resolveStoredCompactLimitInput } from '../../utils/codexModelContext';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { CodexContextManagementControl } from './CodexContextManagementControl';
import { CodexModelInstructionsSetting } from './CodexModelInstructionsSetting';
import { CodexSubagentDefaultsSetting } from './CodexSubagentDefaultsSetting';
import { CodexContextOverrideEditor } from './CodexContextOverrideEditor';
import { CodexExperimentalModelEditor } from './CodexExperimentalModelEditor';

export function CodexQuickConfigCard({ onClose }: { onClose?: () => void }) {
  const { t } = useTranslation();
  const dialog = useRef<HTMLDivElement>(null);
  useModalFocusTrap(dialog, true);
  useEscCloseTopmost(true, onClose ?? (() => {}), dialog);
  const [configPath, setConfigPath] = useState('~/.codex/config.toml');
  const [loadedConfig, setLoadedConfig] = useState<CodexQuickConfig | null>(null);
  const [contextOverrideEnabled, setContextOverrideEnabled] = useState(false);
  const [contextWindow, setContextWindow] = useState('');
  const [compactLimit, setCompactLimit] = useState('');
  const [catalogEnabled, setCatalogEnabled] = useState(false);
  const [models, setModels] = useState<CodexExperimentalModelDefinition[]>([]);
  const [defaultModelId, setDefaultModelId] = useState<string | null>(null);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [opening, setOpening] = useState(false);
  const { message: error, set: setError, scrollKey } = useModalErrorState();
  const [validation, setValidation] = useState<{
    field: 'contextWindow' | 'compactLimit';
    message: string;
  } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const applyLoadedConfig = useCallback((config: CodexQuickConfig) => {
    setLoadedConfig(config);
    setContextOverrideEnabled(
      config.detected_model_context_window !== undefined ||
        config.detected_auto_compact_token_limit !== undefined,
    );
    setContextWindow(config.detected_model_context_window?.toString() ?? '');
    // 存量配置里压缩阈值缺失、等于或超过上下文时按 90% 归一，避免带出非法配对。
    setCompactLimit(
      resolveStoredCompactLimitInput(
        config.detected_model_context_window,
        config.detected_auto_compact_token_limit,
      ),
    );
    setCatalogEnabled(config.experimental_model_catalog_enabled);
    setModels(config.experimental_model_catalog_models);
    setDefaultModelId(config.experimental_model_catalog_default_model_id ?? null);
    setModelsError(null);
  }, []);

  const reload = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [path, config] = await Promise.all([
        getCodexConfigTomlPath(),
        getCodexQuickConfig(),
      ]);
      setConfigPath(path);
      applyLoadedConfig(config);
    } catch (err) {
      setError(
        t('codex.modelProviders.quickConfig.loadFailed', {
          defaultValue: '加载当前 Codex 配置失败：{{error}}',
          error: String(err),
        }),
      );
    } finally {
      setLoading(false);
    }
  }, [applyLoadedConfig, setError, t]);

  useEffect(() => {
    void reload();
  }, [reload]);

  const handleSave = useCallback(async () => {
    setError(null);
    setNotice(null);
    setValidation(null);
    if (!loadedConfig) return;
    const contextChanged = contextOverrideEnabled !== (
      loadedConfig.detected_model_context_window !== undefined ||
      loadedConfig.detected_auto_compact_token_limit !== undefined
    ) || (contextOverrideEnabled && (
      contextWindow !== (loadedConfig.detected_model_context_window?.toString() ?? '') ||
      compactLimit !== resolveStoredCompactLimitInput(
        loadedConfig.detected_model_context_window, loadedConfig.detected_auto_compact_token_limit,
      )
    ));
    // A context-only edit must leave any deferred catalog intact. Pressing Save
    // without edits still explicitly reapplies the displayed catalog.
    const contextOnly = contextChanged &&
      catalogEnabled === loadedConfig.experimental_model_catalog_enabled &&
      defaultModelId === (loadedConfig.experimental_model_catalog_default_model_id ?? null) &&
      JSON.stringify(models) === JSON.stringify(loadedConfig.experimental_model_catalog_models);
    if (!contextOnly && catalogEnabled && modelsError) {
      setError(modelsError);
      return;
    }
    const parsedContext = Number.parseInt(contextWindow, 10);
    const parsedCompact = compactLimit.trim()
      ? Number.parseInt(compactLimit, 10)
      : undefined;
    if (contextOverrideEnabled && (!Number.isSafeInteger(parsedContext) || parsedContext <= 0)) {
      setValidation({ field: 'contextWindow', message: t('codex.experimentalModelCatalog.models.validation.contextWindow') });
      return;
    }
    if (
      contextOverrideEnabled &&
      parsedCompact !== undefined &&
      (!Number.isSafeInteger(parsedCompact) || parsedCompact <= 0)
    ) {
      setValidation({ field: 'compactLimit', message: t('codex.experimentalModelCatalog.models.validation.autoCompact') });
      return;
    }
    if (
      contextOverrideEnabled &&
      parsedCompact !== undefined &&
      parsedCompact >= parsedContext
    ) {
      setValidation({ field: 'compactLimit', message: t('codex.experimentalModelCatalog.models.validation.autoCompactRange') });
      return;
    }
    setSaving(true);
    try {
      const saved = await saveCodexQuickConfig(
        contextOverrideEnabled ? parsedContext : undefined,
        contextOverrideEnabled ? parsedCompact : undefined,
        contextOnly ? undefined : catalogEnabled,
        contextOnly ? undefined : models,
        contextOnly ? undefined : defaultModelId,
      );
      applyLoadedConfig(saved);
      setNotice(t('codex.modelProviders.quickConfig.saveSuccess'));
    } catch (err) {
      setError(
        getCodexExperimentalModelErrorMessage(t, err) ??
          t('codex.modelProviders.quickConfig.saveFailed', {
            error: String(err),
          }),
      );
    } finally {
      setSaving(false);
    }
  }, [
    applyLoadedConfig,
    catalogEnabled,
    compactLimit,
    contextWindow,
    contextOverrideEnabled,
    defaultModelId,
    loadedConfig,
    models,
    modelsError,
    setError,
    t,
  ]);

  const handleCatalogToggle = useCallback(async () => {
    if (catalogEnabled) {
      setCatalogEnabled(false);
      setError(null);
      return;
    }
    if (!loadedConfig?.experimental_model_catalog_available) return;
    const confirmed = await confirmDialog(
      t('codex.modelManagement.enableConfirmDescription'),
      {
        title: t('codex.modelManagement.enableConfirmTitle'),
        okLabel: t('codex.modelManagement.enableConfirmAction'),
        cancelLabel: t('common.cancel'),
        kind: 'warning',
      },
    );
    if (confirmed) {
      setCatalogEnabled(true);
      setError(null);
    }
  }, [catalogEnabled, loadedConfig, setError, t]);

  const unavailableMessage =
    loadedConfig?.experimental_model_catalog_unavailable_reason === 'catalog_conflict'
      ? t('codex.experimentalModelCatalog.unavailable.catalogConflict')
      : null;

  const handleOpenConfig = useCallback(async () => {
    if (opening) return;
    setOpening(true);
    setError(null);
    try {
      await openCodexConfigToml();
    } catch (err) {
      setError(
        t('codex.modelProviders.quickConfig.openFailed', {
          error: String(err),
        }),
      );
    } finally {
      setOpening(false);
    }
  }, [opening, setError, t]);

  return (
    <div className="modal-overlay">
      <div className="modal codex-quick-config-modal" ref={dialog} tabIndex={-1}
        role="dialog" aria-modal="true" aria-labelledby="codex-quick-config-title">
        <div className="modal-header">
          <h2 id="codex-quick-config-title">{t('codex.modelProviders.quickConfig.title')}</h2>
          <button className="modal-close" onClick={onClose} aria-label={t('common.close')}>
            <X />
          </button>
        </div>
        <div className="modal-body">
          <div className="codex-quick-config-card__path">
            <span>{t('codex.modelProviders.quickConfig.configPath')}</span>
            <code title={configPath}>{configPath}</code>
            <button
              className="btn btn-secondary"
              onClick={() => void handleOpenConfig()}
              disabled={opening || loading || saving}
              type="button"
            >
              <FolderOpen size={14} />
              {opening ? t('common.loading') : t('codex.modelProviders.quickConfig.openConfig')}
            </button>
          </div>

          <CodexContextManagementControl variant="settings" />
          <CodexModelInstructionsSetting />
          <CodexSubagentDefaultsSetting modelIds={models.map((model) => model.model_id)} />

          {loading ? (
            <div className="section-desc">{t('common.loading')}</div>
          ) : loadedConfig ? (
            <section className="codex-quick-config-section">
              <div className="codex-quick-config-section__heading">
                <h3>{t('codex.contextOverride.title')}</h3>
                <p>{t('codex.contextOverride.dialogDescription')}</p>
              </div>
              <CodexContextOverrideEditor
                enabled={contextOverrideEnabled}
                contextWindow={contextWindow}
                compactLimit={compactLimit}
                disabled={saving}
                validation={validation}
                onChange={(value) => {
                  setValidation(null);
                  setError(null);
                  setNotice(null);
                  setContextOverrideEnabled(value.enabled);
                  setContextWindow(value.contextWindow);
                  setCompactLimit(value.compactLimit);
                }}
              />
            </section>
          ) : null}

          {!loading && loadedConfig && (
            <div className="codex-quick-config-grid">
              <div className="codex-quick-config-field codex-quick-config-field--switch">
                <div className="codex-quick-config-field__copy">
                  <label>{t('codex.modelManagement.title')}</label>
                  <p>
                    {getCodexModelSourceDescription(t, loadedConfig, catalogEnabled)}
                  </p>
                  {unavailableMessage && (
                    <div className="codex-quick-config-field__error">
                      <CircleAlert size={14} />
                      <span>{unavailableMessage}</span>
                    </div>
                  )}
                </div>
                <button
                  type="button"
                  className={`btn ${catalogEnabled ? 'btn-outline' : 'btn-primary'}`}
                  onClick={() => void handleCatalogToggle()}
                  disabled={
                    saving ||
                    (!catalogEnabled && !loadedConfig.experimental_model_catalog_available)
                  }
                >
                  {catalogEnabled
                    ? t('codex.modelManagement.disable')
                    : t('codex.modelManagement.enable')}
                </button>
              </div>
              {catalogEnabled && (
                <CodexExperimentalModelEditor
                  models={models}
                  defaultModelId={defaultModelId}
                  resetModels={loadedConfig.experimental_model_catalog_reset_models}
                  resetDefaultModelId={
                    loadedConfig.experimental_model_catalog_reset_default_model_id ?? null
                  }
                  mode="summary"
                  onChange={(nextModels) => {
                    setModels(nextModels);
                    setError(null);
                  }}
                  onDefaultModelChange={setDefaultModelId}
                  onValidationChange={setModelsError}
                  disabled={saving}
                />
              )}
            </div>
          )}

          <ModalErrorMessage message={error} scrollKey={scrollKey} />
          {!error && (saving || notice) && (
            <div className={`add-status ${notice ? 'success' : ''}`} role="status">
              <Save size={14} />
              <span>{saving ? t('common.saving') : notice}</span>
            </div>
          )}
        </div>
        <div className="modal-footer">
          {onClose && (
            <button className="btn btn-secondary" type="button" onClick={onClose}>{t('common.close')}</button>
          )}
          <button
            className="btn btn-primary"
            onClick={() => void handleSave()}
            disabled={loading || saving || !loadedConfig}
            type="button"
          >
            <Save size={14} />
            {saving ? t('common.saving') : t('common.save')}
          </button>
        </div>
      </div>
    </div>
  );
}
