import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  ArrowRightCircle,
  Download,
  Pencil,
  PlugZap,
  Plus,
  Server,
  Trash2,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscClose } from '../../hooks/useEscClose';
import { useRemoteEnvironmentStore } from '../../stores/useRemoteEnvironmentStore';
import {
  DEFAULT_REMOTE_AGENT_PATHS,
  formatRemoteConnectionLabel,
  type RemoteEnvironment,
  type RemoteEnvironmentDraft,
  type SshConfigHostEntry,
} from '../../types/remoteEnvironment';

interface FormState {
  id?: string;
  name: string;
  mode: 'ssh_config_host' | 'direct';
  hostAlias: string;
  configFile: string;
  host: string;
  port: string;
  username: string;
  authKind: 'agent' | 'private_key_file';
  privateKeyPath: string;
  codexHome: string;
  claudeHome: string;
  antigravityHome: string;
}

const emptyForm: FormState = {
  name: '',
  mode: 'ssh_config_host',
  hostAlias: '',
  configFile: '',
  host: '',
  port: '22',
  username: '',
  authKind: 'agent',
  privateKeyPath: '',
  codexHome: DEFAULT_REMOTE_AGENT_PATHS.codex_home,
  claudeHome: DEFAULT_REMOTE_AGENT_PATHS.claude_home,
  antigravityHome: DEFAULT_REMOTE_AGENT_PATHS.antigravity_home,
};

function formFromEnv(env: RemoteEnvironment): FormState {
  if (env.connection.mode === 'ssh_config_host') {
    return {
      ...emptyForm,
      id: env.id,
      name: env.name,
      mode: 'ssh_config_host',
      hostAlias: env.connection.host_alias,
      configFile: env.connection.config_file ?? '',
      codexHome: env.agent_paths.codex_home,
      claudeHome: env.agent_paths.claude_home,
      antigravityHome: env.agent_paths.antigravity_home,
    };
  }
  return {
    ...emptyForm,
    id: env.id,
    name: env.name,
    mode: 'direct',
    host: env.connection.host,
    port: String(env.connection.port || 22),
    username: env.connection.username,
    authKind: env.connection.auth.kind,
    privateKeyPath:
      env.connection.auth.kind === 'private_key_file' ? env.connection.auth.path : '',
    codexHome: env.agent_paths.codex_home,
    claudeHome: env.agent_paths.claude_home,
    antigravityHome: env.agent_paths.antigravity_home,
  };
}

function draftFromForm(form: FormState): RemoteEnvironmentDraft {
  const connection =
    form.mode === 'ssh_config_host'
      ? {
          mode: 'ssh_config_host' as const,
          host_alias: form.hostAlias.trim(),
          config_file: form.configFile.trim() || null,
        }
      : {
          mode: 'direct' as const,
          host: form.host.trim(),
          port: Number.parseInt(form.port, 10) || 22,
          username: form.username.trim(),
          auth:
            form.authKind === 'private_key_file'
              ? { kind: 'private_key_file' as const, path: form.privateKeyPath.trim() }
              : { kind: 'agent' as const },
        };

  return {
    id: form.id,
    name: form.name.trim(),
    connection,
    agent_paths: {
      codex_home: form.codexHome.trim() || DEFAULT_REMOTE_AGENT_PATHS.codex_home,
      claude_home: form.claudeHome.trim() || DEFAULT_REMOTE_AGENT_PATHS.claude_home,
      antigravity_home:
        form.antigravityHome.trim() || DEFAULT_REMOTE_AGENT_PATHS.antigravity_home,
    },
  };
}

export function RemoteEnvironmentManageModal() {
  const { t } = useTranslation();
  const open = useRemoteEnvironmentStore((s) => s.manageModalOpen);
  const setOpen = useRemoteEnvironmentStore((s) => s.setManageModalOpen);
  const environments = useRemoteEnvironmentStore((s) => s.environments);
  const activeEnvironmentId = useRemoteEnvironmentStore((s) => s.activeEnvironmentId);
  const sshConfigHosts = useRemoteEnvironmentStore((s) => s.sshConfigHosts);
  const fetchEnvironments = useRemoteEnvironmentStore((s) => s.fetchEnvironments);
  const fetchSshConfigHosts = useRemoteEnvironmentStore((s) => s.fetchSshConfigHosts);
  const upsertEnvironment = useRemoteEnvironmentStore((s) => s.upsertEnvironment);
  const deleteEnvironment = useRemoteEnvironmentStore((s) => s.deleteEnvironment);
  const testConnection = useRemoteEnvironmentStore((s) => s.testConnection);
  const setActiveEnvironmentId = useRemoteEnvironmentStore((s) => s.setActiveEnvironmentId);

  const [form, setForm] = useState<FormState>(emptyForm);
  const [saving, setSaving] = useState(false);
  const [testingId, setTestingId] = useState<string | null>(null);
  const [scanningHosts, setScanningHosts] = useState(false);
  const [notice, setNotice] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  useEscClose(open, () => setOpen(false));

  useEffect(() => {
    if (!open) return;
    setNotice(null);
    void fetchEnvironments();
    void fetchSshConfigHosts().catch(() => {});
  }, [open, fetchEnvironments, fetchSshConfigHosts]);

  if (!open || typeof document === 'undefined') {
    return null;
  }

  const handleSave = async (event: React.FormEvent) => {
    event.preventDefault();
    setSaving(true);
    setNotice(null);
    try {
      await upsertEnvironment(draftFromForm(form));
      setForm(emptyForm);
      setNotice({ kind: 'success', text: t('remoteEnv.saved', 'SSH 服务器配置已保存') });
    } catch (err) {
      setNotice({ kind: 'error', text: String(err) });
    } finally {
      setSaving(false);
    }
  };

  const handleTest = async (envId: string) => {
    setTestingId(envId);
    setNotice(null);
    try {
      const result = await testConnection(envId);
      setNotice({
        kind: 'success',
        text: `${t('remoteEnv.connectionOk', '连接成功')}: ${result.message}`,
      });
    } catch (err) {
      setNotice({ kind: 'error', text: String(err) });
    } finally {
      setTestingId(null);
    }
  };

  const handleDelete = async (env: RemoteEnvironment) => {
    setNotice(null);
    try {
      await deleteEnvironment(env.id);
      if (form.id === env.id) {
        setForm(emptyForm);
      }
      setNotice({
        kind: 'success',
        text: t('remoteEnv.deleted', '已删除 SSH 服务器'),
      });
    } catch (err) {
      setNotice({ kind: 'error', text: String(err) });
    }
  };

  const handleFillFromSshConfig = (entry: SshConfigHostEntry) => {
    setForm({
      ...emptyForm,
      name: entry.alias,
      mode: 'ssh_config_host',
      hostAlias: entry.alias,
      configFile: '',
    });
  };

  const handleScanHosts = async () => {
    setScanningHosts(true);
    setNotice(null);
    try {
      const hosts = await fetchSshConfigHosts();
      if (hosts.length === 0) {
        setNotice({
          kind: 'error',
          text: t('remoteEnv.noSshConfigHosts', '未在 ~/.ssh/config 中发现可用 Host 配置'),
        });
      }
    } catch (err) {
      setNotice({ kind: 'error', text: String(err) });
    } finally {
      setScanningHosts(false);
    }
  };

  return createPortal(
    <div
      className="modal-overlay codex-ssh-sync-modal-overlay"
      onClick={(event) => {
        if (event.target === event.currentTarget) setOpen(false);
      }}
    >
      <div
        className="modal-content codex-ssh-sync-modal remote-env-manage-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="remote-env-manage-modal-title"
      >
        <div className="codex-ssh-sync-modal__header">
          <div className="codex-ssh-sync-modal__header-main">
            <div className="codex-ssh-sync-modal__icon" aria-hidden="true">
              <Server size={20} />
            </div>
            <div className="codex-ssh-sync-modal__titles">
              <h2 id="remote-env-manage-modal-title">
                {t('remoteEnv.modalTitle', 'SSH 远端服务器管理')}
              </h2>
              <p className="codex-ssh-sync-modal__subtitle">
                {t(
                  'remoteEnv.modalSubtitle',
                  '管理独立的远端 SSH 开发环境，支持 Codex、Claude Code 与 Antigravity 远端独立切号与账号探测（不联动本机）。',
                )}
              </p>
            </div>
          </div>
          <button
            type="button"
            className="codex-ssh-sync-modal__close"
            onClick={() => setOpen(false)}
            title={t('common.close', '关闭')}
            aria-label={t('common.close', '关闭')}
          >
            <X size={16} />
          </button>
        </div>

        <div className="codex-ssh-sync-modal__body">
          <div className="codex-ssh-panel codex-ssh-panel--embedded">
            {notice && (
              <div
                className={`codex-ssh-panel__message codex-ssh-panel__message--${notice.kind}`}
                role="status"
              >
                {notice.text}
              </div>
            )}

            <div className="codex-ssh-panel__layout">
              <form
                className="codex-ssh-panel__form"
                onSubmit={(e) => void handleSave(e)}
              >
                <div className="codex-ssh-panel__form-header">
                  <div>
                    <div className="codex-ssh-panel__section-kicker">SSH</div>
                    <h3 className="codex-ssh-panel__form-title">
                      {form.id
                        ? t('remoteEnv.editServer', '编辑 SSH 服务器')
                        : t('remoteEnv.addServer', '添加 SSH 服务器')}
                    </h3>
                  </div>
                  <div className="codex-ssh-panel__form-header-actions">
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      disabled={scanningHosts}
                      onClick={() => void handleScanHosts()}
                    >
                      <Download size={13} />
                      <span>{t('remoteEnv.scanSshConfig', '扫描 ~/.ssh/config')}</span>
                    </button>
                  </div>
                </div>

                {sshConfigHosts.length > 0 && (
                  <div className="remote-env-ssh-import-list">
                    {sshConfigHosts.slice(0, 12).map((entry) => (
                      <button
                        key={`${entry.config_file}:${entry.alias}`}
                        type="button"
                        className="remote-env-ssh-chip"
                        onClick={() => handleFillFromSshConfig(entry)}
                        title={[
                          entry.user && entry.hostname
                            ? `${entry.user}@${entry.hostname}`
                            : entry.hostname,
                          entry.proxy_jump ? `ProxyJump: ${entry.proxy_jump}` : null,
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                      >
                        <span>+ {entry.alias}</span>
                      </button>
                    ))}
                  </div>
                )}

                <div className="codex-ssh-panel__fields">
                  <label className="codex-ssh-panel__field">
                    <span>{t('remoteEnv.fieldName', '显示名称')}</span>
                    <input
                      className="form-input"
                      value={form.name}
                      onChange={(e) => setForm((prev) => ({ ...prev, name: e.target.value }))}
                      placeholder="GPU-Server-1"
                      required
                    />
                  </label>

                  <div className="codex-ssh-panel__auth">
                    <span className="codex-ssh-panel__field-label">
                      {t('remoteEnv.fieldMode', '连接方式')}
                    </span>
                    <div className="codex-ssh-panel__segmented">
                      <button
                        type="button"
                        className={form.mode === 'ssh_config_host' ? 'active' : ''}
                        onClick={() =>
                          setForm((prev) => ({ ...prev, mode: 'ssh_config_host' }))
                        }
                      >
                        ~/.ssh/config Host
                      </button>
                      <button
                        type="button"
                        className={form.mode === 'direct' ? 'active' : ''}
                        onClick={() => setForm((prev) => ({ ...prev, mode: 'direct' }))}
                      >
                        {t('remoteEnv.fieldHost', '主机地址')}
                      </button>
                    </div>
                  </div>

                  {form.mode === 'ssh_config_host' ? (
                    <>
                      <label className="codex-ssh-panel__field">
                        <span>{t('remoteEnv.fieldHostAlias', 'SSH Config Host 别名')}</span>
                        <input
                          className="form-input"
                          value={form.hostAlias}
                          onChange={(e) =>
                            setForm((prev) => ({ ...prev, hostAlias: e.target.value }))
                          }
                          placeholder="my-dev-box"
                          required
                        />
                      </label>
                      <label className="codex-ssh-panel__field">
                        <span>
                          {t('remoteEnv.fieldConfigFile', '自定义 SSH Config 路径（可选）')}
                        </span>
                        <input
                          className="form-input"
                          value={form.configFile}
                          onChange={(e) =>
                            setForm((prev) => ({ ...prev, configFile: e.target.value }))
                          }
                          placeholder="~/.ssh/config"
                        />
                      </label>
                    </>
                  ) : (
                    <>
                      <div className="codex-ssh-panel__field-grid codex-ssh-panel__field-grid--host">
                        <label className="codex-ssh-panel__field">
                          <span>{t('remoteEnv.fieldHost', '主机地址')}</span>
                          <input
                            className="form-input"
                            value={form.host}
                            onChange={(e) =>
                              setForm((prev) => ({ ...prev, host: e.target.value }))
                            }
                            placeholder="10.0.0.10"
                            required
                          />
                        </label>
                        <label className="codex-ssh-panel__field">
                          <span>{t('remoteEnv.fieldPort', '端口')}</span>
                          <input
                            className="form-input"
                            type="number"
                            min={1}
                            max={65535}
                            value={form.port}
                            onChange={(e) =>
                              setForm((prev) => ({ ...prev, port: e.target.value }))
                            }
                            required
                          />
                        </label>
                      </div>
                      <label className="codex-ssh-panel__field">
                        <span>{t('remoteEnv.fieldUsername', '用户名')}</span>
                        <input
                          className="form-input"
                          value={form.username}
                          onChange={(e) =>
                            setForm((prev) => ({ ...prev, username: e.target.value }))
                          }
                          placeholder="ubuntu"
                          required
                        />
                      </label>
                      <div className="codex-ssh-panel__auth">
                        <span className="codex-ssh-panel__field-label">
                          {t('remoteEnv.fieldAuth', '认证方式')}
                        </span>
                        <div className="codex-ssh-panel__segmented">
                          <button
                            type="button"
                            className={form.authKind === 'agent' ? 'active' : ''}
                            onClick={() =>
                              setForm((prev) => ({ ...prev, authKind: 'agent' }))
                            }
                          >
                            {t('remoteEnv.authAgent', 'SSH Agent / 默认密钥')}
                          </button>
                          <button
                            type="button"
                            className={form.authKind === 'private_key_file' ? 'active' : ''}
                            onClick={() =>
                              setForm((prev) => ({ ...prev, authKind: 'private_key_file' }))
                            }
                          >
                            {t('remoteEnv.authPrivateKey', '指定私钥文件')}
                          </button>
                        </div>
                      </div>
                      {form.authKind === 'private_key_file' && (
                        <label className="codex-ssh-panel__field">
                          <span>{t('remoteEnv.fieldKeyPath', '私钥路径')}</span>
                          <input
                            className="form-input"
                            value={form.privateKeyPath}
                            onChange={(e) =>
                              setForm((prev) => ({ ...prev, privateKeyPath: e.target.value }))
                            }
                            placeholder="~/.ssh/id_ed25519"
                            required
                          />
                        </label>
                      )}
                    </>
                  )}

                  <div className="remote-env-paths-grid">
                    <label className="codex-ssh-panel__field">
                      <span>{t('remoteEnv.fieldCodexHome', '远端 Codex 目录')}</span>
                      <input
                        className="form-input"
                        value={form.codexHome}
                        onChange={(e) =>
                          setForm((prev) => ({ ...prev, codexHome: e.target.value }))
                        }
                      />
                    </label>
                    <label className="codex-ssh-panel__field">
                      <span>{t('remoteEnv.fieldClaudeHome', '远端 Claude Code 目录')}</span>
                      <input
                        className="form-input"
                        value={form.claudeHome}
                        onChange={(e) =>
                          setForm((prev) => ({ ...prev, claudeHome: e.target.value }))
                        }
                      />
                    </label>
                    <label className="codex-ssh-panel__field">
                      <span>
                        {t('remoteEnv.fieldAntigravityHome', '远端 Antigravity 凭据目录')}
                      </span>
                      <input
                        className="form-input"
                        value={form.antigravityHome}
                        onChange={(e) =>
                          setForm((prev) => ({ ...prev, antigravityHome: e.target.value }))
                        }
                      />
                    </label>
                  </div>
                </div>

                <div className="codex-ssh-panel__form-actions">
                  {form.id && (
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => setForm(emptyForm)}
                    >
                      {t('common.cancel', '取消')}
                    </button>
                  )}
                  <button
                    type="submit"
                    className="btn btn-primary btn-sm"
                    disabled={saving}
                  >
                    {saving ? t('common.saving', '保存中...') : t('common.save', '保存')}
                  </button>
                </div>
              </form>

              <div className="codex-ssh-panel__list-wrap">
                <div className="codex-ssh-panel__list-header">
                  <div>
                    <div className="codex-ssh-panel__section-kicker">HOSTS</div>
                    <h3 className="codex-ssh-panel__list-title">
                      {t('remoteEnv.savedServers', '已配置的 SSH 服务器')}
                    </h3>
                  </div>
                  <div className="codex-ssh-panel__form-header-actions">
                    <span className="codex-ssh-panel__count">{environments.length}</span>
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => setForm(emptyForm)}
                    >
                      <Plus size={13} />
                      <span>{t('remoteEnv.newServer', '新建')}</span>
                    </button>
                  </div>
                </div>

                <div className="codex-ssh-panel__list">
                  {environments.length === 0 ? (
                    <div className="codex-ssh-panel__empty">
                      <Server size={22} />
                      <p className="codex-ssh-panel__subtitle">
                        {t(
                          'remoteEnv.emptyList',
                          '尚未添加 SSH 服务器。可在左侧手动填写，或直接从本机 ~/.ssh/config 一键填入。',
                        )}
                      </p>
                    </div>
                  ) : (
                    environments.map((env) => {
                      const isActive = activeEnvironmentId === env.id;
                      return (
                        <div
                          key={env.id}
                          className={`remote-env-server-card${isActive ? ' is-active' : ''}`}
                        >
                          <div className="remote-env-server-card__head">
                            <div>
                              <div className="remote-env-server-card__title-row">
                                <Server size={14} />
                                <span>{env.name}</span>
                              </div>
                              <div className="remote-env-server-card__sub">
                                {formatRemoteConnectionLabel(env.connection)}
                              </div>
                            </div>
                          </div>

                          <div className="remote-env-server-card__actions">
                            <button
                              type="button"
                              className={`btn btn-sm ${isActive ? 'btn-primary' : 'btn-secondary'}`}
                              onClick={() => {
                                setActiveEnvironmentId(env.id);
                                setOpen(false);
                              }}
                            >
                              <ArrowRightCircle size={13} />
                              <span>
                                {isActive
                                  ? t('remoteEnv.currentlyActive', '当前环境')
                                  : t('remoteEnv.enterEnv', '进入环境')}
                              </span>
                            </button>
                            <button
                              type="button"
                              className="btn btn-secondary btn-sm"
                              disabled={testingId === env.id}
                              onClick={() => void handleTest(env.id)}
                            >
                              <PlugZap size={13} />
                              <span>
                                {testingId === env.id
                                  ? t('remoteEnv.testing', '测试中...')
                                  : t('remoteEnv.testConn', '测连')}
                              </span>
                            </button>
                            <button
                              type="button"
                              className="btn btn-ghost btn-sm"
                              onClick={() => setForm(formFromEnv(env))}
                            >
                              <Pencil size={13} />
                              <span>{t('common.edit', '编辑')}</span>
                            </button>
                            <button
                              type="button"
                              className="btn btn-ghost btn-sm"
                              onClick={() => void handleDelete(env)}
                            >
                              <Trash2 size={13} />
                              <span>{t('common.delete', '删除')}</span>
                            </button>
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>

        <div className="codex-ssh-sync-modal__footer">
          <span className="codex-ssh-sync-modal__footer-hint">
            {t(
              'remoteEnv.modeSshConfig',
              '引用 ~/.ssh/config Host（推荐，支持跳板机）',
            )}
          </span>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            onClick={() => setOpen(false)}
          >
            {t('common.done', '完成')}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
