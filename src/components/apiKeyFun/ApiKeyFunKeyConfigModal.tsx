import { DialogFrame } from '../DialogFrame';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../../utils/privacy';
import { relayRoute } from '../../utils/apikeyFunLinks';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, Copy, Eye, EyeOff, RefreshCw } from 'lucide-react';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import {
  APIKEY_FUN_CLIENT_LABELS,
  APIKEY_FUN_FAMILIES,
  buildApiKeyFunClientPreview,
  detectApiKeyFunPlatform,
  resolveApiKeyFunFamily,
  resolveDefaultModel,
  isApiKeyFunGeminiModel,
  resolveApiKeyFunGeminiModel,
  type ApiKeyFunClientId,
  type ApiKeyFunFamily,
  type ApiKeyFunFamilyPreset,
} from '../../utils/apikeyFunClientConfigs';
import { applyApiKeyFunGeminiCliEnv } from '../../services/apiKeyFunGeminiCli';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import './ApiKeyFunKeyConfigModal.css';

export interface ApiKeyFunKeyConfigModalProps {
  endpoint: string;
  keyName: string;
  apiKey: string;
  models: readonly string[];
  modelsLoading: boolean;
  onClose: () => void;
}

const ALL_CLIENTS: ApiKeyFunClientId[] = [
  'codex_app',
  'codex_cli',
  'claude_code',
  'claude_desktop',
];

/** 中转站「使用密钥」弹窗：按分组渲染客户端配置，支持一键写入本机。 */
export function ApiKeyFunKeyConfigModal({
  keyName,
  endpoint,
  apiKey,
  models,
  modelsLoading,
  onClose,
}: ApiKeyFunKeyConfigModalProps) {
  const { t } = useTranslation();
  const label = maskSensitiveValue(keyName, isPrivacyModeEnabledByDefault());
  const platform = useMemo(() => detectApiKeyFunPlatform(), []);
  const detectedFamily = useMemo<ApiKeyFunFamilyPreset | null>(
    () => resolveApiKeyFunFamily(models),
    [models],
  );
  const [familyId, setFamilyId] = useState<ApiKeyFunFamily | ''>('');
  const family = useMemo<ApiKeyFunFamilyPreset | null>(() => {
    if (familyId) {
      return APIKEY_FUN_FAMILIES.find((item) => item.id === familyId) ?? null;
    }
    return detectedFamily;
  }, [detectedFamily, familyId]);
  const availableClients = useMemo<ApiKeyFunClientId[]>(
    () => (family ? [...family.clients] : ALL_CLIENTS),
    [family],
  );
  const [client, setClient] = useState<ApiKeyFunClientId>('codex_app');
  useEffect(() => {
    if (availableClients.length === 0) return;
    if (!availableClients.includes(client)) {
      setClient(availableClients[0]);
    }
  }, [availableClients, client]);

  const [model, setModel] = useState('');
  useEffect(() => {
    if (!family) return;
    setModel(family.id === 'gemini'
      ? resolveApiKeyFunGeminiModel(models) ?? family.fallbackModel
      : resolveDefaultModel(family, models));
  }, [family, models]);

  const [copiedLabel, setCopiedLabel] = useState<string | null>(null);

  const blocks = useMemo(() => {
    if (!family) return [];
    const input = { family, endpoint, client, model: model || family.fallbackModel, platform };
    // Render the same template with a placeholder. Escaped shell / JSON secrets may not match a text replacement.
    const masked = buildApiKeyFunClientPreview({ ...input, apiKey: '••••••••' });
    return buildApiKeyFunClientPreview({ ...input, apiKey }).blocks.map((block, index) => ({
      ...block, masked: masked.blocks[index].text,
    }));
  }, [apiKey, client, endpoint, family, model, platform]);

  const [revealed, setRevealed] = useState<(typeof blocks)[number] | null>(null);
  const modelOptions = useMemo(
    () =>
      [...models]
        .map((item) => item.trim())
        .filter((id) => id && (family?.id !== 'gemini' || isApiKeyFunGeminiModel(id)))
        .map((item) => ({ value: item, label: item })),
    [family, models],
  );

  const [writing, setWriting] = useState(false);
  const [appliedModel, setAppliedModel] = useState('');
  const error = useModalErrorState();
  const copyId = useRef(0);
  const resetTimer = useRef<number | undefined>(undefined);
  useEffect(() => {
    setRevealed(null);
    setCopiedLabel(null);
    error.clear();
    return () => {
      copyId.current++;
      window.clearTimeout(resetTimer.current);
    };
  }, [blocks, error.clear]);

  const canApplyGemini = family?.id === 'gemini' && client === 'gemini_cli'
    && modelOptions.some((option) => option.value === model);

  const applyGemini = async () => {
    if (!canApplyGemini || writing) return;
    setWriting(true);
    error.clear();
    setAppliedModel('');
    try {
      await applyApiKeyFunGeminiCliEnv({ apiKey, model, mainland: relayRoute(endpoint) === 'mainland' });
      setAppliedModel(model);
    } catch (cause) {
      error.report(t('apiKeyFun.keyManager.addToGeminiCliFailed', {
        error: cause instanceof Error ? cause.message : String(cause),
      }));
    } finally {
      setWriting(false);
    }
  };

  const handleCopy = async (label: string, text: string) => {
    const id = ++copyId.current;
    error.clear();
    window.clearTimeout(resetTimer.current);
    setCopiedLabel(null);
    try {
      await navigator.clipboard.writeText(text);
      if (id !== copyId.current) return;
      setCopiedLabel(label);
      resetTimer.current = window.setTimeout(() => setCopiedLabel(null), 1600);
    } catch {
      if (id === copyId.current) error.report(t('common.shared.export.copyFailed'));
    }
  };

  return (
    <div className="modal-overlay apikey-fun-config-overlay" role="presentation">
      <DialogFrame className="modal-content apikey-fun-config-modal" onClose={onClose}
        title={t('apiKeyFun.config.title')}>
        <div className="modal-body apikey-fun-config-body">
          <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
          {modelsLoading && !family ? (
            <div className="apikey-fun-config-loading">
              <RefreshCw size={18} className="loading-spinner" />
              <strong>{t('apiKeyFun.models.loading', '读取中')}</strong>
              <span>{t('apiKeyFun.models.loadingDesc', '正在从当前 API Key 读取模型列表...')}</span>
            </div>
          ) : (
          <>
          <div className="apikey-fun-config-meta">
            {label && <strong className="workspace-truncate" title={label}>{label}</strong>}
            <span className="apikey-fun-config-inline-field">
              {detectedFamily ? (
                <span className="apikey-fun-config-detected">
                  {detectedFamily.label}
                </span>
              ) : (
                <SingleSelectDropdown
                  className="apikey-fun-config-select"
                  ariaLabel={t('apiKeyFun.config.family')}
                  value={familyId}
                  options={APIKEY_FUN_FAMILIES.map((item) => ({ value: item.id, label: item.label }))}
                  placeholder={t('apiKeyFun.config.family', '分组')}
                  onChange={(value) => setFamilyId(value as ApiKeyFunFamily)}
                />
              )}
            </span>
            <span className="apikey-fun-config-divider" aria-hidden="true" />
            <span className="apikey-fun-config-inline-field">
              <span className="apikey-fun-config-inline-label">
                {t('apiKeyFun.models.title', '可用模型')}
              </span>
              {modelOptions.length > 0 ? (
                <SingleSelectDropdown
                  className="apikey-fun-config-select"
                  ariaLabel={t('apiKeyFun.models.title')}
                  value={model}
                  options={modelOptions}
                  placeholder={t('apiKeyFun.models.title', '可用模型')}
                  disabled={writing}
                  onChange={(value) => { error.clear(); setAppliedModel(''); setModel(value); }}
                />
              ) : (
                <span className="apikey-fun-config-detected">
                  {modelsLoading
                    ? t('apiKeyFun.models.loading', '读取中')
                    : family?.fallbackModel ?? '-'}
                </span>
              )}
            </span>
          </div>

          {family && availableClients.length === 0 ? (
            <div className="apikey-fun-config-empty">
              {t('apiKeyFun.config.unsupportedGroup', {
                defaultValue: 'Cockpit Tools 暂无适用于 APIKEY.FUN {{family}} 接口的客户端配置模板。可以在支持该接口的客户端里手动配置。',
                family: family.label,
              })}
            </div>
          ) : (
            <>
              <nav className="apikey-fun-config-clients" aria-label={t('apiKeyFun.toolsTitle', '一键写入客户端')}>
                {availableClients.map((item) => (
                  <button
                    key={item}
                    type="button"
                    className={`apikey-fun-config-client ${client === item ? 'active' : ''}`}
                    aria-pressed={client === item}
                    onClick={() => setClient(item)}
                  >
                    {APIKEY_FUN_CLIENT_LABELS[item]}
                  </button>
                ))}
              </nav>

              <div className="apikey-fun-config-blocks">
                {blocks.map(block => {
                  const visible = revealed === block;
                  const revealLabel = t(visible ? 'codex.api.hideApiKey' : 'codex.api.showApiKey');
                  return (
                    <section className="apikey-fun-config-block" key={block.label}>
                      <header>
                        <span dir="ltr" title={block.label}>{block.label}</span>
                        {block.masked !== block.text && (
                          <button type="button" className="btn btn-secondary btn-sm" title={revealLabel} aria-label={revealLabel}
                            aria-pressed={visible} onClick={() => setRevealed(visible ? null : block)}>
                            {visible ? <EyeOff size={14} /> : <Eye size={14} />}
                          </button>
                        )}
                        <button type="button" className="btn btn-secondary btn-sm"
                          aria-label={t('common.copy') + ' · ' + block.label}
                          onClick={() => void handleCopy(block.label, block.text)}>
                          {copiedLabel === block.label ? <Check size={14} /> : <Copy size={14} />}
                          {copiedLabel === block.label ? t('common.copied') : t('common.copy')}
                        </button>
                      </header>
                      <pre dir="ltr" className={`apikey-fun-config-code language-${block.language}`}>{visible ? block.text : block.masked}</pre>
                    </section>
                  );
                })}
              </div>
            </>
          )}
          </>
          )}
        </div>
        <footer className="modal-footer">
          <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.close')}</button>
          {canApplyGemini && (
            <button type="button" className="btn btn-primary" disabled={writing || appliedModel === model}
              onClick={() => void applyGemini()}>
              {writing ? t('apiKeyFun.apply.applying') : appliedModel === model
                ? t('apiKeyFun.keyManager.geminiCliAdded') : t('apiKeyFun.keyManager.addToGeminiCli')}
            </button>
          )}
        </footer>
      </DialogFrame>
    </div>
  );
}
