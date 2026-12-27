import { useEffect, useState } from 'react';
import { Bot, ChevronDown, Download, Blocks, Cable, Copy, RefreshCw, SquareTerminal } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { useTranslation } from 'react-i18next';

interface CliStatus {
  supported: boolean;
  bundled: boolean;
  installed: boolean;
  updateAvailable: boolean;
  onPath: boolean | null;
  canAddToPath: boolean;
  hostReady: boolean;
  installPath: string | null;
  shadowedBy: string | null;
  verificationCommand: string | null;
  skillCommand: string | null;
}

const tools = [
  { id: 'title', Icon: SquareTerminal },
  { id: 'aiSetup', Icon: Bot },
  { id: 'mcpTitle', Icon: Cable },
  { id: 'skillTitle', Icon: Blocks },
] as const;

type ToolId = (typeof tools)[number]['id'];
type CliAction = 'desktop_cli_status' | 'desktop_cli_install' | 'desktop_cli_add_to_path';
type McpConfigFormat = 'codex' | 'json';
type ExportAction = 'verify' | McpConfigFormat | 'skill' | 'skillPrompt' | 'mcpPrompt' | 'setupPrompt';

export function SettingsDesktopCliSection() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<CliStatus>();
  const [expanded, setExpanded] = useState<ToolId>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState('');
  const [completed, setCompleted] = useState<ExportAction>();

  useEffect(() => {
    let active = true;
    void invoke<CliStatus>('desktop_cli_status').then((result) => {
      if (active) setStatus(result);
    }).catch((cause: unknown) => {
      if (active) setError(String(cause));
    }).finally(() => {
      if (active) setBusy(false);
    });
    return () => { active = false; };
  }, []);

  if (status && !status.supported) return null;

  async function run(action: CliAction) {
    setBusy(true);
    setError('');
    setCompleted(undefined);
    try {
      setStatus(await invoke<CliStatus>(action));
    } catch (cause) {
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function exportIntegration(action: ExportAction) {
    setError('');
    setCompleted(undefined);
    setBusy(true);
    try {
      if (action === 'skill') {
        if (!await invoke<boolean>('desktop_cli_export_skill')) return;
      } else if (action === 'skillPrompt') {
        if (!status?.skillCommand) return;
        await writeText(`${t('settings.commandLine.skillPrompt')}\n\n${status.skillCommand}`);
      } else if (action === 'mcpPrompt' || action === 'setupPrompt') {
        if (action === 'setupPrompt' && !status?.skillCommand) return;
        const config = await invoke<string>('desktop_cli_mcp_config', { format: 'json' });
        const mcpPrompt = `${t('settings.commandLine.mcpPrompt')}\n\n${config}`;
        await writeText(action === 'setupPrompt'
          ? `${t('settings.commandLine.skillPrompt')}\n\n${status?.skillCommand}\n\n${mcpPrompt}`
          : mcpPrompt);
      } else {
        const text = action === 'verify'
          ? status?.verificationCommand
          : await invoke<string>('desktop_cli_mcp_config', { format: action });
        if (!text) return;
        await writeText(text);
      }
      setCompleted(action);
    } catch (cause) {
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  }

  const showInstall = status?.bundled && (!status.installed || status.updateAvailable);
  const showAddPath = status?.installed && status.onPath !== true && status.canAddToPath && !status.shadowedBy;
  const verificationCommand = status?.verificationCommand;
  const canCopyMcp = status?.installed && !status.updateAvailable;

  const pathState = !status?.installed
    ? t(status?.bundled ? 'settings.commandLine.notInstalled' : 'settings.commandLine.notBundled')
    : status.onPath === null
      ? t('settings.commandLine.pathUnknown')
      : t(status.onPath ? 'settings.commandLine.onPath' : 'settings.commandLine.offPath');
  const hostState = t(status?.hostReady ? 'settings.commandLine.hostReady' : 'settings.commandLine.hostUnavailable');
  const summary = !status ? (busy ? t('common.loading') : t('common.failed'))
    : status.updateAvailable ? t('settings.commandLine.updateAvailable')
    : !status.onPath ? pathState : hostState;
  const ready = status?.onPath && status.hostReady && !status.updateAvailable;
  const install = showInstall && (
    <button className="btn btn-sm btn-primary" type="button" disabled={busy} onClick={() => void run('desktop_cli_install')}>
      <Download size={14} />{t(status.updateAvailable ? 'settings.commandLine.update' : 'settings.commandLine.install')}
    </button>
  );

  function exportButton(action: ExportAction, label: string) {
    const exported = action === 'skill';
    return (
      <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void exportIntegration(action)}>
        {exported ? <Download size={14} /> : <Copy size={14} />}
        {completed === action ? t(exported ? 'settings.commandLine.skillExported' : 'common.copied') : label}
      </button>
    );
  }

  function renderTool(id: ToolId) {
    if (id === 'title') return (
      <>
        <p>{t('settings.commandLine.description')}</p>
        {status && (
          <div className="settings-cli-state">
            <span>{pathState}</span><span>{hostState}</span>
          </div>
        )}
        {status?.installed && status.installPath && <code dir="ltr">{status.installPath}</code>}
        {status?.shadowedBy && (
          <p className="settings-cli-warning">{t('settings.commandLine.shadowed', { path: status.shadowedBy })}</p>
        )}
        <div className="settings-cli-actions">
          {install}
          {showAddPath && (
            <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void run('desktop_cli_add_to_path')}>
              {t('settings.commandLine.addToPath')}
            </button>
          )}
          <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void run('desktop_cli_status')}>
            <RefreshCw size={14} />{busy ? t('common.loading') : t('common.refresh')}
          </button>
        </div>
        {verificationCommand && (
          <>
            <p>{t('settings.commandLine.verify')}</p>
            <div className="settings-cli-verify">
              <code dir="ltr">{verificationCommand}</code>
              {exportButton('verify', t('common.copy'))}
            </div>
          </>
        )}
      </>
    );

    const descriptions = {
      aiSetup: t('settings.commandLine.setupDesc'),
      mcpTitle: t('settings.commandLine.mcpDesc'),
      skillTitle: t('settings.commandLine.skillDesc'),
    };
    return (
      <>
        <p>{descriptions[id]}</p>
        <div className="settings-cli-actions">
          {id === 'skillTitle' && exportButton('skill', t('settings.commandLine.exportSkill'))}
          {!canCopyMcp ? (
            <>
              <span className="settings-cli-warning">{summary}</span>
              {install}
            </>
          ) : (
            <>
              {id === 'aiSetup' && status?.skillCommand && exportButton('setupPrompt', t('settings.commandLine.copySetupPrompt'))}
              {id === 'mcpTitle' && (
                <>
                  {exportButton('mcpPrompt', t('settings.commandLine.copyMcpPrompt'))}
                  {exportButton('codex', t('settings.commandLine.copyCodexMcp'))}
                  {exportButton('json', t('settings.commandLine.copyJsonMcp'))}
                </>
              )}
              {id === 'skillTitle' && status?.skillCommand && exportButton('skillPrompt', t('settings.commandLine.copySkillPrompt'))}
            </>
          )}
        </div>
      </>
    );
  }

  return (
    <section className="settings-desktop-cli" aria-labelledby="settings-desktop-cli-title">
      <h3 id="settings-desktop-cli-title">{t('workspaceUi.developerTools')}</h3>
      {tools.map(({ id, Icon }) => {
        const isCli = id === 'title';
        if (!status && !isCli) return null;
        const isOpen = expanded === id;
        const panel = 'settings-cli-' + id;
        return (
          <div className="settings-cli-item" key={id}>
            <button type="button" className="workspace-plain-btn settings-cli-trigger"
              data-workspace-field={'settings.commandLine.' + id}
              aria-expanded={isOpen} aria-controls={panel}
              onClick={() => {
                setExpanded(isOpen ? undefined : id);
                setCompleted(undefined);
              }}>
              <Icon size={17} aria-hidden />
              <span className="settings-cli-name">{t(`settings.commandLine.${id}`)}</span>
              {isCli && <span className={`settings-cli-summary${ready ? ' ready' : ''}`} aria-live="polite">{summary}</span>}
              <ChevronDown size={15} aria-hidden />
            </button>
            <div id={panel} className="settings-cli-body" hidden={!isOpen}>
              {isOpen && renderTool(id)}
            </div>
          </div>
        );
      })}
      {error && <p className="settings-cli-error" role="alert">{t('settings.commandLine.error', { error })}</p>}
    </section>
  );
}
