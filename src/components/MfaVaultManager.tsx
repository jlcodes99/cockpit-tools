import { type ChangeEvent, type ClipboardEvent, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  AlertCircle, ArrowDown, ArrowUp, ArrowUpDown, Bookmark, Check, ChevronLeft, ChevronRight,
  Copy, Download, History, Info, Loader2, Pencil, QrCode, Save, ScanLine, Search, ShieldCheck,
  Trash2, Upload, X,
} from 'lucide-react';
import { ResultSegments } from './workspace/features/ResultSegments';
import { SecretValue } from './workspace/features/SecretValue';
import { useClipboardFeedback } from '../hooks/useClipboardFeedback';
import { useMfaSecond } from '../hooks/useMfaCountdown';
import { saveExportFile } from '../services/mfaExport';
import { open, confirm } from '@tauri-apps/plugin-dialog';
import { readTextFile } from '@tauri-apps/plugin-fs';
import jsQR from 'jsqr';
import {
  clearMfaHistoryRecords,
  loadMfaHistoryRecords,
  loadSavedMfaRecords,
  rememberMfaQuery,
  restoreMfaRecoveryCheckpoint,
  startMfaRecovery,
  subscribeMfaRecovery,
  subscribeMfaVault,
  updateMfaHistoryRecords,
  updateSavedMfaRecords,
  type MfaRecoveryStatus,
} from '../services/mfaRecoveryService';
import { buildMfaMigrationQrPages, type MfaMigrationQrPage } from '../utils/mfaMigrationQr';
import {
  createMfaRecordId,
  dedupeMfaRecordsBySecret,
  filterMfaRecords,
  getMfaOtpToken,
  getMfaTimeRemaining,
  getMfaPeriod,
  normalizeMfaRecord,
  parseGoogleAuthenticatorMigrationBatch,
  parseMfaCredentialInput,
  parseMfaCredentialInputs,
  sortMfaRecords,
  splitMfaAccountName,
  toMfaSecretIdentity,
  type GoogleAuthenticatorMigrationBatch,
  type MfaRecord,
  type MfaSortField,
  type MfaSortState,
  type ParsedMfaCredential,
} from '../utils/mfaVault';

type ListTab = 'saved' | 'history';
type MigrationBatchState = GoogleAuthenticatorMigrationBatch & {
  parts: Record<number, GoogleAuthenticatorMigrationBatch>;
};

async function decodeQrTextFromImage(file: Blob): Promise<string | null> {
  const imageUrl = URL.createObjectURL(file);
  try {
    const image = await new Promise<HTMLImageElement>((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = reject;
      img.src = imageUrl;
    });

    const maxSide = 2200;
    const scale = Math.min(1, maxSide / Math.max(image.naturalWidth, image.naturalHeight));
    const width = Math.max(1, Math.round(image.naturalWidth * scale));
    const height = Math.max(1, Math.round(image.naturalHeight * scale));

    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;

    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) return null;

    context.drawImage(image, 0, 0, width, height);
    const imageData = context.getImageData(0, 0, width, height);
    const result = jsQR(imageData.data, imageData.width, imageData.height, {
      inversionAttempts: 'attemptBoth',
    });
    const value = result?.data?.trim();
    return value || null;
  } finally {
    URL.revokeObjectURL(imageUrl);
  }
}

export function MfaVaultManager() {
  const { t } = useTranslation();

  const [records, setRecords] = useState<MfaRecord[]>(() => loadSavedMfaRecords());
  const [historyRecords, setHistoryRecords] = useState<MfaRecord[]>(() => loadMfaHistoryRecords());

  const [inputValue, setInputValue] = useState('');
  const [inputError, setInputError] = useState('');
  const [recognizingImage, setRecognizingImage] = useState(false);
  const [migrationBatches, setMigrationBatches] = useState<Record<string, MigrationBatchState>>({});
  const [activeMigrationBatchId, setActiveMigrationBatchId] = useState<string | null>(null);

  const [activeQuery, setActiveQuery] = useState<ParsedMfaCredential | null>(null);
  const [activeListTab, setActiveListTab] = useState<ListTab>('saved');
  const [searchQuery, setSearchQuery] = useState('');
  const [exportError, setExportError] = useState('');
  const [storageError, setStorageError] = useState('');
  const [recoveryStatus, setRecoveryStatus] = useState<MfaRecoveryStatus>('idle');
  const [qrPages, setQrPages] = useState<MfaMigrationQrPage[]>([]);
  const [qrPageIndex, setQrPageIndex] = useState(0);
  const [qrExportScope, setQrExportScope] = useState<'selected' | 'all'>('all');
  const [savingQr, setSavingQr] = useState(false);
  const [qrSaveFailed, setQrSaveFailed] = useState(false);
  const qrDialogRef = useRef<HTMLDialogElement | null>(null);

  const [savedSort, setSavedSort] = useState<MfaSortState>({ field: 'time', direction: 'asc' });
  const [historySort, setHistorySort] = useState<MfaSortState>({ field: 'time', direction: 'asc' });
  const activeSort = activeListTab === 'saved' ? savedSort : historySort;
  const visibleRecords = useMemo(() => (
    activeListTab === 'saved'
      ? sortMfaRecords(filterMfaRecords(records, searchQuery), savedSort)
      : sortMfaRecords(filterMfaRecords(historyRecords, searchQuery), historySort)
  ), [activeListTab, records, historyRecords, savedSort, historySort, searchQuery]);

  const [selectedSavedIds, setSelectedSavedIds] = useState<Set<string>>(() => new Set());
  const selectedSavedRecords = useMemo(
    () => filterMfaRecords(records, searchQuery).filter(record => selectedSavedIds.has(record.id)),
    [records, selectedSavedIds, searchQuery],
  );
  const visibleSelectedCount = activeListTab === 'saved' ? selectedSavedRecords.length : 0;
  const allSavedSelected = visibleRecords.length > 0 && visibleSelectedCount === visibleRecords.length;
  const hasPartialSelection = visibleSelectedCount > 0 && !allSavedSelected;
  const selectAllCheckboxRef = useRef<HTMLInputElement | null>(null);
  const [batchDeleting, setBatchDeleting] = useState(false);
  const batchDeletePendingRef = useRef(false);

  const [editingAccountId, setEditingAccountId] = useState<string | null>(null);
  const [editingAccountName, setEditingAccountName] = useState('');

  const { copy, copied: copiedId, failed: copyFailed } = useClipboardFeedback();
  const credentialRef = useRef<HTMLInputElement | null>(null);
  const searchRef = useRef<HTMLInputElement | null>(null);
  const uploadInputRef = useRef<HTMLInputElement | null>(null);

  const second = useMfaSecond(true);

  const activeMigrationBatch = activeMigrationBatchId
    ? migrationBatches[activeMigrationBatchId] || null
    : null;
  const activeMigrationPartCount = activeMigrationBatch
    ? Object.keys(activeMigrationBatch.parts).length
    : 0;
  const activeMigrationIsComplete = !!activeMigrationBatch
    && activeMigrationPartCount >= activeMigrationBatch.batchSize;

  useEffect(() => {
    const dialog = qrDialogRef.current;
    if (!dialog) return;
    if (qrPages.length > 0 && !dialog.open) dialog.showModal();
    if (qrPages.length === 0 && dialog.open) dialog.close();
  }, [qrPages]);

  useEffect(() => subscribeMfaRecovery(setRecoveryStatus), []);
  useEffect(() => subscribeMfaVault(() => {
    setRecords(loadSavedMfaRecords());
    setHistoryRecords(loadMfaHistoryRecords());
  }), []);

  useEffect(() => {
    if (selectAllCheckboxRef.current) {
      selectAllCheckboxRef.current.indeterminate = hasPartialSelection;
    }
  }, [activeListTab, hasPartialSelection]);

  const changeSaved = async (update: (latest: MfaRecord[]) => MfaRecord[]) => {
    setStorageError('');
    try {
      await updateSavedMfaRecords(update);
      if (recoveryStatus === 'failed') void startMfaRecovery();
      return true;
    } catch {
      setStorageError(t('mfaVault.storageWriteFailed'));
      return false;
    }
  };

  const changeHistory = async (update?: (latest: MfaRecord[]) => MfaRecord[]) => {
    setStorageError('');
    try {
      if (update) await updateMfaHistoryRecords(update);
      else await clearMfaHistoryRecords();
    } catch {
      setStorageError(t('mfaVault.storageWriteFailed'));
    }
  };

  const handleRestoreCheckpoint = async () => {
    setStorageError('');
    try {
      await restoreMfaRecoveryCheckpoint();
      setSelectedSavedIds(new Set());
      setEditingAccountId(null);
    } catch (error) {
      const reason = String(error);
      const key = reason.includes('mfa_recovery_live_vault_exists')
        ? 'mfaVault.checkpointLiveVaultExists'
        : reason.includes('mfa_recovery_live_vault_sidecar_exists')
          ? 'mfaVault.checkpointSidecarExists'
          : 'mfaVault.checkpointRestoreFailed';
      setStorageError(t(key));
    }
  };

  const handleSort = (field: MfaSortField) => {
    const setSort = activeListTab === 'saved' ? setSavedSort : setHistorySort;
    setSort(previous => ({
      field,
      direction: previous.field === field && previous.direction === 'asc' ? 'desc' : 'asc',
    }));
  };

  const toggleSavedSelection = (id: string) => {
    if (batchDeletePendingRef.current) return;
    setSelectedSavedIds(previous => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const toggleSelectAllSaved = () => {
    if (batchDeletePendingRef.current) return;
    setSelectedSavedIds(allSavedSelected ? new Set() : new Set(visibleRecords.map(record => record.id)));
  };

  const handleSearchChange = (value: string) => {
    if (batchDeletePendingRef.current) return;
    setSearchQuery(value);
    setSelectedSavedIds(new Set());
  };

  const clearSavedSelection = () => {
    if (!batchDeletePendingRef.current) setSelectedSavedIds(new Set());
  };

  const handleInputChange = (value: string) => {
    setInputValue(value);
    setActiveQuery(null);
    setInputError('');
  };

  const applyQueryResult = (parsed: ParsedMfaCredential) => {
    setActiveQuery(parsed);
    setInputError('');
    void rememberMfaQuery(parsed).catch(() => setStorageError(t('mfaVault.storageWriteFailed')));
  };

  const collectMigrationBatch = (batch: GoogleAuthenticatorMigrationBatch) => {
    const batchId = String(batch.batchId);
    setMigrationBatches(prev => {
      const current = prev[batchId];
      return {
        ...prev,
        [batchId]: {
          ...batch,
          batchSize: Math.max(current?.batchSize || 0, batch.batchSize),
          parts: {
            ...current?.parts,
            [batch.batchIndex]: batch,
          },
        },
      };
    });
    setActiveMigrationBatchId(batchId);
  };

  const clearActiveMigrationBatch = () => {
    if (!activeMigrationBatchId) return;
    setMigrationBatches(prev => {
      const next = { ...prev };
      delete next[activeMigrationBatchId];
      return next;
    });
    setActiveMigrationBatchId(null);
    handleInputChange('');
  };

  const parseAndQuery = (rawInput: string, invalidMessage?: string): ParsedMfaCredential | null => {
    const migrationBatch = parseGoogleAuthenticatorMigrationBatch(rawInput);
    if (migrationBatch) collectMigrationBatch(migrationBatch);

    const parsed = parseMfaCredentialInput(rawInput);
    if (!parsed) {
      setActiveQuery(null);
      setInputError(migrationBatch?.skipped
        ? t('mfaVault.migrationSkipped', { count: migrationBatch.skipped })
        : invalidMessage || t('mfaVault.invalidOtpAuthInput'));
      return null;
    }

    applyQueryResult(parsed);
    if (migrationBatch?.skipped) setInputError(t('mfaVault.migrationSkipped', { count: migrationBatch.skipped }));
    return parsed;
  };

  const handleQuery = () => {
    parseAndQuery(inputValue);
  };

  const handleSave = async () => {
    const migrationBatch = parseGoogleAuthenticatorMigrationBatch(inputValue);
    const collectedMigrationBatch = migrationBatch
      ? migrationBatches[String(migrationBatch.batchId)]
      : null;
    const parts = migrationBatch
      ? Object.values({ ...collectedMigrationBatch?.parts, [migrationBatch.batchIndex]: migrationBatch })
      : [];
    const parsedCredentials = migrationBatch
      ? parts.flatMap(part => part.credentials)
      : parseMfaCredentialInputs(inputValue);
    const skipped = parts.reduce((count, part) => count + part.skipped, 0);

    if (parsedCredentials.length === 0) {
      setInputError(skipped ? t('mfaVault.migrationSkipped', { count: skipped }) : t('mfaVault.invalidOtpAuthInput'));
      return;
    }

    const saved = await changeSaved(prev => {
      let nextRecords = [...prev];
      for (const parsed of parsedCredentials) {
        const finalAccountName = parsed.accountName || (migrationBatch ? '' : activeQuery?.accountName) || '';
        const parsedIdentity = toMfaSecretIdentity(parsed.secret);
        const existsIndex = nextRecords.findIndex(record => toMfaSecretIdentity(record.secret) === parsedIdentity);
        if (existsIndex >= 0) {
          nextRecords[existsIndex] = {
            ...nextRecords[existsIndex],
            accountName: nextRecords[existsIndex].accountName || finalAccountName,
          };
        } else {
          nextRecords = [{
            id: createMfaRecordId(),
            accountName: finalAccountName,
            secret: parsed.secret,
            remark: '',
            time: Date.now(),
          }, ...nextRecords];
        }
      }
      return dedupeMfaRecordsBySecret(nextRecords);
    });

    if (!saved) return;
    setInputError(skipped ? t('mfaVault.migrationSkipped', { count: skipped }) : '');

    if (migrationBatch && collectedMigrationBatch && parts.length >= collectedMigrationBatch.batchSize) {
      setMigrationBatches(prev => {
        const next = { ...prev };
        delete next[String(migrationBatch.batchId)];
        return next;
      });
      setActiveMigrationBatchId(current => current === String(migrationBatch.batchId) ? null : current);
    }
  };

  const handleLoadFromHistory = (record: MfaRecord) => {
    setInputValue(record.secret);
    setActiveQuery({
      accountName: record.accountName,
      secret: record.secret,
    });
    setInputError('');
    credentialRef.current?.focus();
  };

  const startEditAccountName = (record: MfaRecord) => {
    setEditingAccountId(record.id);
    setEditingAccountName(record.accountName || '');
  };

  const cancelEditAccountName = () => {
    setEditingAccountId(null);
    setEditingAccountName('');
  };

  const saveEditAccountName = async () => {
    const editing = records.find(record => record.id === editingAccountId);
    if (!editing) return;
    const identity = toMfaSecretIdentity(editing.secret);
    if (await changeSaved(prev => prev.map(record => (
      toMfaSecretIdentity(record.secret) === identity
        ? { ...record, accountName: editingAccountName.trim() }
        : record
    )))) cancelEditAccountName();
  };

  const confirmDeleteSaved = async (id: string, secret: string) => {
    let confirmed: boolean;
    try {
      confirmed = await confirm(
        t('twoFactorAuth.confirmDeleteSavedMsg', '确定要永久删除 \n{{secret}}\n 这条认证记录吗？').replace('{{secret}}', secret),
        { title: t('twoFactorAuth.confirmDeleteSavedTitle', '删除确认'), kind: 'warning' }
      );
    } catch {
      confirmed = window.confirm(t('twoFactorAuth.confirmDeleteSavedFallback', '确定要永久删除这条认证记录吗？'));
    }
    if (!confirmed) return;
    const identity = toMfaSecretIdentity(secret);
    const saved = await changeSaved(prev => prev.filter(item => toMfaSecretIdentity(item.secret) !== identity));
    if (saved && editingAccountId === id) cancelEditAccountName();
  };

  const confirmDeleteSelectedSaved = async () => {
    if (batchDeletePendingRef.current || selectedSavedRecords.length === 0) return;
    const idsToDelete = new Set(selectedSavedRecords.map(record => record.id));
    const identitiesToDelete = new Set(selectedSavedRecords.map(record => toMfaSecretIdentity(record.secret)));
    const message = t('messages.batchDeleteConfirm', { count: idsToDelete.size });
    batchDeletePendingRef.current = true;
    setBatchDeleting(true);

    try {
      let confirmed: boolean;
      try {
        confirmed = await confirm(message, {
          title: t('twoFactorAuth.confirmDeleteSavedTitle', '删除确认'),
          kind: 'warning',
        });
      } catch {
        confirmed = window.confirm(message);
      }
      if (!confirmed) return;

      if (!await changeSaved(previous => previous.filter(record => !identitiesToDelete.has(toMfaSecretIdentity(record.secret))))) return;
      setSelectedSavedIds(previous => new Set([...previous].filter(id => !idsToDelete.has(id))));
      setEditingAccountId(current => current && idsToDelete.has(current) ? null : current);
    } finally {
      batchDeletePendingRef.current = false;
      setBatchDeleting(false);
    }
  };

  const confirmDeleteHistory = async (secret: string) => {
    const identity = toMfaSecretIdentity(secret);
    try {
      const yes = await confirm(
        t('twoFactorAuth.confirmDeleteHistoryMsg', '确定要删除 \n{{secret}}\n 的查询历史吗？').replace('{{secret}}', secret),
        { title: t('twoFactorAuth.confirmDeleteHistoryTitle', '删除历史'), kind: 'info' }
      );
      if (yes) {
        await changeHistory(prev => prev.filter(item => toMfaSecretIdentity(item.secret) !== identity));
      }
    } catch {
      if (window.confirm(t('twoFactorAuth.confirmDeleteHistoryFallback', '确定要删除这条查询历史吗？'))) {
        await changeHistory(prev => prev.filter(item => toMfaSecretIdentity(item.secret) !== identity));
      }
    }
  };

  const confirmClearAllHistory = async () => {
    try {
      const yes = await confirm(t('twoFactorAuth.confirmClearAllMsg', '确定要清空全部近期查询历史吗？'), {
        title: t('twoFactorAuth.confirmClearAllTitle', '清空确认'),
        kind: 'warning'
      });
      if (yes) await changeHistory();
    } catch {
      if (window.confirm(t('twoFactorAuth.confirmClearAllMsg', '确定要清空全部近期查询历史吗？'))) {
        await changeHistory();
      }
    }
  };

  const handleExport = async () => {
    if (records.length === 0) return;
    setExportError('');
    try {
      const exportList = records.map(record => ({
        accountName: record.accountName,
        secret: record.secret,
        remark: record.remark || '',
        time: record.time,
      }));

      const dataStr = JSON.stringify(exportList, null, 2);
      const defaultFilename = `twofa_saved_export_${new Date().toISOString().split('T')[0]}.json`;

      await saveExportFile(dataStr, defaultFilename, 'json', 'application/json');
    } catch { setExportError(t('mfaVault.exportFailed')); }
  };

  const handleExportMigration = () => {
    setExportError('');
    setQrSaveFailed(false);
    const selected = selectedSavedRecords.length > 0;
    const source = selected ? selectedSavedRecords : records;
    if (!source.length) return;
    try {
      const pages = buildMfaMigrationQrPages(source);
      setQrExportScope(selected ? 'selected' : 'all');
      setQrPageIndex(0);
      setQrPages(pages);
    } catch (error) {
      const key = error instanceof Error ? error.message : '';
      const supportedKeys = ['mfaVault.migrationInvalidRecord', 'mfaVault.migrationRecordTooLarge',
        'mfaVault.migrationUnsupportedParameters', 'mfaVault.migrationQrFailed'];
      setExportError(t(supportedKeys.includes(key) ? key : 'mfaVault.migrationQrFailed'));
    }
  };

  const handleSaveMigrationImage = async () => {
    const page = qrPages[qrPageIndex];
    if (!page || savingQr) return;
    setSavingQr(true);
    setQrSaveFailed(false);
    try {
      await saveExportFile(page.svg, `twofa_migration_${qrPageIndex + 1}_of_${qrPages.length}.svg`, 'svg', 'image/svg+xml');
    } catch { setQrSaveFailed(true); }
    finally { setSavingQr(false); }
  };

  const handleImport = async () => {
    setExportError('');
    try {
      let dataStr = '';
      try {
        const selected = await open({
          multiple: false
        });

        if (selected) {
          const filePath = Array.isArray(selected) ? selected[0] : selected;
          dataStr = await readTextFile(filePath);
        } else {
          return;
        }
      } catch (e) {
        await new Promise<void>((resolve, reject) => {
          const input = document.createElement('input');
          input.type = 'file';
          input.accept = '*/*';
          input.onchange = (ev: Event) => {
            const target = ev.target as HTMLInputElement;
            const file = target.files?.[0];
            if (!file) {
              resolve();
              return;
            }
            const reader = new FileReader();
            reader.onload = (res) => {
              dataStr = res.target?.result as string;
              resolve();
            };
            reader.onerror = reject;
            reader.readAsText(file);
          };
          input.click();
        });
      }

      if (!dataStr) return;

      const parsed = JSON.parse(dataStr);
      if (!Array.isArray(parsed)) throw new Error('Invalid format');

      const incoming = parsed.map(normalizeMfaRecord).filter((item): item is MfaRecord => !!item);
      if (incoming.length > 0) {
        await changeSaved(prev => dedupeMfaRecordsBySecret([...incoming, ...prev]));
      }
    } catch (err) {
      console.error('Import error:', err);
      setExportError(t('mfaVault.importErrorMsg', '导入失败，请检查文件内容格式。'));
    }
  };

  const handlePasteImage = async (event: ClipboardEvent<HTMLInputElement>) => {
    const items = Array.from(event.clipboardData?.items || []);
    const imageItem = items.find(item => item.type.startsWith('image/'));
    if (!imageItem) return;

    event.preventDefault();
    const imageFile = imageItem.getAsFile();
    if (!imageFile) return;

    await handleDecodeAndQueryFromImage(imageFile);
  };

  const handleDecodeAndQueryFromImage = async (file: Blob) => {
    setActiveQuery(null);
    setRecognizingImage(true);
    setInputError('');
    try {
      const decodedText = await decodeQrTextFromImage(file);
      if (!decodedText) {
        setInputError(t('mfaVault.qrDecodeFailed'));
        return;
      }

      setInputValue(decodedText);
      const parsed = parseAndQuery(decodedText, t('mfaVault.qrNotOtpAuth'));
      if (!parsed) return;
    } catch {
      setInputError(t('mfaVault.qrDecodeFailed'));
    } finally {
      setRecognizingImage(false);
    }
  };

  const handleUploadQrImage = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;
    await handleDecodeAndQueryFromImage(file);
  };

  const openUploadDialog = () => {
    if (!recognizingImage) {
      uploadInputRef.current?.click();
    }
  };

  const formatTime = (ms: number) => {
    const d = new Date(ms);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')} ${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}:${String(d.getSeconds()).padStart(2, '0')}`;
  };

  const isHistory = activeListTab === 'history';
  const canQuery = Boolean(inputValue.trim()) && !recognizingImage;
  const currentToken = activeQuery ? getMfaOtpToken(activeQuery.secret) : '';
  const periods = useMemo(() => new Set(visibleRecords.map(record => getMfaPeriod(record.secret))), [visibleRecords]);
  // Only a period boundary changes the displayed codes. A click still reads the live clock.
  let latestBoundary = 0;
  for (const period of periods) {
    latestBoundary = Math.max(latestBoundary, second - second % period);
  }
  const visibleCodes = useMemo(
    () => visibleRecords.map(record => getMfaOtpToken(record.secret)),
    [visibleRecords, latestBoundary],
  );

  const countdown = (secret: string, compact = false) => {
    const time = getMfaTimeRemaining(second, secret);
    const period = getMfaPeriod(secret);
    const label = t('twoFactorAuth.refreshInSeconds', { time });
    return (
      <span className="mfa-countdown" data-expiring={time <= 5} title={label}>
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
          <circle cx="8" cy="8" r="6" opacity=".2" />
          <circle cx="8" cy="8" r="6" pathLength={period}
            strokeDasharray={`${time} ${period}`} transform="rotate(-90 8 8)" />
        </svg>
        {compact ? t('mfaQuick.refreshIn', { time }) : label}
      </span>
    );
  };

  const codeButton = (id: string, secret: string, token: string, preview = false) => {
    const copied = copiedId === id;
    const label = t(copied ? 'common.copied' : 'mfaVault.copyCode');
    return (
      <button type="button" className="mfa-copy-code" data-copied={copied} title={label}
        aria-label={`${label} ${token}`} onClick={() => {
          const current = getMfaOtpToken(secret);
          if (current) void copy(id, current);
        }}>
        <span className={preview ? 'query-result-code' : 'tfa-code-cell'} dir="ltr">{token}</span>
        {copied ? <Check size={16} aria-hidden="true" /> : <Copy size={16} aria-hidden="true" />}
      </button>
    );
  };

  const sortHeader = (field: MfaSortField, label: string) => {
    const active = activeSort.field === field;
    const Icon = !active ? ArrowUpDown : activeSort.direction === 'asc' ? ArrowUp : ArrowDown;
    return (
      <th className={field === 'time' ? 'tfa-time-column' : 'tfa-account-column'} scope="col"
        aria-sort={!active ? 'none' : activeSort.direction === 'asc' ? 'ascending' : 'descending'}>
        <button type="button" className="tfa-sort-toggle" title={t('instances.sort.toggleDirection')}
          onClick={() => handleSort(field)}>
          <span title={label}>{label}</span>
          <Icon size={14} aria-hidden="true" />
        </button>
      </th>
    );
  };

  const renderRow = (record: MfaRecord, index: number) => {
    const token = visibleCodes[index];
    const { issuer, account } = splitMfaAccountName(record.accountName);
    const displayName = record.accountName || t('mfaQuick.unnamedSecret');
    const editing = !isHistory && editingAccountId === record.id;
    const selected = !isHistory && selectedSavedIds.has(record.id);
    const secretCopyId = `${record.id}-secret`;
    const copyLabel = t(copiedId === secretCopyId ? 'common.copied' : 'mfaVault.copySecret');
    const dateTime = formatTime(record.time);
    return (
      <tr key={record.id} className={selected ? 'tfa-selected' : undefined}>
        {!isHistory && (
          <td className="tfa-select-column">
            <label className="tfa-select-control">
              <input type="checkbox" className="tfa-select-checkbox" aria-label={displayName}
                checked={selected} disabled={batchDeleting} onChange={() => toggleSavedSelection(record.id)} />
            </label>
          </td>
        )}
        <td className="tfa-account-column">
          {editing ? (
            <div className="mfa-account-edit">
              <input type="text" autoFocus value={editingAccountName} aria-label={t('mfaVault.accountName')}
                title={t('mfaVault.editAccountHint')} onChange={event => setEditingAccountName(event.target.value)}
                onKeyDown={event => {
                  if (event.nativeEvent.isComposing) return;
                  if (event.key === 'Enter') {
                    event.preventDefault();
                    void saveEditAccountName();
                  } else if (event.key === 'Escape') {
                    event.preventDefault();
                    cancelEditAccountName();
                  }
                }} />
              <button className="action-btn" type="button" title={t('mfaVault.saveAccountName')}
                aria-label={t('mfaVault.saveAccountName')} onClick={saveEditAccountName}>
                <Check size={16} aria-hidden="true" />
              </button>
              <button className="action-btn" type="button" title={t('mfaVault.cancelEditAccountName')}
                aria-label={t('mfaVault.cancelEditAccountName')} onClick={cancelEditAccountName}>
                <X size={16} aria-hidden="true" />
              </button>
            </div>
          ) : (
            <div className="mfa-account-details" title={displayName}>
              <span className="mfa-account-name" dir="auto">{account || displayName}</span>
              {issuer && <span className="mfa-account-secondary" dir="auto">{issuer}</span>}
            </div>
          )}
        </td>
        <td className="tfa-code-column">
          {token ? (
            <div className="mfa-row-code">
              {codeButton(`${record.id}-code`, record.secret, token)}
              {periods.size > 1 && countdown(record.secret, true)}
            </div>
          ) : (
            <span className="mfa-invalid-code">{t('mfaVault.invalidSecretVal')}</span>
          )}
        </td>
        <td className="tfa-secret-cell">
          <div className="tfa-secret-wrap">
            <SecretValue key={activeListTab} value={record.secret} />
            <button type="button" className="action-btn" title={copyLabel} aria-label={copyLabel}
              onClick={() => void copy(secretCopyId, record.secret)}>
              {copiedId === secretCopyId
                ? <Check size={15} className="mfa-copied" aria-hidden="true" />
                : <Copy size={15} aria-hidden="true" />}
            </button>
          </div>
        </td>
        <td className="tfa-time-cell" title={dateTime}>
          <time dir="ltr">{dateTime}</time>
        </td>
        <td className="tfa-actions-column">
          <div className="tfa-actions">
            {isHistory ? (
              <button type="button" className="action-btn" title={t('twoFactorAuth.actionReload')}
                aria-label={t('twoFactorAuth.actionReload')} onClick={() => handleLoadFromHistory(record)}>
                <History size={15} aria-hidden="true" />
              </button>
            ) : !editing && (
              <button type="button" className="action-btn" title={t('mfaVault.editAccountName')}
                aria-label={t('mfaVault.editAccountName')} onClick={() => startEditAccountName(record)}>
                <Pencil size={15} aria-hidden="true" />
              </button>
            )}
            <button type="button" className="action-btn mfa-delete" title={t('mfaVault.delete')}
              aria-label={t('mfaVault.delete')}
              onClick={() => isHistory ? confirmDeleteHistory(record.secret) : confirmDeleteSaved(record.id, record.secret)}>
              <Trash2 size={15} aria-hidden="true" />
            </button>
          </div>
        </td>
      </tr>
    );
  };

  const clearSearch = () => {
    handleSearchChange('');
    searchRef.current?.focus();
  };

  const closeQrDialog = () => {
    setQrPages([]);
  };

  const qrPage = qrPages[qrPageIndex];
  const showEmpty = visibleRecords.length === 0 && (recoveryStatus === 'complete' || recoveryStatus === 'idle');
  const emptyLabel = searchQuery.trim() ? t('mfaVault.noSearchResults')
    : isHistory ? t('twoFactorAuth.emptyHistory') : t('mfaVault.noData');
  const EmptyIcon = searchQuery.trim() ? Search : isHistory ? History : Bookmark;

  return (
    <div className="mfa-vault-workspace">
      <header className="mfa-query-header">
        <div className="mfa-heading">
          <ShieldCheck size={22} aria-hidden="true" />
          <h1>{t('nav.2faManager')}</h1>
        </div>
        <div className="mfa-backup-actions">
          <button type="button" className="btn btn-secondary" onClick={handleImport}>
            <Upload size={15} aria-hidden="true" /> {t('mfaVault.importBackup')}
          </button>
          <button type="button" className="btn btn-secondary" onClick={handleExport} disabled={!records.length}
            title={t('mfaVault.exportBackupHint')}>
            <Download size={15} aria-hidden="true" /> {t('mfaVault.exportBackup')}
          </button>
        </div>
      </header>

      <section className="mfa-query-panel" aria-label={t('twoFactorAuth.panelQuery')}>
        <div className="mfa-query-form">
          <div className="mfa-field-heading">
            <label htmlFor="mfa-credential-input">{t('twoFactorAuth.tableSecret')}</label>
            <button type="button" className="btn mfa-upload-qr" disabled={recognizingImage}
              title={t('mfaVault.uploadQrImageTitle')} onClick={openUploadDialog}>
              {recognizingImage ? <Loader2 size={16} className="spin" aria-hidden="true" /> : <ScanLine size={16} aria-hidden="true" />}
              {recognizingImage ? t('mfaVault.recognizing') : t('mfaVault.uploadQrImage')}
            </button>
            <input ref={uploadInputRef} type="file" hidden accept="image/*" onChange={handleUploadQrImage} />
          </div>
          <div className="mfa-query-controls">
            <div className="mfa-input-shell" data-invalid={Boolean(inputError)}>
              <input ref={credentialRef} id="mfa-credential-input" type="text" autoComplete="off" spellCheck={false}
                aria-invalid={Boolean(inputError)} aria-describedby={inputError ? 'mfa-input-error' : 'mfa-paste-hint'}
                placeholder={t('mfaVault.inputOtpAuthPlaceholder')} title={t('mfaVault.otpauthInputHint')}
                value={inputValue} onChange={event => handleInputChange(event.target.value)}
                onPaste={handlePasteImage}
                onKeyDown={event => {
                  if (event.key === 'Enter' && !event.nativeEvent?.isComposing) handleQuery();
                }} />
              {inputValue && (
                <button className="action-btn" type="button" title={t('common.clear')}
                  aria-label={`${t('common.clear')} ${t('twoFactorAuth.tableSecret')}`}
                  onClick={() => { handleInputChange(''); credentialRef.current?.focus(); }}>
                  <X size={14} aria-hidden="true" />
                </button>
              )}
            </div>
            <div className="mfa-query-actions">
              <button type="button" className="btn btn-primary" onClick={handleQuery} disabled={!canQuery}>
                <Search size={16} aria-hidden="true" /> {t('twoFactorAuth.btnQuery')}
              </button>
              <button type="button" className="btn btn-secondary" onClick={handleSave} disabled={!canQuery}>
                <Save size={15} aria-hidden="true" /> {t('twoFactorAuth.btnSaveToFavorites')}
              </button>
            </div>
          </div>
          {inputError
            ? <p className="mfa-input-error" id="mfa-input-error" role="alert">{inputError}</p>
            : <p className="mfa-paste-hint" id="mfa-paste-hint">{t('mfaVault.pasteQrImageHint')}</p>}
        </div>
        <div className="mfa-query-output" data-ready={Boolean(currentToken)}>
          <div className="mfa-code-heading">
            <span>{t('mfaVault.dynamicCode')}</span>
            {activeQuery && currentToken && countdown(activeQuery.secret)}
          </div>
          {activeQuery && currentToken ? codeButton('query-code', activeQuery.secret, currentToken, true) : (
            <span className="mfa-code-placeholder">{t('twoFactorAuth.emptyQueryData')}</span>
          )}
        </div>
        {activeMigrationBatch && (
          <div className="mfa-migration-batch">
            <p role="status">
              {t('mfaVault.migrationBatchProgress', {
                scanned: activeMigrationPartCount,
                current: activeMigrationPartCount,
                total: activeMigrationBatch.batchSize,
              })}
              {!activeMigrationIsComplete && <> {t('mfaVault.migrationBatchIncomplete')}</>}
            </p>
            <div className="mfa-batch-actions">
              <button type="button" className="btn btn-secondary" onClick={openUploadDialog} disabled={recognizingImage}>
                <ScanLine size={15} aria-hidden="true" /> {t('mfaVault.continueMigrationScan')}
              </button>
              <button type="button" className="btn btn-secondary" onClick={handleSave} disabled={recognizingImage}>
                {activeMigrationIsComplete ? t('mfaVault.saveCompleteMigrationBatch') : t('mfaVault.savePartialMigrationBatch')}
              </button>
              <button type="button" className="btn btn-secondary" onClick={clearActiveMigrationBatch}>
                {t('mfaVault.clearMigrationBatch')}
              </button>
            </div>
          </div>
        )}
      </section>

      <section className="mfa-records" aria-label={t('mfaVault.credentialList')}>
        <div className="mfa-record-toolbar">
          <ResultSegments<ListTab> name={t('mfaVault.credentialList')} value={activeListTab}
            onChange={setActiveListTab} items={[
              { value: 'saved', label: t('twoFactorAuth.tabSaved'), count: records.length },
              { value: 'history', label: t('twoFactorAuth.tabHistory'), count: historyRecords.length },
            ]}>
            <div className="mfa-record-tools">
              <div className="workspace-search mfa-search">
                <Search size={16} aria-hidden="true" />
                <input ref={searchRef} type="search" spellCheck={false} autoComplete="off"
                  aria-label={t('mfaVault.searchPlaceholder')} placeholder={t('mfaVault.searchPlaceholder')}
                  value={searchQuery} disabled={batchDeleting} onChange={event => handleSearchChange(event.target.value)}
                  onKeyDown={event => {
                    if (event.key === 'Escape' && !event.nativeEvent.isComposing) clearSearch();
                  }} />
                {searchQuery && (
                  <button type="button" className="action-btn" title={t('common.clear')}
                    aria-label={`${t('common.clear')} ${t('common.search')}`}
                    disabled={batchDeleting} onClick={clearSearch}>
                    <X size={14} aria-hidden="true" />
                  </button>
                )}
              </div>
              {isHistory ? (
                historyRecords.length > 0 && (
                  <button type="button" className="btn btn-secondary mfa-delete" onClick={confirmClearAllHistory}>
                    <Trash2 size={15} aria-hidden="true" /> {t('twoFactorAuth.btnClear')}
                  </button>
                )
              ) : (
                <button type="button" className="btn btn-secondary" onClick={handleExportMigration}
                  title={t(visibleSelectedCount ? 'mfaVault.migrationSelectedSummary' : 'mfaVault.migrationAllSummary',
                    { count: visibleSelectedCount || records.length })}
                  disabled={!records.length || batchDeleting}>
                  <QrCode size={16} aria-hidden="true" /> {t('mfaVault.exportMigrationQr')}
                  {visibleSelectedCount > 0 && <span>({visibleSelectedCount})</span>}
                </button>
              )}
            </div>
          </ResultSegments>
        </div>

        {(recoveryStatus === 'running' || recoveryStatus === 'restoring') && (
          <p className="mfa-notice" role="status">
            <Loader2 size={16} className="spin" aria-hidden="true" />
            {recoveryStatus === 'running' ? t('common.loading') : t('mfaVault.checkpointRestoring')}
          </p>
        )}
        {recoveryStatus === 'checkpoint-required' && (
          <div className="mfa-notice" role="alert">
            <AlertCircle size={16} aria-hidden="true" />
            <span>{t('mfaVault.checkpointAvailable')}</span>
            <button type="button" className="btn btn-secondary" onClick={handleRestoreCheckpoint}>
              {t('mfaVault.restoreCheckpoint')}
            </button>
          </div>
        )}
        {recoveryStatus === 'failed' && (
          <div className="mfa-notice" role="alert">
            <AlertCircle size={16} aria-hidden="true" />
            <span>{t('mfaVault.recoveryFailed')}</span>
            <button type="button" className="btn btn-secondary" onClick={() => {
              setStorageError('');
              void startMfaRecovery();
            }}>{t('common.retry')}</button>
          </div>
        )}
        {storageError && <p className="mfa-notice" role="alert">{storageError}</p>}
        {exportError && !qrPage && <p className="mfa-notice" role="alert">{exportError}</p>}
        {copyFailed && <p className="mfa-notice" role="alert">{t('common.copyFailed')}</p>}

        <div className="mfa-table-scroll" key={activeListTab}>
          <table className="tfa-table" data-history={isHistory}
            aria-label={t(isHistory ? 'twoFactorAuth.tabHistory' : 'twoFactorAuth.tabSaved')}>
            <thead>
              <tr>
                {!isHistory && (
                  <th className="tfa-select-column" scope="col">
                    <label className="tfa-select-control" title={t('common.selectAll')}>
                      <input ref={selectAllCheckboxRef} type="checkbox" className="tfa-select-checkbox"
                        aria-label={t('common.selectAll')} checked={allSavedSelected}
                        disabled={batchDeleting || !visibleRecords.length} onChange={toggleSelectAllSaved} />
                    </label>
                  </th>
                )}
                {sortHeader('accountName', t('mfaVault.accountName'))}
                <th className="tfa-code-column" scope="col">
                  <div className="mfa-code-heading">
                    <span>{t('mfaVault.dynamicCode')}</span>
                    {periods.size === 1 && countdown(visibleRecords[0].secret, true)}
                  </div>
                </th>
                <th className="tfa-secret-cell" scope="col">{t('twoFactorAuth.tableSecret')}</th>
                {sortHeader('time', t('mfaVault.time'))}
                <th className="tfa-actions-column" scope="col">{t('mfaVault.actions')}</th>
              </tr>
            </thead>
            <tbody>{visibleRecords.map(renderRow)}</tbody>
          </table>
          {showEmpty && (
            <div className="mfa-empty" role="status">
              <EmptyIcon size={23} aria-hidden="true" />
              <p>{emptyLabel}</p>
              {searchQuery.trim() && (
                <button type="button" className="btn btn-secondary" disabled={batchDeleting} onClick={clearSearch}>
                  {t('common.clear')}
                </button>
              )}
            </div>
          )}
        </div>
        {visibleSelectedCount > 0 ? (
          <footer className="mfa-record-footer mfa-selection">
            <button type="button" className="btn btn-secondary" disabled={batchDeleting} onClick={clearSavedSelection}>
              <X size={15} aria-hidden="true" /> {t('messages.clearSelection')} ({visibleSelectedCount})
            </button>
            <button type="button" className="btn btn-secondary mfa-delete"
              onClick={confirmDeleteSelectedSaved} disabled={batchDeleting}>
              <Trash2 size={15} aria-hidden="true" /> {t('mfaVault.batchDelete')}
            </button>
          </footer>
        ) : (
          <footer className="mfa-record-footer">
            <Info size={15} aria-hidden="true" />
            <span>{t('twoFactorAuth.pageDescNew')}</span>
          </footer>
        )}
      </section>

      <dialog className="mfa-migration-dialog" ref={qrDialogRef} aria-labelledby="mfa-migration-title"
        aria-describedby="mfa-migration-warning" onCancel={closeQrDialog} onClose={closeQrDialog}>
        {qrPage && <>
          <header className="mfa-migration-header">
            <h2 id="mfa-migration-title">{t('mfaVault.migrationTitle')}</h2>
            <button type="button" className="action-btn" onClick={closeQrDialog} aria-label={t('common.close')} autoFocus>
              <X size={19} aria-hidden="true" />
            </button>
          </header>
          <div className="modal-body mfa-migration-body">
            <p className="mfa-migration-summary">
              {t(qrExportScope === 'selected' ? 'mfaVault.migrationSelectedSummary' : 'mfaVault.migrationAllSummary',
                { count: qrPages.reduce((sum, page) => sum + page.count, 0) })}
            </p>
            <p id="mfa-migration-warning">
              <AlertCircle size={16} aria-hidden="true" />
              {t('mfaVault.migrationWarning')}
            </p>
            <img className="mfa-migration-image" src={qrPage.dataUrl}
              alt={t('mfaVault.migrationImageAlt', { current: qrPageIndex + 1, total: qrPages.length })} />
          </div>
          <footer className="mfa-migration-footer">
            <p className="mfa-migration-page" role="status">{t('mfaVault.migrationPage', {
              current: qrPageIndex + 1, total: qrPages.length, count: qrPage.count,
            })}</p>
            {qrSaveFailed && <p className="mfa-input-error" role="alert">{t('mfaVault.exportFailed')}</p>}
            <div className="mfa-migration-actions">
              <button type="button" className="btn btn-secondary" disabled={qrPageIndex === 0 || savingQr}
                onClick={() => { setQrSaveFailed(false); setQrPageIndex(index => index - 1); }}>
                <ChevronLeft size={15} aria-hidden="true" /> {t('mfaVault.migrationPrevious')}
              </button>
              <button type="button" className="btn btn-secondary" disabled={qrPageIndex === qrPages.length - 1 || savingQr}
                onClick={() => { setQrSaveFailed(false); setQrPageIndex(index => index + 1); }}>
                {t('mfaVault.migrationNext')} <ChevronRight size={15} aria-hidden="true" />
              </button>
              <button type="button" className="btn btn-primary" disabled={savingQr} onClick={handleSaveMigrationImage}>
                {savingQr ? <Loader2 size={16} className="spin" aria-hidden="true" /> : <Download size={16} aria-hidden="true" />}
                {t('mfaVault.migrationSaveImage')}
              </button>
            </div>
          </footer>
        </>}
      </dialog>
    </div>
  );
}
