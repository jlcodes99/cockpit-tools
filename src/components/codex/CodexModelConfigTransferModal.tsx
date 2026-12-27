import { ArrowLeft, ChevronDown, Download, FileUp, Info, Loader2, X } from 'lucide-react';
import { useEffect, useRef, useState, type MouseEvent } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { open, save } from '@tauri-apps/plugin-dialog';
import { readTextFile, stat, writeTextFile } from '@tauri-apps/plugin-fs';
import { restartCodexLocalAccessSidecar } from '../../services/codexLocalAccessService';
import { listenSafely } from '../../utils/tauriEventListener';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { exportCodexModelConfig, importCodexModelConfig, previewCodexModelConfigImport } from '../../services/codexService';
import type { CodexExperimentalModelDefinition, CodexModelConfigImportPreview } from '../../types/codex';
import { codexModelConfigErrorKey } from '../../utils/codexModelConfig';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import './CodexModelConfigTransferModal.css';

interface Props {
  instanceId: string;
  onClose: () => void;
  onImported: (models: CodexExperimentalModelDefinition[], defaultModelId: string | null) => void;
}

export function CodexModelConfigTransferModal({ instanceId, onClose, onImported }: Props) {
  const { t } = useTranslation();
  const [jsonContent, setJsonContent] = useState('');
  const [strategy, setStrategy] = useState<'keep_existing' | 'replace'>('keep_existing');
  const [preview, setPreview] = useState<CodexModelConfigImportPreview | null>(null);
  const [busy, setBusy] = useState<'preview' | 'import' | 'export' | 'file' | 'reload' | null>(null);
  const [applyFailed, setApplyFailed] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const error = useModalErrorState();
  const inputRef = useRef<HTMLTextAreaElement | null>(null);
  const previewRef = useRef<HTMLDivElement | null>(null);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  // Ignore late read/preview responses after closing or changing the target.
  const generation = useRef(0);
  const mounted = useRef(true);
  const mutationInFlight = useRef(false);
  const applyWatch = useRef<{ revision: string; instanceId: string; generation: number } | null>(null);
  const applyErrorRevision = useRef<string | null>(null);
  useEscCloseTopmost(true, onClose, dialogRef);
  useModalFocusTrap(dialogRef, true);
  useModalScrollLock(true);
  useEffect(() => {
    if (!preview || !previewRef.current) return;
    const review = previewRef.current;
    review.focus({ preventScroll: true });
    const firstError = review.querySelector('tr.has-error');
    (firstError ?? review).scrollIntoView({ block: firstError ? 'center' : 'start' });
  }, [preview]);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; generation.current += 1; };
  }, []);
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listenSafely<{ instanceId: string; revision: string; error: string }>('codex-model-config-apply-error', ({ payload }) => {
      const watch = applyWatch.current;
      if (disposed || !mounted.current || !watch || watch.revision !== payload.revision
        || watch.instanceId !== payload.instanceId || watch.generation !== generation.current) return;
      applyErrorRevision.current = payload.revision;
      setApplyFailed(true); setNotice(null);
      error.report(t('codex.modelConfig.errors.apply', { error: payload.error }));
    }).then((stop) => { if (disposed) stop(); else unlisten = stop; }).catch((value) => {
      console.warn('[CodexModelConfig] Failed to listen for gateway application errors', value);
      if (!disposed && mounted.current) error.report(t('codex.modelConfig.errors.read'));
    });
    return () => { disposed = true; unlisten?.(); };
  }, [t, instanceId]);
  useEffect(() => {
    generation.current += 1;
    setBusy(null); setPreview(null); error.clear(); setFieldError(null); setNotice(null);
    applyWatch.current = null; applyErrorRevision.current = null; setApplyFailed(false);
  }, [instanceId]);
  const clear = () => { error.clear(); setFieldError(null); setNotice(null); };
  const invalidate = () => { generation.current += 1; setBusy(null); setPreview(null); clear();
    applyWatch.current = null; setApplyFailed(false); };
  const report = (value: unknown, fallback = 'invalid') => error.report(t(codexModelConfigErrorKey(value, fallback)));

  async function chooseFile() {
    clear(); setBusy('file'); const request = ++generation.current;
    try {
      const selected = await open({ multiple: false, filters: [{ name: 'JSON', extensions: ['json'] }] });
      if (!selected || Array.isArray(selected) || !mounted.current || request !== generation.current) return;
      const info = await stat(selected);
      if (!mounted.current || request !== generation.current) return;
      if (info.size > 4 * 1024 * 1024) throw new Error('MODEL_CONFIG_TOO_LARGE');
      const content = await readTextFile(selected);
      if (!mounted.current || request !== generation.current) return;
      setJsonContent(content); setPreview(null);
    } catch (value) { if (mounted.current && request === generation.current) report(value, 'read'); }
    finally { if (mounted.current && request === generation.current) setBusy(null); }
  }

  async function previewImport() {
    clear(); setPreview(null);
    if (!jsonContent.trim()) {
      setFieldError(t('codex.modelConfig.errors.json')); inputRef.current?.focus();
      inputRef.current?.scrollIntoView({ block: 'center' }); return;
    }
    setBusy('preview'); const request = ++generation.current;
    try {
      const result = await previewCodexModelConfigImport({ instanceId, jsonContent, conflictStrategy: strategy });
      if (!mounted.current || request !== generation.current) return;
      setPreview(result);
      if (result.errors.length) {
        error.report(t('codex.modelConfig.errors.validation'));
      }
    } catch (value) {
      if (!mounted.current || request !== generation.current) return;
      const key = codexModelConfigErrorKey(value);
      if (['json', 'fields', 'version', 'tooLarge'].some((suffix) => key.endsWith(`.${suffix}`))) {
        setFieldError(t(key)); inputRef.current?.focus(); inputRef.current?.scrollIntoView({ block: 'center' });
      } else report(value);
    } finally { if (mounted.current && request === generation.current) setBusy(null); }
  }

  async function commitImport() {
    if (!preview || preview.errors.length || mutationInFlight.current) return;
    clear(); setBusy('import'); mutationInFlight.current = true;
    const request = ++generation.current;
    applyWatch.current = { revision: preview.revision, instanceId, generation: request };
    applyErrorRevision.current = null; setApplyFailed(false);
    try {
      const result = await importCodexModelConfig({ instanceId, jsonContent, conflictStrategy: strategy, expectedRevision: preview.revision });
      if (!mounted.current || request !== generation.current) return;
      if (result.committed > 0) onImported(result.models, result.defaultModelId);
      if (applyErrorRevision.current !== preview.revision) setNotice(t('codex.modelConfig.imported', { count: result.committed }));
      setPreview(null);
    } catch (value) {
      if (!mounted.current || request !== generation.current) return;
      applyWatch.current = null; setPreview(null); report(value, 'write');
    } finally {
      mutationInFlight.current = false;
      if (mounted.current && request === generation.current) setBusy(null);
    }
  }

  async function retryGateway() {
    clear(); setBusy('reload'); const request = ++generation.current;
    applyWatch.current = null;
    try {
      await restartCodexLocalAccessSidecar();
      if (!mounted.current || request !== generation.current) return;
      setApplyFailed(false); setNotice(t('codex.localAccess.restartSuccess'));
    } catch (value) {
      if (!mounted.current || request !== generation.current) return;
      setApplyFailed(true); error.report(t('codex.modelConfig.errors.apply', { error: String(value) }));
    } finally { if (mounted.current && request === generation.current) setBusy(null); }
  }

  async function exportConfig() {
    clear(); setBusy('export'); const request = ++generation.current;
    try {
      const content = await exportCodexModelConfig(instanceId);
      if (!mounted.current || request !== generation.current) return;
      const target = await save({ defaultPath: 'codex-model-config.json', filters: [{ name: 'JSON', extensions: ['json'] }] });
      if (!target || !mounted.current || request !== generation.current) return;
      await writeTextFile(target, content);
      if (mounted.current && request === generation.current) setNotice(t('codex.modelConfig.exported'));
    } catch (value) { if (mounted.current && request === generation.current) report(value, 'write'); }
    finally { if (mounted.current && request === generation.current) setBusy(null); }
  }

  const changeCount = preview ? preview.added.length + preview.updated.length : 0;
  const canImport = preview !== null && preview.errors.length === 0 && changeCount > 0;
  const strategyLabel = strategy === 'replace' ? t('codex.modelConfig.replace') : t('codex.modelConfig.keepExisting');

  function returnToEditor() {
    invalidate();
    requestAnimationFrame(() => inputRef.current?.focus());
  }

  function handlePrimaryClick(event: MouseEvent<HTMLButtonElement>) {
    // Preview and confirmation share a button position. A second click in the
    // same double-click must not commit a preview that just finished loading.
    if (event.detail > 1) return;
    if (!preview) void previewImport();
    else if (canImport) void commitImport();
    else returnToEditor();
  }

  return createPortal(
    <div className="modal-overlay codex-model-config-overlay">
      <div ref={dialogRef} tabIndex={-1} className="modal codex-model-config-dialog"
        role="dialog" aria-modal="true" aria-labelledby="codex-model-config-title">
        <div className="modal-header">
          <h2 id="codex-model-config-title">{t('codex.modelConfig.title')}</h2>
          <button type="button" className="btn btn-secondary btn-sm codex-model-config-export"
            title={t('codex.modelConfig.description')} disabled={Boolean(busy)} onClick={() => void exportConfig()}>
            {busy === 'export' ? <Loader2 size={15} className="spin" /> : <Download size={15} />}
            {t('codex.modelConfig.export')}
          </button>
          <button type="button" className="modal-close" onClick={onClose} aria-label={t('common.close')}>
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">
          {preview ? (
            <div ref={previewRef} className="codex-model-config-preview" tabIndex={-1}
              role="region" aria-labelledby="codex-model-config-review">
              <div className="codex-model-config-heading">
                <h3 id="codex-model-config-review">{t('codex.modelConfig.reviewTitle')}</h3>
                <span>{t('codex.modelConfig.strategy')} · {strategyLabel}</span>
              </div>
              <div className="codex-model-config-counts" role="status">
                <span>{t('codex.modelConfig.actions.added')} <b>{preview.added.length}</b></span>
                <span>{t('codex.modelConfig.actions.updated')} <b>{preview.updated.length}</b></span>
                <span>
                  {t('codex.modelConfig.actions.skipped')} <b>{preview.skipped.length}</b>
                  {preview.conflicts.length > 0 && (
                    <span className="codex-model-config-conflict"> ({t('codex.modelConfig.actions.conflict')} {preview.conflicts.length})</span>
                  )}
                </span>
                {preview.errors.length > 0 && (
                  <span className="codex-model-config-error">{t('codex.modelConfig.actions.error')} <b>{preview.errors.length}</b></span>
                )}
              </div>
              {canImport && (
                <div className="codex-model-config-impact">
                  <p>{t('codex.modelConfig.importHint')}</p>
                  <p>{t('codex.modelConfig.closeHint')}</p>
                </div>
              )}
              {!preview.errors.length && !changeCount && <p role="status">{t('codex.modelConfig.noChanges')}</p>}
              {preview.entries.length > 0 && (
                <table aria-labelledby="codex-model-config-review">
                  <thead>
                    <tr>
                      <th scope="col">{t('codex.modelConfig.section')}</th>
                      <th scope="col">{t('codex.modelConfig.item')}</th>
                      <th scope="col">{t('codex.modelConfig.result')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {preview.entries.map((entry, index) => (
                      <tr key={`${entry.section}-${entry.id}-${index}`} className={entry.action === 'error' ? 'has-error' : ''}>
                        <td>{t(`codex.modelConfig.sections.${entry.section}`)}</td>
                        <td><code dir="auto">{entry.id}</code></td>
                        <td data-result={entry.action}>
                          {t(`codex.modelConfig.actions.${entry.action}`)}
                          {entry.action === 'conflict' && <> · {t('codex.modelConfig.keepExisting')}</>}
                          {entry.errorCode && <small>{t(codexModelConfigErrorKey(entry.errorCode))}</small>}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
          ) : (
            <>
              <div className="codex-model-config-field">
                <div className="codex-model-config-heading">
                  <label htmlFor="codex-model-config-input">{t('codex.modelConfig.jsonLabel')}</label>
                  <button type="button" className="btn btn-secondary btn-sm" disabled={Boolean(busy)} onClick={() => void chooseFile()}>
                    {busy === 'file' ? <Loader2 size={15} className="spin" /> : <FileUp size={15} />}
                    {t('codex.modelConfig.file')}
                  </button>
                </div>
                <textarea id="codex-model-config-input" ref={inputRef} dir="auto" rows={6} value={jsonContent}
                  placeholder={t('codex.modelConfig.placeholder')} spellCheck={false}
                  aria-invalid={Boolean(fieldError)} aria-describedby={fieldError ? 'codex-model-config-error' : undefined}
                  onChange={(event) => { invalidate(); setJsonContent(event.target.value); }} />
                {fieldError && (
                  <span id="codex-model-config-error" className="codex-model-config-error" role="alert">{fieldError}</span>
                )}
              </div>
              <div className="codex-model-config-strategy">
                <span>{t('codex.modelConfig.strategy')}</span>
                <SingleSelectDropdown variant="compact" value={strategy} options={[
                  { value: 'keep_existing', label: t('codex.modelConfig.keepExisting') },
                  { value: 'replace', label: t('codex.modelConfig.replace') },
                ]} disabled={Boolean(busy)} ariaLabel={t('codex.modelConfig.strategy')}
                  onChange={(value) => { invalidate(); setStrategy(value as typeof strategy); }} />
                <small>{t(strategy === 'replace' ? 'codex.modelConfig.replaceHint' : 'codex.modelConfig.strategyHint')}</small>
              </div>
              <details className="codex-model-config-help" onToggle={event => {
                if (event.currentTarget.open) event.currentTarget.scrollIntoView({ block: 'nearest' });
              }}>
                <summary>
                  <Info size={16} aria-hidden="true" />
                  <span>{t('codex.modelConfig.help')}</span>
                  <ChevronDown size={16} aria-hidden="true" />
                  <span className="codex-model-config-scope">{t('codex.modelConfig.importHint')}</span>
                </summary>
                <p>{t('codex.modelConfig.behaviorHint')}</p>
                <p>{t('codex.modelConfig.closeHint')}</p>
                <p>{t('codex.modelConfig.description')}</p>
              </details>
            </>
          )}
        </div>

        <div className="codex-model-config-feedback">
          <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
          {applyFailed && (
            <button type="button" className="btn btn-secondary btn-sm" disabled={Boolean(busy)} onClick={() => void retryGateway()}>
              {t('codex.localAccess.restartAction')}
            </button>
          )}
          {notice && <p role="status">{notice}</p>}
        </div>
        <div className="modal-footer">
          {canImport ? (
            <button type="button" className="btn btn-secondary" disabled={Boolean(busy)} onClick={returnToEditor}>
              <ArrowLeft size={15} />{t('codex.modelConfig.editImport')}
            </button>
          ) : (
            <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.cancel')}</button>
          )}
          <button type="button" className="btn btn-primary" disabled={Boolean(busy)} onClick={handlePrimaryClick}>
            {(busy === 'preview' || busy === 'import') && <Loader2 size={15} className="spin" />}
            {!preview
              ? t(busy === 'preview' ? 'codex.modelConfig.previewLoading' : 'codex.modelConfig.preview')
              : canImport
                ? t(busy === 'import' ? 'codex.modelConfig.importLoading' : 'codex.modelConfig.import')
                : t('codex.modelConfig.editImport')}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
