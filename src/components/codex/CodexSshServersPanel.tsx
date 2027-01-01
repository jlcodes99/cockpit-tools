import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  Check,
  Square,
  SquareCheck,
  KeyRound,
  Pencil,
  PlugZap,
  RefreshCw,
  Server,
  Trash2,
  X,
} from 'lucide-react';
import { useSshServerStore } from '../../stores/useSshServerStore';
import { restartableUpload, sshRefreshMessageKey, sshSyncClass, sshSyncSucceeded } from '../../utils/sshSyncStatus';
import type {
  SshAuthConfig,
  SshCodexSyncResult,
  SshServer,
  SshServerDraft,
  SshCodexSyncStatus,
} from '../../types/sshServer';

interface FormState {
  id?: string;
  name: string;
  host: string;
  port: string;
  username: string;
  codexHome: string;
  authKind: 'agent' | 'private_key_file';
  privateKeyPath: string;
  syncOnSwitch: boolean;
  builtinOpenaiRelay: boolean;
}

const emptyForm: FormState = {
  name: '',
  host: '',
  port: '22',
  username: '',
  codexHome: '~/.codex',
  authKind: 'agent',
  privateKeyPath: '',
  syncOnSwitch: true,
  builtinOpenaiRelay: false,
};

function formFromServer(server: SshServer): FormState {
  return {
    id: server.id,
    name: server.name,
    host: server.host,
    port: String(server.port || 22),
    username: server.username,
    codexHome: server.codex_home || '~/.codex',
    authKind: server.auth.kind,
    privateKeyPath: server.auth.kind === 'private_key_file' ? server.auth.path : '',
    syncOnSwitch: server.sync_on_codex_switch,
    builtinOpenaiRelay: server.builtin_openai_relay,
  };
}

function draftFromForm(form: FormState): SshServerDraft {
  const auth: SshAuthConfig =
    form.authKind === 'private_key_file'
      ? { kind: 'private_key_file', path: form.privateKeyPath.trim() }
      : { kind: 'agent' };
  return {
    id: form.id,
    name: form.name.trim(),
    host: form.host.trim(),
    port: Number.parseInt(form.port, 10) || 22,
    username: form.username.trim(),
    codex_home: form.codexHome.trim() || '~/.codex',
    auth,
    sync_on_codex_switch: form.syncOnSwitch,
    builtin_openai_relay: form.builtinOpenaiRelay,
  };
}

function formatSyncTime(timestamp?: number) {
  if (!timestamp) return '';
  return new Date(timestamp * 1000).toLocaleString();
}

interface CodexSshServersPanelProps {
  /** 嵌入设置弹框时隐藏顶部大标题区 */
  embedded?: boolean;
}

export function CodexSshServersPanel({ embedded = false }: CodexSshServersPanelProps) {
  const { t } = useTranslation();
  const {
    servers,
    selectedServerIds,
    loading,
    error,
    lastSyncResult,
    fetchServers,
    upsertServer,
    deleteServer,
    setServerSelected,
    testConnection,
    syncNow,
    applySyncResult,
  } = useSshServerStore();
  const [form, setForm] = useState<FormState>(emptyForm);
  const [saving, setSaving] = useState(false);
  const [busyServerId, setBusyServerId] = useState<string | null>(null);
  const [selecting, setSelecting] = useState(false);
  const [localMessage, setLocalMessage] = useState<{
    kind: 'success' | 'warning' | 'error';
    text: string;
  } | null>(null);

  const feedback = useRef<HTMLDivElement>(null);
  const fields = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (localMessage?.kind === 'error' || (error && !localMessage)) {
      feedback.current?.scrollIntoView({ block: 'nearest' });
    }
  }, [error, localMessage]);

  const syncMessage = (sync: SshCodexSyncStatus) => {
    const key = sshRefreshMessageKey(sync);
    if (key) return t(`codex.ssh.${key}`);
    return sync.error ?? t('codex.ssh.syncFailed', 'SSH 同步失败');
  };

  useEffect(() => {
    void fetchServers();
  }, [fetchServers]);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    listen<SshCodexSyncResult>('codex:ssh-sync-result', (event) => {
      applySyncResult(event.payload);
      setLocalMessage({
        kind: sshSyncSucceeded(event.payload) ? 'success' : 'warning',
        text: `${event.payload.server_name}: ${sshSyncSucceeded(event.payload)
          ? t('codex.ssh.syncVerified', 'SSH 已校验同步成功')
          : syncMessage(event.payload)}`,
      });
    }).then((dispose) => {
      if (disposed) {
        dispose();
        return;
      }
      unlisten = dispose;
    });
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, [applySyncResult, t]);

  const handleSubmit = async () => {
    setSaving(true);
    setLocalMessage(null);
    try {
      const draft = draftFromForm(form);
      await upsertServer(draft);
      setForm(emptyForm);
      setLocalMessage({ kind: 'success', text: t('common.saved', '已保存') });
    } catch (err) {
      setLocalMessage({ kind: 'error', text: String(err) });
    } finally {
      setSaving(false);
    }
  };

  const handleTest = async (serverId: string) => {
    setBusyServerId(serverId);
    setLocalMessage(null);
    try {
      await testConnection(serverId);
      setLocalMessage({
        kind: 'success',
        text: t('codex.ssh.connectionOk', '连接成功'),
      });
    } catch (err) {
      setLocalMessage({ kind: 'error', text: String(err) });
    } finally {
      setBusyServerId(null);
    }
  };

  const handleSelect = async (serverId: string, selected: boolean) => {
    setLocalMessage(null);
    setSelecting(true);
    try {
      await setServerSelected(serverId, selected);
    } catch (err) {
      setLocalMessage({ kind: 'error', text: String(err) });
    } finally {
      setSelecting(false);
    }
  };

  const handleSync = async (serverId: string, restartFor?: string) => {
    setBusyServerId(serverId);
    setLocalMessage(null);
    try {
      const result = await syncNow(serverId, restartFor);
      setLocalMessage({
        kind: sshSyncSucceeded(result) ? 'success' : 'warning',
        text: sshSyncSucceeded(result)
          ? t('codex.ssh.syncVerified', 'SSH 已校验同步成功')
          : syncMessage(result),
      });
    } catch (err) {
      setLocalMessage({ kind: 'error', text: String(err) });
    } finally {
      setBusyServerId(null);
    }
  };

  const refreshButton = embedded && (
    <button
      className="btn btn-secondary icon-only"
      type="button"
      title={t('common.refresh', '刷新')}
      aria-label={t('common.refresh', '刷新')}
      onClick={() => void fetchServers()}
      disabled={loading}
    >
      <RefreshCw size={14} className={loading ? 'spin' : undefined} />
    </button>
  );

  return (
    <div className={`codex-ssh-panel${embedded ? ' codex-ssh-panel--embedded' : ''}`}>
      {!embedded && (
        <div className="codex-ssh-panel__header">
          <div className="codex-ssh-panel__header-copy">
            <h2 className="codex-ssh-panel__title">
              {t('codex.ssh.title', 'SSH 服务器')}
            </h2>
            <p className="codex-ssh-panel__subtitle">
              {t(
                'codex.ssh.subtitle',
                '选中的服务器会同步当前 Codex 账号，或通过 SSH 隧道接入本机 API 服务。',
              )}
            </p>
          </div>
          <button
            className="btn btn-secondary"
            type="button"
            onClick={() => void fetchServers()}
            disabled={loading}
          >
            <RefreshCw size={14} className={loading ? 'spin' : undefined} />
            <span>{t('common.refresh', '刷新')}</span>
          </button>
        </div>
      )}

      {(error || localMessage) && (
        <div
          className={`codex-ssh-panel__message codex-ssh-panel__message--${localMessage?.kind ?? 'error'}`}
          ref={feedback}
          role={localMessage?.kind === 'error' || !localMessage ? 'alert' : 'status'}
        >
          {localMessage?.text ?? error}
        </div>
      )}

      <div className={`codex-ssh-panel__layout${servers.length === 0 ? ' is-empty' : ''}`}>
        <form
          className="codex-ssh-panel__form"
          onSubmit={(event) => {
            event.preventDefault();
            void handleSubmit();
          }}
        >
          <div className="codex-ssh-panel__form-header">
            <div>
              <h3 className="codex-ssh-panel__form-title">
                {form.id ? t('codex.ssh.editServer') : t('codex.ssh.addServer')}
              </h3>
            </div>
            <div className="codex-ssh-panel__form-header-actions">
              {servers.length === 0 && (
                <span className="codex-ssh-panel__empty-label" role="status">
                  {loading ? t('common.loading') : t('codex.ssh.emptyTitle')}
                </span>
              )}
              {servers.length === 0 && refreshButton}
              {form.id && (
                <button
                  className="btn btn-secondary icon-only"
                  type="button"
                  title={t('common.cancel', '取消')}
                  aria-label={t('common.cancel', '取消')}
                  onClick={() => setForm(emptyForm)}
                >
                  <X size={14} />
                </button>
              )}
            </div>
          </div>

          <div className="codex-ssh-panel__fields" ref={fields}>
            <label className="codex-ssh-panel__field">
              <span>{t('codex.ssh.name', '名称')}</span>
              <input
                className="form-input"
                value={form.name}
                onChange={(event) => setForm({ ...form, name: event.target.value })}
                placeholder={t('codex.ssh.namePlaceholder', '例如：家里 NAS')}
                required
              />
            </label>

            <div className="codex-ssh-panel__field-grid codex-ssh-panel__field-grid--host">
              <label className="codex-ssh-panel__field">
                <span>{t('codex.ssh.host', '主机')}</span>
                <input
                  className="form-input"
                  value={form.host}
                  onChange={(event) => setForm({ ...form, host: event.target.value })}
                  placeholder="192.168.1.10"
                  required
                />
              </label>
              <label className="codex-ssh-panel__field">
                <span>{t('codex.ssh.port', '端口')}</span>
                <input
                  className="form-input"
                  inputMode="numeric"
                  value={form.port}
                  onChange={(event) => setForm({ ...form, port: event.target.value })}
                  required
                />
              </label>
            </div>

            <div className="codex-ssh-panel__field-grid">
              <label className="codex-ssh-panel__field">
                <span>{t('codex.ssh.username', '用户名')}</span>
                <input
                  className="form-input"
                  value={form.username}
                  onChange={(event) =>
                    setForm({ ...form, username: event.target.value })
                  }
                  placeholder="ubuntu"
                  required
                />
              </label>
              <label className="codex-ssh-panel__field">
                <span>{t('codex.ssh.codexHome', '远端 Codex 目录')}</span>
                <input
                  className="form-input"
                  value={form.codexHome}
                  onChange={(event) =>
                    setForm({ ...form, codexHome: event.target.value })
                  }
                  placeholder="~/.codex"
                />
              </label>
            </div>

            <div className="codex-ssh-panel__auth">
              <span className="codex-ssh-panel__field-label">
                {t('codex.ssh.authMethod', '认证方式')}
              </span>
              <div
                className="codex-ssh-panel__segmented"
                role="radiogroup"
                aria-label={t('codex.ssh.authMethod', '认证方式')}
              >
                <button
                  type="button"
                  className={form.authKind === 'agent' ? 'active' : undefined}
                  onClick={() => setForm({ ...form, authKind: 'agent' })}
                >
                  {t('codex.ssh.agentAuth', 'SSH Agent')}
                </button>
                <button
                  type="button"
                  className={
                    form.authKind === 'private_key_file' ? 'active' : undefined
                  }
                  onClick={() =>
                    setForm({ ...form, authKind: 'private_key_file' })
                  }
                >
                  {t('codex.ssh.privateKeyAuth', '私钥文件')}
                </button>
              </div>
            </div>

            {form.authKind === 'private_key_file' && (
              <label className="codex-ssh-panel__field">
                <span>{t('codex.ssh.privateKeyPath', '私钥路径')}</span>
                <input
                  className="form-input"
                  value={form.privateKeyPath}
                  onChange={(event) =>
                    setForm({ ...form, privateKeyPath: event.target.value })
                  }
                  placeholder="~/.ssh/id_ed25519"
                  required
                />
              </label>
            )}

            <label className="codex-ssh-panel__switch-card">
              <span className="codex-ssh-panel__switch-copy">
                <strong>{t('codex.ssh.syncOnSwitch', '切号后自动同步')}</strong>
                <em>
                  {t(
                    'codex.ssh.syncOnSwitchHint',
                    '切号后同步配置，等远端任务空闲再重启 Codex。',
                  )}
                </em>
              </span>
              <span className="codex-ssh-panel__switch">
                <input
                  type="checkbox"
                  checked={form.syncOnSwitch}
                  onChange={(event) =>
                    setForm({ ...form, syncOnSwitch: event.target.checked })
                  }
                />
                <span className="codex-ssh-panel__switch-slider" />
              </span>
            </label>

            <label className="codex-ssh-panel__switch-card">
              <span className="codex-ssh-panel__switch-copy">
                <strong>
                  {t(
                    'codex.ssh.builtinOpenaiRelay',
                    '兼容旧会话（内置 openai 中转）',
                  )}
                </strong>
                <em>
                  {t(
                    'codex.ssh.builtinOpenaiRelayHint',
                    '同步第三方 API Key 时保留内置 openai 供应商并把请求指向中转地址，旧会话不再 401；切回 ChatGPT 会自动清除。',
                  )}
                </em>
              </span>
              <span className="codex-ssh-panel__switch">
                <input
                  type="checkbox"
                  checked={form.builtinOpenaiRelay}
                  onChange={(event) =>
                    setForm({ ...form, builtinOpenaiRelay: event.target.checked })
                  }
                />
                <span className="codex-ssh-panel__switch-slider" />
              </span>
            </label>
          </div>

          <div className="codex-ssh-panel__form-actions">
            {form.id && (
              <button
                className="btn btn-secondary"
                type="button"
                onClick={() => setForm(emptyForm)}
              >
                {t('common.cancel', '取消')}
              </button>
            )}
            <button className="btn btn-primary" type="submit" disabled={saving}>
              <Check size={14} />
              <span>
                {form.id
                  ? t('common.save', '保存')
                  : t('codex.ssh.addAndSave', '添加并保存')}
              </span>
            </button>
          </div>
        </form>

        {servers.length > 0 && <section className="codex-ssh-panel__list-wrap">
          <div className="codex-ssh-panel__list-header">
            <div>
              <h3 className="codex-ssh-panel__list-title">
                {t('codex.ssh.serverListLead', '选择同步目标（可多选）')}
              </h3>
            </div>
            <span className="codex-ssh-panel__count">
              {t('codex.ssh.selectedServerCount', '已选 {{selected}} / {{total}} 台', {
                selected: selectedServerIds.length,
                total: servers.length,
              })}
            </span>
            {refreshButton}
          </div>

          <div className="codex-ssh-panel__list">
            {servers.map((server) => {
              const isSelected = selectedServerIds.includes(server.id);
              const sync = server.last_sync;
              const restartFor = restartableUpload(sync);
              const busy = busyServerId === server.id;
              return (
                <article
                  className={`codex-ssh-panel__item${isSelected ? ' is-selected' : ''}`}
                  key={server.id}
                >
                  <button
                    type="button"
                    className="codex-ssh-panel__item-main"
                    aria-pressed={isSelected}
                    disabled={selecting}
                    onClick={() => void handleSelect(server.id, !isSelected)}
                  >
                    <div className="codex-ssh-panel__item-top">
                      <div className="codex-ssh-panel__item-avatar" aria-hidden="true">
                        <Server size={16} />
                      </div>
                      <div className="codex-ssh-panel__item-copy">
                        <div className="codex-ssh-panel__item-title">
                          <strong title={server.name}>{server.name}</strong>
                          {isSelected && (
                            <span className="codex-ssh-panel__badge">
                              {t('codex.ssh.selected', '已选中')}
                            </span>
                          )}
                          {server.sync_on_codex_switch && (
                            <span className="codex-ssh-panel__badge codex-ssh-panel__badge--soft">
                              {t('codex.ssh.autoSyncBadge', '自动同步')}
                            </span>
                          )}
                        </div>
                        <div className="codex-ssh-panel__item-meta"
                          title={`${server.username}@${server.host}:${server.port} · ${server.codex_home}`}>
                          <code>
                            {server.username}@{server.host}:{server.port}
                          </code>
                          <span className="codex-ssh-panel__dot">·</span>
                          <span>{server.codex_home}</span>
                        </div>
                      </div>
                    </div>

                    <div
                      className={`codex-ssh-panel__sync-status${
                        sync ? sshSyncClass(sync) : ''
                      }`}
                    >
                      {sync
                        ? sshSyncSucceeded(sync)
                          ? t('codex.ssh.syncedAs', '已同步 {{email}} · {{time}}', {
                              email: sync.account_email,
                              time: formatSyncTime(sync.synced_at),
                            })
                          : syncMessage(sync)
                        : t('codex.ssh.neverSynced', '尚未同步')}
                    </div>
                  </button>

                  <div className="codex-ssh-panel__item-actions">
                    <button
                      className={`btn btn-secondary${isSelected ? ' is-active' : ''}`}
                      type="button"
                      disabled={busy || selecting}
                      aria-pressed={isSelected}
                      onClick={() =>
                        void handleSelect(server.id, !isSelected)
                      }
                    >
                      {isSelected ? <SquareCheck size={14} /> : <Square size={14} />}
                      <span>
                        {isSelected
                          ? t('codex.ssh.selected', '已选中')
                          : t('codex.ssh.select', '选中')}
                      </span>
                    </button>
                    <button
                      className="btn btn-secondary"
                      type="button"
                      disabled={busy}
                      onClick={() => void handleTest(server.id)}
                    >
                      <PlugZap size={14} />
                      <span>{t('codex.ssh.testConnection', '测连')}</span>
                    </button>
                    <button
                      className="btn btn-secondary"
                      type="button"
                      disabled={busy}
                      onClick={() => void handleSync(server.id)}
                    >
                      <KeyRound size={14} />
                      <span>{t('codex.ssh.syncNow', '同步')}</span>
                    </button>
                    {restartFor && (
                      <button
                        className="btn btn-danger codex-ssh-panel__restart"
                        type="button"
                        disabled={busy}
                        onClick={() => void handleSync(server.id, restartFor)}
                      >
                        {t('codex.ssh.interruptRestart')}
                      </button>
                    )}
                    <button
                      className="btn btn-secondary icon-only"
                      type="button"
                      title={t('common.edit', '编辑')}
                      aria-label={t('common.edit', '编辑')}
                      onClick={() => {
                        setLocalMessage(null);
                        setForm(formFromServer(server));
                        fields.current?.querySelector('input')?.focus();
                      }}
                    >
                      <Pencil size={14} />
                    </button>
                    <button
                      className="btn btn-secondary icon-only codex-ssh-panel__delete"
                      type="button"
                      title={t('common.delete', '删除')}
                      aria-label={t('common.delete', '删除')}
                      onClick={() => void deleteServer(server.id)}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                </article>
              );
            })}
          </div>
        </section>}
      </div>

      {lastSyncResult && selectedServerIds.includes(lastSyncResult.server_id) && (
        <div
          className={`codex-ssh-panel__footer${
            sshSyncClass(lastSyncResult)
          }`}
        >
          {sshSyncSucceeded(lastSyncResult)
            ? t('codex.ssh.latestVerified', '最近一次 SSH 同步已校验通过')
            : syncMessage(lastSyncResult)}
        </div>
      )}
    </div>
  );
}
