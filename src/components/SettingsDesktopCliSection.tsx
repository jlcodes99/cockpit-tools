import { useEffect, useState } from 'react';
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

type CliAction = 'desktop_cli_status' | 'desktop_cli_install' | 'desktop_cli_add_to_path';
type McpConfigFormat = 'codex' | 'json';
type ExportAction = 'verify' | McpConfigFormat | 'skill' | 'skillPrompt' | 'mcpPrompt' | 'setupPrompt';

export function SettingsDesktopCliSection() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<CliStatus>();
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

  return (
    <section className="settings-group settings-desktop-cli" aria-labelledby="settings-desktop-cli-title">
      <div className="settings-row settings-desktop-cli-summary">
        <div className="settings-desktop-cli-info">
          <h3 id="settings-desktop-cli-title" className="row-title">{t('settings.commandLine.title')}</h3>
          <p className="row-desc">{t('settings.commandLine.description')}</p>
          <div className="settings-desktop-cli-status" aria-live="polite">
            {busy && !status && <span>{t('common.loading')}</span>}
            {status && (
              <>
                {!status.installed && <span>{status.bundled ? t('settings.commandLine.notInstalled') : t('settings.commandLine.notBundled')}</span>}
                {status.installed && (
                  <span>{status.onPath === true ? t('settings.commandLine.onPath') : status.onPath === false ? t('settings.commandLine.offPath') : t('settings.commandLine.pathUnknown')}</span>
                )}
                <span>{status.hostReady ? t('settings.commandLine.hostReady') : t('settings.commandLine.hostUnavailable')}</span>
              </>
            )}
          </div>
          {status?.installed && status.installPath && (
            <code className="settings-desktop-cli-text" title={status.installPath}>{status.installPath}</code>
          )}
          {status?.shadowedBy && (
            <p className="row-desc settings-desktop-cli-text" title={t('settings.commandLine.shadowed', { path: status.shadowedBy })}>
              {t('settings.commandLine.shadowed', { path: status.shadowedBy })}
            </p>
          )}
        </div>
        <div className="settings-desktop-cli-actions">
          {showInstall && (
            <button className="btn btn-sm btn-primary" type="button" disabled={busy} onClick={() => void run('desktop_cli_install')}>
              {status.updateAvailable ? t('settings.commandLine.update') : t('settings.commandLine.install')}
            </button>
          )}
          {showAddPath && (
            <button className="btn btn-sm btn-primary" type="button" disabled={busy} onClick={() => void run('desktop_cli_add_to_path')}>
              {t('settings.commandLine.addToPath')}
            </button>
          )}
          <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void run('desktop_cli_status')}>
            {busy ? t('common.loading') : t('common.refresh')}
          </button>
        </div>
      </div>
      {verificationCommand && (
        <div className="settings-row settings-desktop-cli-verify">
          <div className="settings-desktop-cli-info">
            <p className="row-desc">{t('settings.commandLine.verify')}</p>
            <code className="settings-desktop-cli-text" title={verificationCommand}>{verificationCommand}</code>
          </div>
          <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void exportIntegration('verify')}>
            {completed === 'verify' ? t('common.copied') : t('common.copy')}
          </button>
        </div>
      )}
      {status && (
        <div className="settings-row settings-desktop-cli-integration">
          <div className="settings-desktop-cli-info">
            <p className="row-title">{t('settings.commandLine.aiSetup')}</p>
          </div>
          <div className="settings-desktop-cli-actions">
            <button className="btn btn-sm btn-primary" type="button" disabled={busy || !canCopyMcp || !status.skillCommand} onClick={() => void exportIntegration('setupPrompt')}>
              {completed === 'setupPrompt' ? t('common.copied') : t('settings.commandLine.copySetupPrompt')}
            </button>
          </div>
        </div>
      )}
      {status && (
        <div className="settings-row settings-desktop-cli-integration">
          <div className="settings-desktop-cli-info">
            <p className="row-title">{t('settings.commandLine.mcpTitle')}</p>
          </div>
          <div className="settings-desktop-cli-actions">
            {canCopyMcp && (
              <>
                <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void exportIntegration('codex')}>
                  {completed === 'codex' ? t('common.copied') : t('settings.commandLine.copyCodexMcp')}
                </button>
                <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void exportIntegration('json')}>
                  {completed === 'json' ? t('common.copied') : t('settings.commandLine.copyJsonMcp')}
                </button>
              </>
            )}
            <button className="btn btn-sm btn-secondary" type="button" disabled={busy || !canCopyMcp} onClick={() => void exportIntegration('mcpPrompt')}>
              {completed === 'mcpPrompt' ? t('common.copied') : t('settings.commandLine.copyMcpPrompt')}
            </button>
          </div>
        </div>
      )}
      {status && (
        <div className="settings-row settings-desktop-cli-integration">
          <div className="settings-desktop-cli-info">
            <p className="row-title">{t('settings.commandLine.skillTitle')}</p>
          </div>
          <div className="settings-desktop-cli-actions">
            <button className="btn btn-sm btn-secondary" type="button" disabled={busy} onClick={() => void exportIntegration('skill')}>
              {completed === 'skill' ? t('settings.commandLine.skillExported') : t('settings.commandLine.exportSkill')}
            </button>
            <button className="btn btn-sm btn-secondary" type="button" disabled={busy || !canCopyMcp || !status.skillCommand} onClick={() => void exportIntegration('skillPrompt')}>
              {completed === 'skillPrompt' ? t('common.copied') : t('settings.commandLine.copySkillPrompt')}
            </button>
          </div>
        </div>
      )}
      {error && <p className="settings-desktop-cli-error" role="alert">{t('settings.commandLine.error', { error })}</p>}
    </section>
  );
}
