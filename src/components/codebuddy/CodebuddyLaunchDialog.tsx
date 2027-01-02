import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { createPortal } from 'react-dom';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { open } from '@tauri-apps/plugin-dialog';
import { Check, Copy, Monitor, RefreshCw, Terminal, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useLaunchTerminalOptions } from '../../hooks/useLaunchTerminalOptions';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { CliLaunchFields } from '../CliLaunchFields';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { getCodebuddyCliLaunchCommand, getCodebuddyCliWorkingDir, getCodebuddyCliTerminalFollowStatus, installCodebuddyCliTerminalFollow, uninstallCodebuddyCliTerminalFollow, launchCodebuddyCli, type CodebuddyCliInstance, type CodebuddyCliSession, type CodebuddyCliLaunchAccount, type CodebuddyCliLaunchTarget } from '../../services/codebuddyCliService';
import { readMissingLaunchPathApp } from '../../utils/appLaunchPath';
import { presentWindowsOperationError } from '../../utils/windowsOperationDialog';
import { CODEBUDDY_CN_LAUNCH_MODE_STORAGE_KEY, previewDurableUiSetting } from '../../utils/durableUiSettings';
import { CodebuddyIcon } from '../icons/CodebuddyIcon';
import { T3CodeIcon } from '../icons/T3CodeIcon';
import { CodexIcon } from '../icons/CodexIcon';
import { getPlatformLabel } from '../../utils/platformLabel';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { ClientInitializationStatus } from '../ClientInitializationStatus';
import { PlatformLaunchPathField } from '../PlatformLaunchPathField';
import '../ClientLaunchDialog.css';
import './CodebuddyLaunchDialog.css';

type LaunchMode = 'desktop' | 'cli' | 'inject';
type InjectTarget = 'vscode' | 'jetbrains' | 'cli';

interface Props {
  account: CodebuddyCliLaunchAccount;
  instance?: CodebuddyCliInstance;
  session?: CodebuddyCliSession;
  recovery?: boolean;
  onOpenT3?: () => void;
  onOpenCodexLaunch?: () => void;
  accountLabel: string;
  plan: string;
  planClass: string;
  initialMode?: LaunchMode;
  onLaunchDesktop?: () => Promise<void>;
  onInjectVscodeExt?: () => Promise<string>;
  onInjectJetBrains?: () => Promise<string>;
  onInjectCli?: () => Promise<string>;
  onClose: (launched?: boolean) => void;
}

export function CodebuddyLaunchDialog({
  account, accountLabel, plan, planClass, instance, session, initialMode = 'desktop', onLaunchDesktop, recovery,
  onOpenT3, onOpenCodexLaunch, onInjectVscodeExt, onInjectJetBrains, onInjectCli, onClose,
}: Props) {
  const { t } = useTranslation();
  const titleId = useId();
  const dialog = useRef<HTMLFormElement>(null);
  const directory = useRef<HTMLInputElement>(null);
  const edited = useRef(false);
  const pending = useRef(false);
  const personal = 'cliLoginId' in account;
  const accountId = personal ? account.cliLoginId : account.accountId;
  const region = personal ? undefined : account.region;
  const launchModeKey = region === 'china' && onLaunchDesktop ? CODEBUDDY_CN_LAUNCH_MODE_STORAGE_KEY : undefined;
  const rememberedMode = useDurableUiSetting(launchModeKey);
  const [selectedMode, setSelectedMode] = useState<LaunchMode>();
  const mode = !personal && onLaunchDesktop
    ? selectedMode ?? (rememberedMode === 'cli' || rememberedMode === 'desktop' ? rememberedMode : initialMode)
    : 'cli';
  const [recover, setRecover] = useState(Boolean(session && recovery));
  const [workingDir, setWorkingDir] = useState(recover ? '' : instance?.workingDir ?? session?.workingDir ?? '');
  const [customCommand, setCustomCommand] = useState('');
  const [commandCopied, setCommandCopied] = useState(false);
  const [loadingDirectory, setLoadingDirectory] = useState(!instance && !session);
  const [directoryReadFailed, setDirectoryReadFailed] = useState(false);
  const [launching, setLaunching] = useState(false);
  // 注入目标独立 loading：只有被点击的目标按钮显示转圈，避免两个按钮一起转。
  const [injectTarget, setInjectTarget] = useState<InjectTarget | null>(null);
  const [confirmTarget, setConfirmTarget] = useState<InjectTarget | null>(null);
  const confirmButton = useRef<HTMLButtonElement>(null);
  const targetButton = useRef<HTMLButtonElement | null>(null);
  const confirmHintId = useId();
  const [pathSaving, setPathSaving] = useState(false);
  const [pathRecovery, setPathRecovery] = useState<{ copy: boolean; revision: number }>();
  const [error, setError] = useState<string>();
  const [followStatus, setFollowStatus] = useState<Awaited<ReturnType<typeof getCodebuddyCliTerminalFollowStatus>>>();
  const [followBusy, setFollowBusy] = useState(false);
  const [invalidDirectory, setInvalidDirectory] = useState(false);
  const isCli = mode === 'cli';
  const isInject = mode === 'inject';
  const canInject = !!(onInjectVscodeExt || onInjectJetBrains || onInjectCli);
  const pathTarget = isCli ? 'codebuddy_cli' : region === 'china' ? 'codebuddy_cn' : 'codebuddy';
  const disabled = launching || pathSaving;
  const { terminalOptions, selectedTerminal, setSelectedTerminal } = useLaunchTerminalOptions(isCli);
  const cliTarget: CodebuddyCliLaunchTarget = session ? {
    kind: 'session', cliLoginId: accountId, session: { project: session.project, sessionId: session.sessionId },
    ...(recover ? { workingDir: workingDir.trim() } : {}),
  } : instance ? {
    kind: 'instance', id: instance.id, cliLoginId: accountId,
    workingDir: workingDir.trim() !== instance.workingDir ? workingDir.trim() : undefined,
  } : {
    kind: 'account', account, workingDir: workingDir.trim() || undefined, rememberWorkingDir: true,
  };
  const directoryPending = isCli && loadingDirectory && !edited.current;
  const title = t('codebuddyCli.launchTitle', {
    app: personal ? t('nav.codebuddyCli') : region === 'china' ? t('nav.codebuddyCn') : t('nav.codebuddy'),
  });
  const launchLabel = t(session ? 'codebuddyCliLogin.continue' : isInject ? 'codebuddyCn.injectToEditors' : isCli ? 'instances.launchDialog.runInTerminal' : 'codebuddyCli.launchDesktop');
  const LaunchIcon = isCli ? Terminal : Monitor;

  useModalFocusTrap(dialog, true);
  useEscCloseTopmost(true, () => {
    if (disabled) return;
    if (confirmTarget) cancelInject();
    else onClose();
  }, dialog);

  useEffect(() => {
    if (confirmTarget) confirmButton.current?.focus();
  }, [confirmTarget]);

  // Terminal-follow is opt-in: load its status for display; nothing is
  // installed automatically.
  useEffect(() => {
    if (!isCli || personal) return;
    let active = true;
    void getCodebuddyCliTerminalFollowStatus()
      .then((status) => { if (active) setFollowStatus(status); })
      .catch(() => { if (active) setFollowStatus(undefined); });
    return () => { active = false; };
  }, [isCli, personal]);

  async function toggleTerminalFollow() {
    if (followBusy) return;
    setFollowBusy(true);
    setError(undefined);
    try {
      const installed = (followStatus?.installedProfilePaths.length ?? 0) > 0;
      const status = installed
        ? await uninstallCodebuddyCliTerminalFollow()
        : await installCodebuddyCliTerminalFollow();
      setFollowStatus(status);
    } catch (reason) {
      setError(t('messages.actionFailed', { action: t('codebuddyCli.followTitle'), error: String(reason) }));
    } finally {
      setFollowBusy(false);
    }
  }

  useEffect(() => {
    if (session || instance) return;
    let active = true;
    void getCodebuddyCliWorkingDir(region ? { region, accountId } : { cliLoginId: accountId })
      .then((saved) => {
        if (active && !edited.current && saved) setWorkingDir(saved);
      })
      .catch(() => { if (active && !edited.current) setDirectoryReadFailed(true); })
      .finally(() => { if (active) setLoadingDirectory(false); });
    return () => { active = false; };
  }, [accountId, region, session, instance]);

  function selectMode(nextMode: LaunchMode) {
    setSelectedMode(nextMode);
    // launch_mode 的注册契约只承认 desktop/cli；注入是会话内操作，不持久化。
    if (launchModeKey && nextMode !== rememberedMode && nextMode !== 'inject') {
      previewDurableUiSetting(launchModeKey, nextMode);
    }
    if (nextMode === mode) return;
    setConfirmTarget(null);
    setPathRecovery(undefined);
    setError(undefined);
    setInvalidDirectory(false);
    setCommandCopied(false);
  }

  function updateDirectory(value: string) {
    edited.current = true;
    setWorkingDir(value);
    setCommandCopied(false);
    setDirectoryReadFailed(false);
    setInvalidDirectory(false);
    setError(undefined);
  }

  async function chooseDirectory() {
    try {
      const selected = await open({ directory: true, multiple: false, defaultPath: workingDir || undefined });
      if (selected) updateDirectory(selected);
    } catch (reason) {
      setError(t('messages.actionFailed', { action: t('codebuddyCli.chooseDirectory'), error: String(reason) }));
    }
  }

  async function run(copy: boolean) {
    if (pending.current || directoryPending) return;
    if ((instance || recover) && !workingDir.trim()) {
      setInvalidDirectory(true);
      directory.current?.focus();
      return;
    }
    pending.current = true;
    setLaunching(true);
    setError(undefined);
    setInvalidDirectory(false);
    setCommandCopied(false);
    try {
      if (isCli) {
        if (copy) {
          const command = await getCodebuddyCliLaunchCommand(cliTarget, personal ? undefined : customCommand);
          try {
            await writeText(command);
          } catch {
            setError(t('common.shared.export.copyFailed'));
            return;
          }
          setPathRecovery(undefined);
          setCommandCopied(true);
          return;
        }
        await launchCodebuddyCli(cliTarget, selectedTerminal, personal ? undefined : customCommand);
      } else {
        await onLaunchDesktop?.();
      }
      onClose(true);
    } catch (reason) {
      const code = String(reason).replace(/^Error: /, '');
      if (personal && (code === 'cliLoginRequired' || code === 'cliRuntimeMissing')) {
        setError(t(code === 'cliLoginRequired' ? 'common.shared.oauth.reauthorizationRequired' : 'codebuddyCliLogin.runtime'));
        return;
      }
      if (!personal && ((isCli && code === 'cliMissing') || readMissingLaunchPathApp(reason) === pathTarget)) {
        setPathRecovery((previous) => ({ copy, revision: (previous?.revision ?? 0) + 1 }));
        return;
      }
      setPathRecovery(undefined);
      if (isCli) {
        if (session && !recover && code === 'workingDirInvalid') {
          setWorkingDir('');
          setRecover(true);
          setError(t('codebuddyCliLogin.originalMissing'));
          requestAnimationFrame(() => directory.current?.focus());
        } else if (code === 'workingDirInvalid') {
          setInvalidDirectory(true);
          requestAnimationFrame(() => directory.current?.focus());
        } else {
          setError(t(`codebuddyCli.errors.${code}`, { defaultValue: t('codebuddyCli.errors.launchFailed') }));
        }
      } else if (onLaunchDesktop && !presentWindowsOperationError({
        error: reason,
        operation: 'launch_app',
        retry: onLaunchDesktop,
        manualContinue: onLaunchDesktop,
        onResolved: () => onClose(true),
      })) {
        setError(t('messages.actionFailed', { action: launchLabel, error: code }));
      }
    } finally {
      pending.current = false;
      setLaunching(false);
    }
  }

  function requestInject(target: InjectTarget, button: HTMLButtonElement) {
    targetButton.current = button;
    setError(undefined);
    setConfirmTarget(target);
  }

  function cancelInject() {
    setConfirmTarget(null);
    targetButton.current?.focus();
  }

  async function runInject() {
    const target = confirmTarget;
    const actions: Record<InjectTarget, (() => Promise<string>) | undefined> = {
      vscode: onInjectVscodeExt,
      jetbrains: onInjectJetBrains,
      cli: onInjectCli,
    };
    const action = target ? actions[target] : undefined;
    if (disabled || pending.current || !target || !action) return;
    setConfirmTarget(null);
    pending.current = true;
    setInjectTarget(target);
    setLaunching(true);
    setError(undefined);
    setPathRecovery(undefined);
    try {
      await action();
      // 成功后关闭弹窗：结果由页面内的内联提示呈现（与其它 role="status" 提示同一风格）。
      onClose(true);
    } catch (reason) {
      const code = String(reason).replace(/^Error: /, '');
      const label = t(target === 'vscode' ? 'codebuddyCn.injectToVSCodeExt' : target === 'jetbrains' ? 'codebuddyCn.injectToJetBrains' : 'codebuddyCn.injectToCli');
      setError(t('messages.actionFailed', { action: label, error: code }));
    } finally {
      pending.current = false;
      setLaunching(false);
      setInjectTarget(null);
    }
  }

  return createPortal(
    <div className="modal-overlay">
      <form
        className="modal client-launch-dialog codebuddy-launch-dialog"
        ref={dialog}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onSubmit={(event: FormEvent) => { event.preventDefault(); if (!disabled && !isInject) void run(false); }}
      >
        <div className="modal-header">
          <span className="client-launch-title-icon" aria-hidden="true"><CodebuddyIcon /></span>
          <h2 id={titleId} className="client-launch-heading" title={title}>
            {title}
          </h2>
          <button type="button" className="modal-close" onClick={() => onClose()} disabled={disabled} aria-label={t('common.close')}>
            <X />
          </button>
        </div>
        <div className="modal-body">
          <div className="client-launch-account">
            <span>{t('codebuddyCli.account')}</span>
            <strong title={accountLabel}>{accountLabel}</strong>
            <span className={`tier-badge account-picker-plan ${planClass}`} title={plan}>{plan}</span>
          </div>
          {(session || instance) && (
            <div className="cb-cli-launch-context">
              <strong title={session?.title || instance?.name}>{session?.title || instance?.name || session?.sessionId}</strong>
              {session && <span title={session.workingDir}>{session.workingDir}</span>}
            </div>
          )}
          {personal && !session && (
            <div className="client-launch-options client-launch-options-equal" role="group" aria-label={t('instances.form.launchMode')}>
              <button type="button" aria-pressed="true" disabled={disabled} title={t('nav.codebuddyCli')}>
                <Terminal size={15} aria-hidden="true" /><span>{t('nav.codebuddyCli')}</span>
              </button>
              {onOpenT3 && (
                <button type="button" disabled={disabled} onClick={onOpenT3} title={getPlatformLabel('t3code', t)}>
                  <T3CodeIcon size={16} /><span>{getPlatformLabel('t3code', t)}</span>
                </button>
              )}
              {onOpenCodexLaunch && (
                <button type="button" disabled={disabled} onClick={onOpenCodexLaunch}
                  title={t('codex.launchPreview.title')} aria-haspopup="dialog">
                  <CodexIcon size={16} /><span>{t('nav.codex')}</span>
                </button>
              )}
            </div>
          )}
          {!personal && onLaunchDesktop && <div className="client-launch-options codebuddy-launch-modes" role="group" aria-label={t('instances.form.launchMode')}>
            <button type="button" aria-pressed={!isCli && !isInject} disabled={disabled} onClick={() => selectMode('desktop')}>
              <Monitor size={14} aria-hidden="true" />
              <span title={t('instances.form.launchModeApp')}>{t('instances.form.launchModeApp')}</span>
            </button>
            <button type="button" aria-pressed={isCli} disabled={disabled} onClick={() => selectMode('cli')}>
              <Terminal size={14} aria-hidden="true" />
              <span>CLI</span>
            </button>
            {canInject && <button type="button" aria-pressed={isInject} disabled={disabled} onClick={() => selectMode('inject')}>
              <Monitor size={14} aria-hidden="true" />
              <span>{t('codebuddyCn.injectToEditors')}</span>
            </button>}
          </div>}
          {!personal && !isInject && <PlatformLaunchPathField
            key={pathTarget}
            target={pathTarget}
            disabled={disabled}
            recovery={pathRecovery?.revision}
            onSaving={setPathSaving}
            onSaved={() => { if (pathRecovery) void run(pathRecovery.copy); }}
          />}
          {isCli && (
            <div className="codebuddy-launch-cli-fields">
              <CliLaunchFields workingDir={session && !recover ? undefined : {
                value: workingDir, inputRef: directory,
                placeholder: t(loadingDirectory ? 'common.loading' : recover ? 'codebuddyCli.chooseDirectory' : 'codebuddyCli.homeDirectory'),
                hint: t(recover ? 'codebuddyCliLogin.copyHelp' : instance ? 'codebuddyCliLogin.instanceDirectory' : 'codebuddyCli.rememberDirectory'),
                error: invalidDirectory ? t('codebuddyCli.errors.workingDirInvalid') : undefined,
                onChange: updateDirectory, onChoose: () => void chooseDirectory(),
              }}
                terminal={selectedTerminal} terminalOptions={terminalOptions} onTerminalChange={setSelectedTerminal}
                customCommand={customCommand} commandPlaceholder="codebuddy"
                onCustomCommandChange={personal ? undefined : (value) => { setCustomCommand(value); setCommandCopied(false); setError(undefined); }}
                disabled={disabled} />
            </div>
          )}
          {personal && <p className="client-launch-hint">{t('codebuddyCliLogin.terminalHint')}</p>}
          {!personal && isCli && (
            <div className="codebuddy-launch-follow">
              <p className="client-launch-hint">{t('codebuddyCli.followHint')}</p>
              <div className="codebuddy-follow-row">
                <span aria-live="polite">
                  {followStatus
                    ? t((followStatus.installedProfilePaths.length ?? 0) > 0 ? 'codebuddyCli.followEnabled' : 'codebuddyCli.followDisabled')
                    : t('common.loading')}
                </span>
                {followStatus && (
                  <button type="button" className="btn btn-secondary" disabled={followBusy}
                    onClick={() => void toggleTerminalFollow()}>
                    {followBusy
                      ? <RefreshCw size={14} className="loading-spinner" />
                      : null}
                    {t((followStatus.installedProfilePaths.length ?? 0) > 0 ? 'codebuddyCli.followUninstall' : 'codebuddyCli.followInstall')}
                  </button>
                )}
              </div>
            </div>
          )}
          {isInject && (
            <div className="codebuddy-launch-inject">
              <p className="client-launch-hint">{t('codebuddyCn.injectHint')}</p>
              {onInjectVscodeExt && (
                <button type="button" className="btn btn-primary codebuddy-inject-target" disabled={disabled} onClick={(event) => requestInject('vscode', event.currentTarget)}>
                  {injectTarget === 'vscode' ? <RefreshCw size={16} className="loading-spinner" /> : <Monitor size={16} aria-hidden="true" />}
                  {t('codebuddyCn.injectToVSCodeExt')}
                </button>
              )}
              {onInjectJetBrains && (
                <button type="button" className="btn btn-primary codebuddy-inject-target" disabled={disabled} onClick={(event) => requestInject('jetbrains', event.currentTarget)}>
                  {injectTarget === 'jetbrains' ? <RefreshCw size={16} className="loading-spinner" /> : <Monitor size={16} aria-hidden="true" />}
                  {t('codebuddyCn.injectToJetBrains')}
                </button>
              )}
              {onInjectCli && (
                <button type="button" className="btn btn-primary codebuddy-inject-target" disabled={disabled} onClick={(event) => requestInject('cli', event.currentTarget)}>
                  {injectTarget === 'cli' ? <RefreshCw size={16} className="loading-spinner" /> : <Terminal size={16} aria-hidden="true" />}
                  {t('codebuddyCn.injectToCli')}
                </button>
              )}
              {confirmTarget && (
                <section className="codebuddy-inject-confirm" aria-labelledby={confirmHintId}>
                  <strong>
                    {t(confirmTarget === 'vscode' ? 'codebuddyCn.injectToVSCodeExt' : confirmTarget === 'jetbrains' ? 'codebuddyCn.injectToJetBrains' : 'codebuddyCn.injectToCli')}
                  </strong>
                  <p id={confirmHintId}>{t(confirmTarget === 'cli' ? 'codebuddyCn.injectConfirmCli' : 'codebuddyCn.injectConfirm')}</p>
                  <div className="codebuddy-inject-confirm-actions">
                    <button type="button" className="btn btn-secondary" onClick={cancelInject}>{t('common.cancel')}</button>
                    <button type="button" className="btn btn-primary" ref={confirmButton} aria-describedby={confirmHintId}
                      onClick={() => void runInject()}>{t('common.confirm')}</button>
                  </div>
                </section>
              )}
            </div>
          )}
          {!isCli && !isInject && <ClientInitializationStatus platform={region === 'china' ? 'codebuddy_cn' : 'codebuddy'} targetId="__default__" />}
          <ModalErrorMessage
            message={error ?? (isCli && directoryReadFailed
              ? t('codebuddyCli.errors.storageError')
              : undefined)}
            position="bottom"
          />
        </div>
        <div className="modal-footer">
          <button type="button" className="btn btn-secondary" onClick={() => onClose()} disabled={disabled}>{t('common.cancel')}</button>
          {isCli && <button type="button" className="btn btn-secondary" disabled={disabled || directoryPending}
            onClick={() => void run(true)}>
            {commandCopied ? <Check size={16} /> : <Copy size={16} />}
            {t(commandCopied ? 'common.copied' : 'common.copy')}
          </button>}
          {!isInject && <button type="submit" className="btn btn-primary" disabled={disabled || directoryPending}>
            {launching ? <RefreshCw size={16} className="loading-spinner" /> : <LaunchIcon size={16} />}
            {launching ? t('common.loading') : launchLabel}
          </button>}
        </div>
      </form>
    </div>,
    document.body,
  );
}
