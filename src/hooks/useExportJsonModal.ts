import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { save } from '@tauri-apps/plugin-dialog';
import { openPath } from '@tauri-apps/plugin-opener';
import { invoke } from '@tauri-apps/api/core';
import { presentWindowsOperationError } from '../utils/windowsOperationDialog';

import { mergeAccountExport, type AccountExport, type AccountExportLoader } from '../services/accountExport';

export interface AccountExportStatus extends Omit<AccountExport, 'json'> {
  retry: () => Promise<void>;
  retrying: boolean;
  retryFailed: boolean;
}

interface UseExportJsonModalOptions {
  exportFilePrefix: string;
  exportJsonByIds: AccountExportLoader;
  formatJson?: (raw: string) => string;
  onError?: (error: unknown) => void;
}

interface UseExportJsonModalReturn {
  batch?: AccountExportStatus;
  preparing: boolean;
  showModal: boolean;
  jsonContent: string;
  hidden: boolean;
  copied: boolean;
  saving: boolean;
  savedPath: string | null;
  savedDirectory: string | null;
  canOpenSavedDirectory: boolean;
  pathCopied: boolean;
  startExport: (ids: string[], fileNameBase?: string) => Promise<void>;
  closeModal: () => void;
  toggleHidden: () => void;
  copyJson: () => Promise<void>;
  saveJson: () => Promise<void>;
  openSavedDirectory: () => Promise<void>;
  copySavedPath: () => Promise<void>;
  resolveDefaultExportPath: (fileName: string) => Promise<string>;
  saveJsonFile: (json: string, defaultFileName: string) => Promise<string | null>;
}

const JSON_EXTENSION_REGEX = /\.json$/i;
const INVALID_FILE_CHARS_REGEX = /[<>:"/\\|?*\x00-\x1F]/g;

function sanitizeFileBaseName(input: string | undefined, fallback: string): string {
  const raw = (input || '').trim().replace(JSON_EXTENSION_REGEX, '');
  const normalized = raw
    .replace(INVALID_FILE_CHARS_REGEX, '_')
    .replace(/\s+/g, '_')
    .replace(/_+/g, '_')
    .replace(/^_+|_+$/g, '');
  return normalized || fallback;
}

function buildExportFileName(baseName: string): string {
  const date = new Date().toISOString().slice(0, 10);
  return `${baseName}_${date}.json`;
}

function getDirectoryPath(filePath: string): string {
  const slashIndex = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'));
  if (slashIndex <= 0) {
    return filePath;
  }
  return filePath.slice(0, slashIndex);
}

export function useExportJsonModal(options: UseExportJsonModalOptions): UseExportJsonModalReturn {
  const { exportFilePrefix, exportJsonByIds, formatJson, onError } = options;

  const [preparing, setPreparing] = useState(false);
  const [showModal, setShowModal] = useState(false);
  const [rawJson, setJsonContent] = useState('');
  const jsonContent = useMemo(() => formatJson ? formatJson(rawJson) : rawJson, [formatJson, rawJson]);
  const [hidden, setHidden] = useState(true);
  const [copied, setCopied] = useState(false);
  const [saving, setSaving] = useState(false);
  const [savedPath, setSavedPath] = useState<string | null>(null);
  const [downloadsDir, setDownloadsDir] = useState<string | null>(null);
  const [pathCopied, setPathCopied] = useState(false);
  const [defaultFileName, setDefaultFileName] = useState(() => buildExportFileName(exportFilePrefix));
  const exportRequestRef = useRef(0);
  const [report, setReport] = useState<Omit<AccountExport, 'json'>>();
  const [retryFailed, setRetryFailed] = useState(false);
  const retryingRequest = useRef<number | null>(null);

  const acceptExport = useCallback((result: AccountExport | string) => {
    if (typeof result === 'string') {
      setReport(undefined);
      setJsonContent(result);
    } else {
      const { json, ...status } = result;
      setReport(status);
      setJsonContent(status.exported ? json : '');
    }
    setHidden(true);
    setCopied(false);
    setSavedPath(null);
    setPathCopied(false);
  }, []);


  const resolveDefaultExportPath = useCallback(async (fileName: string) => {
    const userAgent = navigator.userAgent.toLowerCase();
    if (!userAgent.includes('mac')) return fileName;
    try {
      const dir = await invoke<string>('get_downloads_dir');
      if (!dir) return fileName;
      const normalized = dir.endsWith('/') ? dir.slice(0, -1) : dir;
      return `${normalized}/${fileName}`;
    } catch (error) {
      console.error('获取下载目录失败:', error);
      return fileName;
    }
  }, []);

  const loadDownloadsDir = useCallback(async () => {
    try {
      const dir = await invoke<string>('get_downloads_dir');
      if (!dir) return null;
      const normalized = dir.replace(/\\/g, '/').replace(/\/+$/, '');
      setDownloadsDir(normalized);
      return normalized;
    } catch (error) {
      console.error('获取下载目录失败:', error);
      return null;
    }
  }, []);

  const saveJsonFile = useCallback(
    async (json: string, fileName: string) => {
      const defaultPath = await resolveDefaultExportPath(fileName);
      const filePath = await save({
        defaultPath,
        filters: [{ name: 'JSON', extensions: ['json'] }],
      });
      if (!filePath) return null;
      const writeFile = async () => {
        await invoke('save_text_file', { path: filePath, content: json });
      };
      try {
        await writeFile();
      } catch (error) {
        if (
          presentWindowsOperationError({
            error,
            operation: 'write_file',
            target: filePath,
            retry: writeFile,
            onResolved: () => {
              setSavedPath(filePath);
              setPathCopied(false);
            },
          })
        ) {
          return null;
        }
        throw error;
      }
      return filePath;
    },
    [resolveDefaultExportPath],
  );

  const startExport = useCallback(
    async (ids: string[], fileNameBase?: string) => {
      if (!ids.length) return;
      const request = ++exportRequestRef.current;
      setPreparing(true);
      try {
        if (!downloadsDir) {
          await loadDownloadsDir();
        }
        if (request !== exportRequestRef.current) return;
        const json = await exportJsonByIds(ids, true);
        if (request !== exportRequestRef.current) return;
        const safeBaseName = sanitizeFileBaseName(fileNameBase, exportFilePrefix);
        setDefaultFileName(buildExportFileName(safeBaseName));
        acceptExport(json);
        setRetryFailed(false);
        setShowModal(true);
      } catch (error) {
        if (request === exportRequestRef.current) onError?.(error);
      } finally {
        if (request === exportRequestRef.current) setPreparing(false);
      }
    },
    [acceptExport, downloadsDir, exportFilePrefix, exportJsonByIds, loadDownloadsDir, onError],
  );

  const retry = useCallback(async () => {
    const request = exportRequestRef.current;
    if (!report?.failedIds.length || preparing || saving || retryingRequest.current === request) return;
    retryingRequest.current = request;
    setRetryFailed(false);
    setPreparing(true);
    try {
      const fresh = await exportJsonByIds(report.failedIds, true);
      if (request !== exportRequestRef.current) return;
      if (typeof fresh === 'string') throw new Error('EXPORT_INCOMPLETE_REPORT');
      acceptExport(mergeAccountExport({ ...report, json: rawJson || '[]' }, fresh));
    } catch {
      if (request === exportRequestRef.current) setRetryFailed(true);
    } finally {
      if (retryingRequest.current === request) retryingRequest.current = null;
      if (request === exportRequestRef.current) setPreparing(false);
    }
  }, [acceptExport, exportJsonByIds, rawJson, preparing, report, saving]);

  const closeModal = useCallback(() => {
    exportRequestRef.current += 1;
    setPreparing(false);
    setSaving(false);
    setShowModal(false);
    setReport(undefined);
    if (formatJson) setJsonContent('');
    setHidden(true);
    setCopied(false);
  }, [formatJson]);

  useEffect(() => {
    setCopied(false);
    setSavedPath(null);
    setPathCopied(false);
  }, [formatJson]);

  const toggleHidden = useCallback(() => {
    setHidden((prev) => !prev);
  }, []);

  const copyJson = useCallback(async () => {
    if (!jsonContent) return;
    const request = exportRequestRef.current;
    try {
      await navigator.clipboard.writeText(jsonContent);
      if (request !== exportRequestRef.current) return;
      setCopied(true);
      window.setTimeout(() => {
        if (request === exportRequestRef.current) setCopied(false);
      }, 1200);
    } catch (error) {
      if (request === exportRequestRef.current) onError?.(error);
    }
  }, [jsonContent, onError]);

  const saveJson = useCallback(async () => {
    if (!jsonContent || saving) return;
    const request = exportRequestRef.current;
    setSaving(true);
    try {
      const filePath = await saveJsonFile(jsonContent, defaultFileName);
      if (request !== exportRequestRef.current) return;
      if (filePath) {
        setSavedPath(filePath);
        setPathCopied(false);
      }
    } catch (error) {
      if (request === exportRequestRef.current) onError?.(error);
    } finally {
      if (request === exportRequestRef.current) setSaving(false);
    }
  }, [defaultFileName, jsonContent, onError, saveJsonFile, saving]);

  const savedDirectory = useMemo(() => {
    if (!savedPath) return null;
    return getDirectoryPath(savedPath);
  }, [savedPath]);

  const canOpenSavedDirectory = useMemo(() => {
    if (!savedDirectory || !downloadsDir) return false;
    const normalizedSaved = savedDirectory.replace(/\\/g, '/').replace(/\/+$/, '');
    return normalizedSaved === downloadsDir || normalizedSaved.startsWith(`${downloadsDir}/`);
  }, [downloadsDir, savedDirectory]);

  const openSavedDirectory = useCallback(async () => {
    if (!savedDirectory || !canOpenSavedDirectory) return;
    try {
      await openPath(savedDirectory);
    } catch (error) {
      onError?.(error);
    }
  }, [canOpenSavedDirectory, onError, savedDirectory]);

  const copySavedPath = useCallback(async () => {
    if (!savedPath) return;
    try {
      await navigator.clipboard.writeText(savedPath);
      setPathCopied(true);
      window.setTimeout(() => setPathCopied(false), 1200);
    } catch (error) {
      onError?.(error);
    }
  }, [onError, savedPath]);

  return {
    batch: report && { ...report, retry, retrying: preparing, retryFailed },
    preparing,
    showModal,
    jsonContent,
    hidden,
    copied,
    saving,
    savedPath,
    savedDirectory,
    canOpenSavedDirectory,
    pathCopied,
    startExport,
    closeModal,
    toggleHidden,
    copyJson,
    saveJson,
    openSavedDirectory,
    copySavedPath,
    resolveDefaultExportPath,
    saveJsonFile,
  };
}
