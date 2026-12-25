import { Check, Copy, Download, Eye, EyeOff, FolderOpen, X } from 'lucide-react';
import { type ReactNode, useId, useMemo, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { ModalErrorMessage } from './ModalErrorMessage';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';

const MAX_PREVIEW_LENGTH = 300 * 1024;

import type { AccountExportStatus } from '../hooks/useExportJsonModal';

interface ExportJsonModalProps {
  batch?: AccountExportStatus;
  isOpen: boolean;
  active?: boolean;
  title: string;
  jsonContent: string;
  customContent?: ReactNode;
  errorMessage?: string | null;
  errorScrollKey?: string | number;
  hidden: boolean;
  copied: boolean;
  saving: boolean;
  savedPath: string | null;
  canOpenSavedDirectory: boolean;
  pathCopied: boolean;
  toolbarContent?: ReactNode;
  onClose: () => void;
  onToggleHidden: () => void;
  onCopyJson: () => Promise<void>;
  onSaveJson: () => Promise<void>;
  onOpenSavedDirectory: () => Promise<void>;
  onCopySavedPath: () => Promise<void>;
}

function maskStringValue(value: string): string {
  const length = value.length;
  if (length <= 0) return value;
  if (length <= 2) return '*'.repeat(length);
  if (length === 3) return `${value.slice(0, 1)}*${value.slice(-1)}`;
  if (length === 4) return `${value.slice(0, 1)}**${value.slice(-1)}`;
  return `${value.slice(0, 2)}***${value.slice(-2)}`;
}

function maskJsonValues(value: unknown): unknown {
  if (typeof value === 'string') {
    return maskStringValue(value);
  }

  if (Array.isArray(value)) {
    return value.map((item) => maskJsonValues(item));
  }

  if (value && typeof value === 'object') {
    const result: Record<string, unknown> = {};
    for (const [key, item] of Object.entries(value as Record<string, unknown>)) {
      result[key] = maskJsonValues(item);
    }
    return result;
  }

  return value;
}

function maskJsonPreviewContent(jsonContent: string): string {
  if (!jsonContent) return '';
  try {
    const parsed = JSON.parse(jsonContent) as unknown;
    const masked = maskJsonValues(parsed);
    return JSON.stringify(masked, null, 2);
  } catch {
    return jsonContent.replace(/[^\s]/g, '*');
  }
}

export function ExportJsonPreview({
  jsonContent,
  hidden,
  className = 'export-json-textarea',
}: {
  jsonContent: string;
  hidden: boolean;
  className?: string;
}) {
  const { t } = useTranslation();
  const previewNoteId = useId();
  const maskedContent = useMemo(() => maskJsonPreviewContent(jsonContent), [jsonContent]);
  const previewContent = hidden ? maskedContent : jsonContent;
  const previewTruncated = previewContent.length > MAX_PREVIEW_LENGTH;
  // Avoid leaving half of a surrogate pair at the end of the preview.
  const displayedPreview = previewTruncated
    ? previewContent.slice(0, MAX_PREVIEW_LENGTH).replace(/[\uD800-\uDBFF]$/, '')
    : previewContent;

  return (
    <>
      {previewTruncated && (
        <p id={previewNoteId} className="export-json-preview-note">
          {t('common.previewTruncated')}
        </p>
      )}
      <textarea
        className={className}
        aria-describedby={previewTruncated ? previewNoteId : undefined}
        readOnly
        spellCheck={false}
        value={displayedPreview}
      />
    </>
  );
}

function ExportSummary({ batch, saving }: { batch: AccountExportStatus; saving: boolean }) {
  const { t } = useTranslation();
  const failed = batch.failedIds.length;
  const excluded = batch.excludedIds.length;
  return (
    <div className="export-json-summary">
      <div className="export-json-summary-line">
        <span role="status" className={failed ? 'text-danger' : 'text-muted'}>
          {t('common.accountExport.summary', {
            total: batch.requestedIds.length, exported: batch.exported, excluded, failed,
          })}
        </span>
        {failed > 0 && (
          <button type="button" className="btn btn-secondary btn-sm"
            disabled={batch.retrying || saving} onClick={() => void batch.retry()}>
            {t(batch.retrying ? 'common.loading' : 'common.accountExport.retry')}
          </button>
        )}
      </div>
      {failed > 0 && (
        <div className="export-json-issues" role="alert">
          <strong>{t('common.accountExport.unreadable')}</strong>
          <span>{batch.failedIds.join(', ')}</span>
        </div>
      )}
      {excluded > 0 && (
        <div className="export-json-issues">
          <strong>{t('common.accountExport.excluded')}</strong>
          <span>{batch.excludedIds.join(', ')}</span>
        </div>
      )}
      <ModalErrorMessage message={batch.retryFailed ? t('common.accountExport.retryFailed') : null} />
    </div>
  );
}

export function ExportJsonModal(props: ExportJsonModalProps) {
  const {
    isOpen,
    batch,
    active = true,
    title,
    jsonContent,
    customContent,
    errorMessage,
    errorScrollKey,
    hidden,
    copied,
    saving,
    savedPath,
    canOpenSavedDirectory,
    pathCopied,
    toolbarContent,
    onClose,
    onToggleHidden,
    onCopyJson,
    onSaveJson,
    onOpenSavedDirectory,
    onCopySavedPath,
  } = props;
  const { t } = useTranslation();
  const dialog = useRef<HTMLDivElement>(null);
  const titleId = useId();
  useEscCloseTopmost(isOpen && active, onClose, dialog);
  useModalFocusTrap(dialog, isOpen, true, active);

  if (!isOpen) return null;

  return (
    <div className="modal-overlay">
      <div className="modal export-json-modal" ref={dialog} tabIndex={-1}
        role="dialog" aria-modal="true" aria-labelledby={titleId}
        onClick={(event) => event.stopPropagation()}>
        <div className="modal-header">
          <h2 id={titleId}>{title}</h2>
          <button className="modal-close" onClick={onClose} aria-label={t('common.close', '关闭')}>
            <X />
          </button>
        </div>

        <div className="modal-body export-json-modal-body">
          {batch && <ExportSummary batch={batch} saving={saving} />}
          {batch?.exported === 0 ? null : <>
            {toolbarContent ? (
              <div className="export-json-toolbar">
                {toolbarContent}
              </div>
            ) : null}
            <ModalErrorMessage message={errorMessage} scrollKey={errorScrollKey} />
            {customContent ? (
              customContent
            ) : (
              <>
                <div className="export-json-actions">
                  <button className="btn btn-secondary btn-sm" onClick={onToggleHidden}>
                    {hidden ? <Eye size={14} /> : <EyeOff size={14} />}
                    {hidden ? t('common.preview', '预览') : t('common.close', '关闭')}
                  </button>
                  <button className="btn btn-secondary btn-sm" onClick={onCopyJson}>
                    {copied ? <Check size={14} /> : <Copy size={14} />}
                    {copied ? t('common.success', '成功') : t('common.copy', '复制')}
                  </button>
                  <button className="btn btn-primary btn-sm" onClick={onSaveJson} disabled={saving}>
                    <Download size={14} />
                    {saving ? t('common.loading', '加载中...') : t('settings.about.download', 'Download')}
                  </button>
                </div>

                <ExportJsonPreview jsonContent={jsonContent} hidden={hidden} />

                {savedPath && (
                  <div className="export-json-path-box">
                    <div className="export-json-path-title">{t('instances.labels.path', '目录')}</div>
                    <div className="export-json-path-value">{savedPath}</div>
                    <div className="export-json-path-actions">
                      <button
                        className="btn btn-secondary btn-sm"
                        onClick={onOpenSavedDirectory}
                        disabled={!canOpenSavedDirectory}
                      >
                        <FolderOpen size={14} />
                        {t('instances.actions.openFolder', '打开文件夹')}
                      </button>
                      <button className="btn btn-secondary btn-sm" onClick={onCopySavedPath}>
                        {pathCopied ? <Check size={14} /> : <Copy size={14} />}
                        {pathCopied ? t('common.success', '成功') : t('common.copy', '复制')}
                      </button>
                    </div>
                  </div>
                )}
              </>
            )}
          </>}
        </div>
      </div>
    </div>
  );
}
