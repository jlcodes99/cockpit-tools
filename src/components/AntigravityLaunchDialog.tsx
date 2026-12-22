import { useId, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { PLATFORM_LAUNCH_PATHS } from '../utils/platformLaunchPath';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { Check, Copy, Play, RefreshCw, Terminal, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useLaunchTerminalOptions } from '../hooks/useLaunchTerminalOptions';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import { getAntigravityCliLaunchCommand, type AntigravityCliLaunchOptions } from '../services/accountService';
import { AntigravityRecoveryCancelled, withAntigravityRecovery } from '../services/antigravityRecovery';
import { AntigravityPostSwitchLaunchError, formatAntigravitySwitchError } from '../utils/antigravitySwitchError';
import { presentWindowsOperationError } from '../utils/windowsOperationDialog';
import { ANTIGRAVITY_LAUNCH_CLIENT_STORAGE_KEY, previewDurableUiSetting } from '../utils/durableUiSettings';
import { useDurableUiSetting } from '../hooks/useDurableUiSetting';
import { antigravityAppPathTarget, ANTIGRAVITY_CLIENT_LABELS, ANTIGRAVITY_DESKTOP_CLIENTS, getMissingAntigravityPathTarget, type AntigravityLaunchClient } from '../utils/antigravityRuntimeTarget';
import { AntigravityCliUpgradeAction } from './antigravity/AntigravityCliInstallGuide';
import { AntigravityErrorDialog } from './antigravity/AntigravityErrorDialog';
import { useModalErrorState } from './ModalErrorMessage';
import { AntigravityClientIcon } from './AntigravityClientIcon';
import { ClientInitializationStatus } from './ClientInitializationStatus';
import { CliLaunchFields } from './CliLaunchFields';
import { PlatformLaunchPathField } from './PlatformLaunchPathField';
import { renderPlatformIcon } from '../utils/platformMeta';
import './ClientLaunchDialog.css';
import './AntigravityLaunchDialog.css';

const LAST_DIRECTORY_KEY = 'agtools.antigravity.cli_working_dir.v1';
const CLIENTS = [...ANTIGRAVITY_DESKTOP_CLIENTS, 'cli'] as const;
const DESKTOP_SIGN_IN_SCOPE = 'https://www.googleapis.com/auth/aicode';
const UNIFIED_OAUTH_SCOPE = 'https://www.googleapis.com/auth/flexible-api';
type Action = 'launch' | 'switch' | 'copy';

interface Props {
  initialClient: AntigravityLaunchClient;
  accountId?: string;
  resolveAccountId?: (client: AntigravityLaunchClient) => string | null | undefined;
  desktopGrantedScopes?: string | null;
  ideInstanceId?: string;
  ideInstanceHasBoundAccount?: boolean;
  account?: { label: string; badge: ReactNode };
  renderClientDetails?: (client: AntigravityLaunchClient, disabled: boolean) => ReactNode;
  primaryLabel?: (client: AntigravityLaunchClient) => string;
  canSubmit?: (client: AntigravityLaunchClient) => boolean;
  onClose: () => void;
  onLaunch: (client: AntigravityLaunchClient, options: AntigravityCliLaunchOptions) => Promise<void>;
  onSwitchOnly?: (client: AntigravityLaunchClient) => Promise<void>;
  onPrepareCopy?: () => Promise<void>;
  onSyncStandaloneAcp?: () => Promise<void>;
  onSyncT3Code?: () => Promise<void>;
  onOpenCodexLaunch?: () => void;
}

export function AntigravityLaunchDialog({
  initialClient, accountId, resolveAccountId, account, desktopGrantedScopes, ideInstanceId, ideInstanceHasBoundAccount, renderClientDetails, primaryLabel, canSubmit,
  onClose, onLaunch, onSwitchOnly, onPrepareCopy, onSyncStandaloneAcp, onSyncT3Code, onOpenCodexLaunch,
}: Props) {
  const { t } = useTranslation();
  const titleId = useId();
  const rememberedClient = useDurableUiSetting(ANTIGRAVITY_LAUNCH_CLIENT_STORAGE_KEY);
  const [selectedClient, setSelectedClient] = useState<AntigravityLaunchClient>();
  const client = selectedClient ?? CLIENTS.find((target) => target === rememberedClient) ?? initialClient;
  const isCli = client === 'cli';
  const grantedScopes = desktopGrantedScopes?.trim().toLowerCase();
  const scopeTokens = grantedScopes ? grantedScopes.split(/\s+/) : [];
  const showDesktopSignInHint = client === 'antigravity' && !!grantedScopes
    && !scopeTokens.some((scope) => scope === DESKTOP_SIGN_IN_SCOPE || scope === UNIFIED_OAUTH_SCOPE);
  const initializationId = client === 'antigravity_ide' ? (ideInstanceId ?? (account ? '__default__' : undefined)) : undefined;
  const rememberedDirectory = useDurableUiSetting(LAST_DIRECTORY_KEY);
  const [directoryDraft, setDirectoryDraft] = useState<string>();
  const workingDir = directoryDraft ?? rememberedDirectory ?? '';
  const [customCommand, setCustomCommand] = useState('');
  const [isolateCli, setIsolateCli] = useState(false);
  const isolated = isCli && isolateCli;
  const [copied, setCopied] = useState(false);
  const [syncStandaloneAcp, setSyncStandaloneAcp] = useState(false);
  const [standaloneAcpRetry, setStandaloneAcpRetry] = useState<Action | null>(null);
  const [syncT3Code, setSyncT3Code] = useState(false);
  const [t3CodeRetry, setT3CodeRetry] = useState<Action | null>(null);
  const { terminalOptions, selectedTerminal, setSelectedTerminal } = useLaunchTerminalOptions(isCli);
  const [clientGuide, setClientGuide] = useState<string | null>(null);
  const [upgradeRetry, setUpgradeRetry] = useState<Action | null>(null);
  const [busy, setBusy] = useState<Action | null>(null);
  const [launchOnly, setLaunchOnly] = useState(false);
  const [pathSaving, setPathSaving] = useState(false);
  const [pathRecovery, setPathRecovery] = useState<{ missingClient: AntigravityLaunchClient; action: Action; run: () => Promise<void>; switched?: boolean }>();
  const pathClient = pathRecovery?.missingClient ?? client;
  const pathTarget = pathClient === 'cli' ? 'antigravity_cli' : antigravityAppPathTarget(pathClient);
  const [directoryInvalid, setDirectoryInvalid] = useState(false);
  const pending = useRef(false);
  const dialog = useRef<HTMLDivElement>(null);
  const directory = useRef<HTMLInputElement>(null);
  const error = useModalErrorState();
  useModalFocusTrap(dialog, true);
  useEscCloseTopmost(true, () => { if (!busy && !pathSaving) onClose(); }, dialog);

  const options = { workingDir: workingDir.trim() || undefined, terminal: selectedTerminal, customCommand };
  const disabled = !!busy || pathSaving;
  const blocked = disabled || (isolated && !accountId) || canSubmit?.(client) === false;
  const resetFeedback = () => {
    error.clear();
    setUpgradeRetry(null);
    setClientGuide(null);
    setDirectoryInvalid(false);
    setCopied(false);
  };

  const selectClient = (target: AntigravityLaunchClient) => {
    if (target === client) return;
    setPathRecovery(undefined);
    setLaunchOnly(false);
    setStandaloneAcpRetry(null);
    setT3CodeRetry(null);
    setSelectedClient(target);
    if (target !== rememberedClient) {
      previewDurableUiSetting(ANTIGRAVITY_LAUNCH_CLIENT_STORAGE_KEY, target);
    }
    resetFeedback();
  };

  const submit = async (
    action: Action,
    run = () => launchOnly && client !== 'cli'
      ? invoke<void>('antigravity_launch_current', { runtimeTarget: client })
      : onLaunch(client, options),
  ) => {
    if (pending.current || canSubmit?.(client) === false) return;
    if (isolated && (!accountId || action !== 'launch')) return;
    pending.current = true;
    resetFeedback();
    setBusy(action);
    const target = resolveAccountId ? resolveAccountId(client) : accountId;
    const syncAcp = async () => {
      if (!syncStandaloneAcp || !onSyncStandaloneAcp || t3CodeRetry === action) return true;
      try {
        await withAntigravityRecovery(target, onSyncStandaloneAcp);
        setStandaloneAcpRetry(null);
        return true;
      } catch (cause) {
        setStandaloneAcpRetry(action);
        if (cause instanceof AntigravityRecoveryCancelled) return false;
        error.report(t('antigravityLaunch.standaloneAcpFailed', {
          error: formatAntigravitySwitchError(t, cause),
        }));
        return false;
      }
    };
    const syncT3 = async () => {
      if (!syncT3Code || !onSyncT3Code) return true;
      try {
        await onSyncT3Code();
        setT3CodeRetry(null);
        return true;
      } catch (cause) {
        setT3CodeRetry(action);
        error.report(t('antigravityLaunch.t3CodeSyncFailed', {
          error: formatAntigravitySwitchError(t, cause),
        }));
        return false;
      }
    };
    try {
      if (isolated) {
        // A retry must use the latest form values and never enter a shared switch or ACP sync.
        await withAntigravityRecovery(target, () => invoke<void>('launch_isolated_antigravity_cli', {
          accountId, workingDir: options.workingDir, terminal: options.terminal,
        }));
        previewDurableUiSetting(LAST_DIRECTORY_KEY, workingDir.trim());
        onClose();
        return;
      }
      if (action === 'copy') {
        const command = await getAntigravityCliLaunchCommand(options, accountId);
        if (standaloneAcpRetry !== action && t3CodeRetry !== action && onPrepareCopy) await withAntigravityRecovery(target, onPrepareCopy);
        if (!await syncAcp()) return;
        if (!await syncT3()) return;
        previewDurableUiSetting(LAST_DIRECTORY_KEY, workingDir.trim());
        try {
          await writeText(command);
        } catch {
          error.report(t('common.shared.export.copyFailed'));
          return;
        }
        setCopied(true);
        return;
      }
      if (standaloneAcpRetry !== action && t3CodeRetry !== action) {
        if (action === 'switch') {
          if (onSwitchOnly) await withAntigravityRecovery(target, () => onSwitchOnly(client));
        } else {
          await withAntigravityRecovery(launchOnly ? undefined : target, run);
          if (isCli) previewDurableUiSetting(LAST_DIRECTORY_KEY, workingDir.trim());
        }
      }
      if (!await syncAcp()) return;
      if (!await syncT3()) return;
      onClose();
    } catch (cause) {
      if (cause instanceof AntigravityRecoveryCancelled) return;
      const code = String(cause);
      const missingClient = getMissingAntigravityPathTarget(cause);
      const switched = launchOnly || cause instanceof AntigravityPostSwitchLaunchError
        || code.replace(/^Error: /, '').startsWith('APP_PATH_MISSING_AFTER_SWITCH:');
      if (action === 'launch' && switched) setLaunchOnly(true);
      if (!switched && !isCli && /ANTIGRAVITY_(DESKTOP_OUTDATED|IDE_OUTDATED|VERSION_UNKNOWN)$/.test(code)) {
        setClientGuide(PLATFORM_LAUNCH_PATHS[antigravityAppPathTarget(client)].guide);
        error.report(formatAntigravitySwitchError(t, cause));
      } else if (!switched && (/ANTIGRAVITY_UNIFIED_CLI_(REQUIRED|OUTDATED)$/.test(code)
        || (isCli && code === 'ANTIGRAVITY_CLI_INCOMPATIBLE'))) {
        setUpgradeRetry(action);
        error.report(formatAntigravitySwitchError(t, cause));
      } else if (code === 'ANTIGRAVITY_CLI_INVALID_DIRECTORY') {
        setDirectoryInvalid(true);
        requestAnimationFrame(() => directory.current?.focus());
      } else if (isCli && code === 'ANTIGRAVITY_CLI_NOT_FOUND') {
        setUpgradeRetry(action);
        setPathRecovery({ missingClient: 'cli', action, run });
      } else if (action === 'launch' && missingClient) {
        setPathRecovery({
          missingClient, action, switched,
          run: switched ? () => invoke('antigravity_launch_current', { runtimeTarget: missingClient }) : run,
        });
      } else if (action === 'launch' && !isCli) {
        const retry = switched ? () => invoke<void>('antigravity_launch_current', { runtimeTarget: client }) : run;
        if (!presentWindowsOperationError({ error: cause, operation: 'launch_app', retry, manualContinue: retry, onResolved: onClose })) {
          error.report(formatAntigravitySwitchError(t, cause));
        }
      } else {
        error.report(formatAntigravitySwitchError(t, cause));
      }
    } finally {
      pending.current = false;
      setBusy(null);
    }
  };

  const updateDirectory = (value: string) => {
    resetFeedback();
    setDirectoryDraft(value);
  };

  const chooseDirectory = async () => {
    resetFeedback();
    try {
      const selected = await open({ directory: true, multiple: false, defaultPath: workingDir || undefined });
      if (typeof selected === 'string') updateDirectory(selected);
    } catch (cause) {
      error.report(t('antigravityLaunch.directoryFailed', { error: String(cause) }));
    }
  };

  return createPortal(
    <div className="modal-overlay">
      <div className="modal client-launch-dialog antigravity-launch-dialog" role="dialog" aria-modal="true"
        aria-labelledby={titleId} tabIndex={-1} ref={dialog}>
        <div className="modal-header">
          <span className="client-launch-title-icon" aria-hidden="true"><AntigravityClientIcon client={client} /></span>
          <h2 id={titleId} className="client-launch-heading">
            {t(account ? 'antigravityLaunch.title' : 'instances.launchDialog.title')}
          </h2>
          <button type="button" className="modal-close" disabled={disabled} onClick={onClose} aria-label={t('common.close')}>
            <X />
          </button>
        </div>
        <div className="modal-body">
          {account && <div className="client-launch-account">
            <span>{t('common.shared.columns.account')}</span>
            <strong title={account.label}>{account.label}</strong>
            {account.badge}
          </div>}
          <div className="client-launch-options antigravity-launch-options" role="group" aria-label={t('antigravityLaunch.title')}>
            {CLIENTS.map((target) => (
              <button key={target} type="button" aria-pressed={client === target} disabled={disabled}
                onClick={() => selectClient(target)} title={ANTIGRAVITY_CLIENT_LABELS[target]}>
                <AntigravityClientIcon client={target} />
                <span>{ANTIGRAVITY_CLIENT_LABELS[target]}</span>
              </button>
            ))}
            {onOpenCodexLaunch && <button type="button" disabled={disabled} onClick={onOpenCodexLaunch} aria-label="Codex">
              {renderPlatformIcon('codex', 16)}<span>Codex</span>
            </button>}
          </div>
          {renderClientDetails?.(client, disabled || !!pathRecovery)}
          {client === 'antigravity' && onSwitchOnly && (
            <p className="client-launch-hint">{t('antigravityLaunch.desktopSwitchHint')}</p>
          )}
          {showDesktopSignInHint && (
            <p className="client-launch-hint" role="status">{t('antigravityLaunch.desktopSignInHint')}</p>
          )}
          {client === 'antigravity_ide' && (account || ideInstanceHasBoundAccount) && (
            <p className="client-launch-hint">{t('antigravityLaunch.ideSharedAccountHint')}</p>
          )}
          <PlatformLaunchPathField
            key={pathTarget}
            target={pathTarget}
            disabled={disabled}
            recovery={!!pathRecovery}
            onSaving={setPathSaving}
            onSaved={() => { if (pathRecovery) void submit(pathRecovery.action, pathRecovery.run); }}
          />
          {initializationId && <ClientInitializationStatus platform="antigravity_ide" targetId={initializationId} />}
          {pathRecovery?.switched && <p className="client-launch-hint">{t('appPath.missing.accountAlreadySwitched')}</p>}
          {isCli && <div className="antigravity-launch-cli">
            {(accountId || isolated) && <div className="antigravity-launch-acp-option">
              <label>
                <input type="checkbox" checked={isolated} disabled={disabled} onChange={(event) => {
                  setIsolateCli(event.currentTarget.checked);
                  setPathRecovery(undefined);
                  setStandaloneAcpRetry(null);
                  resetFeedback();
                }} />
                {t('antigravityLaunch.isolateCli')}
              </label>
              <p className="client-launch-hint">
                {t(isolated ? 'antigravityLaunch.isolatedHint' : 'antigravityLaunch.sharedHint')}
              </p>
            </div>}
            <CliLaunchFields
              workingDir={{
                value: workingDir,
                placeholder: t('antigravityLaunch.homeDirectory'),
                hint: t('instances.launchDialog.rememberDirectory'),
                error: directoryInvalid ? t('antigravityLaunch.invalidDirectory') : undefined,
                inputRef: directory,
                onChange: updateDirectory,
                onChoose: () => void chooseDirectory(),
              }}
              terminal={selectedTerminal} terminalOptions={terminalOptions}
              onTerminalChange={setSelectedTerminal}
              customCommand={customCommand} commandPlaceholder="agy"
              onCustomCommandChange={isolated ? undefined : (value) => { setCustomCommand(value); resetFeedback(); }}
              disabled={disabled}
            />
            {!isolated && <p className="client-launch-hint">{t('antigravityLaunch.cliAuth')}</p>}
          </div>}
          {!isolated && onSyncStandaloneAcp && <div className="antigravity-launch-acp-option">
            <label>
              <input type="checkbox" checked={syncStandaloneAcp} disabled={disabled} onChange={(event) => {
                setSyncStandaloneAcp(event.currentTarget.checked);
                resetFeedback();
              }} />
              {t('antigravityLaunch.standaloneAcp')}
            </label>
            {syncStandaloneAcp && <p className="client-launch-hint">{t('antigravityLaunch.standaloneAcpReconnect')}</p>}
          </div>}
          {!isolated && onSyncT3Code && <div className="antigravity-launch-acp-option">
            <label>
              <input type="checkbox" checked={syncT3Code} disabled={disabled} onChange={(event) => {
                setSyncT3Code(event.currentTarget.checked);
                setT3CodeRetry(null);
                resetFeedback();
              }} />
              {t('antigravityLaunch.syncT3Code')}
            </label>
            {syncT3Code && <p className="client-launch-hint">{t('antigravityLaunch.syncT3CodeHint')}</p>}
          </div>}
          {clientGuide && (
            <button type="button" className="btn btn-secondary btn-sm"
              onClick={() => void openUrl(clientGuide).catch((cause) => error.report(String(cause)))}>
              {t('settings.about.download')}
            </button>
          )}
          {upgradeRetry && <AntigravityCliUpgradeAction key={accountId} onReady={() => void submit(upgradeRetry)} />}
          <AntigravityErrorDialog accountId={resolveAccountId ? resolveAccountId(client) : accountId} message={error.message} onClose={error.clear} />
        </div>
        <div className="modal-footer">
          <button type="button" className="btn btn-secondary" disabled={disabled} onClick={onClose}>{t('common.cancel')}</button>
          {isCli && !isolated && <button type="button" className="btn btn-secondary" disabled={blocked} onClick={() => void submit('copy')}>
            {busy === 'copy' ? <RefreshCw size={16} className="loading-spinner" /> : copied ? <Check size={16} /> : <Copy size={16} />}
            {t(copied ? 'common.copied' : onPrepareCopy ? 'antigravityLaunch.switchAndCopy' : 'common.copy')}
          </button>}
            {!isolated && onSwitchOnly && <button type="button" className="btn btn-secondary" disabled={blocked} onClick={() => void submit('switch')}>
              {busy === 'switch' && <RefreshCw size={16} className="loading-spinner" />}
              {t('antigravityLaunch.switchOnly')}
            </button>}
            <button type="button" className="btn btn-primary" disabled={blocked}
              onClick={() => void submit('launch', pathRecovery?.action === 'launch' ? pathRecovery.run : undefined)}>
              {busy === 'launch' ? <RefreshCw size={16} className="loading-spinner" /> : isCli ? <Terminal size={16} /> : <Play size={16} />}
              {isolated ? t('antigravityLaunch.launchIsolated')
                : primaryLabel?.(client) ?? t(isCli ? 'instances.launchDialog.runInTerminal' : 'instances.actions.start')}
            </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
