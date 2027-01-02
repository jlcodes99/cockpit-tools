import { guideUsed } from '../account-guide/model';
import { useEffect, useRef, useState } from 'react';
import { acpRuntimeIssue } from '../../utils/acpRuntime';
import { AcpRuntimeHelp } from './AcpRuntimeHelp';
import { open } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { Brain, Boxes, FolderOpen, Link2, RefreshCw } from 'lucide-react';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { isStandardCodexOAuthAccount, type CodexAccount } from '../../types/codex';
import { CodexAccountPlanBadge } from './CodexAccountPlanBadge';
import { useCodexAccountStore } from '../../stores/useCodexAccountStore';
import { useCodexInstanceStore } from '../../stores/useCodexInstanceStore';
import { acpSource, formatAcpCodexError, getAcpPreview, refreshAcpModels, saveAcpLaunch, type AcpModel, type AcpSettings } from '../../services/acpCodexService';
import * as instances from '../../services/codexInstanceService';
import { resolveCodexProviderBindAccountId } from '../../utils/codexDeepSeekAccess';
import { persistCodexLaunchPreviewLastInstanceId } from '../../utils/codexLaunchPreviewInstancePreference';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../../utils/privacy';
import { usePlatformSummary, usePlatformAccountData } from './CodexPlatformAccount';
import { CodexVisibleModelPicker } from './CodexVisibleModelPicker';

const CREATE = '__new_acp_instance__';
const DEFAULT = '__default__';

function chooseModel(models: AcpModel[], id: string | null, effort: string | null) {
  const model = models.find(m => m.id === id) ?? models[0];
  return {
    modelId: model?.id ?? null,
    reasoningEffort: effort && model?.id === id && model.reasoningEfforts.includes(effort)
      ? effort : model?.defaultReasoningEffort ?? model?.reasoningEfforts[0] ?? null,
  };
}

function visibleAcpModels(models: AcpModel[], ids?: string[] | null): AcpModel[] {
  if (!ids?.length) return models;
  const selected = new Set(ids);
  const visible = models.filter(({ id }) => selected.has(id));
  return visible.length ? visible : models;
}

export function useCodexPlatformLaunch(
  account: CodexAccount | null | undefined, instanceId: string, fixed: boolean,
  setImages: (ids: string[], models: Record<string, string>) => void,
) {
  const { t } = useTranslation();
  const source = acpSource(account);
  usePlatformAccountData(source && account ? [account] : []);
  const info = usePlatformSummary(source, account?.plan_type);
  const platform = source?.platform;
  const sourceId = source?.sourceId;
  const available = useCodexInstanceStore(s => s.instances);
  const accounts = useCodexAccountStore(s => s.accounts);
  const [target, setTarget] = useState(instanceId);
  const [models, setModels] = useState<AcpModel[]>([]);
  const [settings, setSettings] = useState<AcpSettings>();
  const [directory, setDirectory] = useState<string>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [runtimeFailure, setRuntimeFailure] = useState(false);
  const [retry, setRetry] = useState(0);
  const [reload, setReload] = useState(0);
  const images = useRef(setImages);
  images.current = setImages;
  const client = available.find(i => i.id === target);
  const createdId = useRef<string | undefined>(undefined);
  useEffect(() => { createdId.current = undefined; }, [platform, sourceId, target]);

  useEffect(() => { setTarget(instanceId); }, [instanceId, platform, sourceId]);
  useEffect(() => {
    if (!platform) return;
    void useCodexInstanceStore.getState().fetchInstances();
    if (!useCodexAccountStore.getState().accountsLoaded) void useCodexAccountStore.getState().fetchAccounts();
  }, [platform]);

  useEffect(() => {
    if (!platform || !sourceId) return;
    const ref = { platform, sourceId };
    let active = true;
    setSettings(undefined);
    setLoading(false);
    setDirectory(undefined);
    setError('');
    setRuntimeFailure(false);
    setModels([]);
    images.current([], {});
    void getAcpPreview(ref, target === CREATE ? DEFAULT : target).then(preview => {
      if (!active) return;
      const saved = target === CREATE ? { ...preview.settings, visibleModelIds: null, oauthAccountId: null, workingDir: null, imageAccountIds: [], imageAccountModels: {} } : preview.settings;
      setSettings({ ...saved, ...chooseModel(visibleAcpModels(preview.models, saved.visibleModelIds), saved.modelId, saved.reasoningEffort) });
      images.current(saved.imageAccountIds, saved.imageAccountModels);
      setDirectory(saved.workingDir ?? undefined);
      setModels(preview.models);
    }).catch(reason => { if (active) setError(formatAcpCodexError(t, reason)); });
    return () => { active = false; };
  }, [platform, sourceId, target, reload, t]);

  // Refresh live metadata without holding up the saved directory or overwriting
  // a choice made while the request was running.
  const ready = Boolean(settings);
  useEffect(() => {
    if (!platform || !sourceId || !ready) return;
    let active = true;
    setLoading(true);
    void refreshAcpModels({ platform, sourceId }).then(next => {
      if (!active || !next.length) return;
      setModels(next);
      setSettings(prev => prev && ({ ...prev, ...chooseModel(visibleAcpModels(next, prev.visibleModelIds), prev.modelId, prev.reasoningEffort) }));
      setError('');
      setRuntimeFailure(false);
    }).catch(reason => {
      if (!active) return;
      setRuntimeFailure(Boolean(acpRuntimeIssue(reason)));
      setError(formatAcpCodexError(t, reason));
    })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [platform, sourceId, ready, retry, t]);

  if (!source || !info) return null;
  const visible = visibleAcpModels(models, settings?.visibleModelIds);
  const current = visible.find(m => m.id === settings?.modelId);
  const oauth = accounts.filter(a => isStandardCodexOAuthAccount(a) && a.tokens?.refresh_token?.trim());
  const selectedOAuth = settings?.oauthAccountId;
  const oauthOptions = [
    { value: '', label: t('codex.api.oauthBinding.unbound') },
    ...oauth.map(a => {
      const label = maskSensitiveValue(a.email, isPrivacyModeEnabledByDefault());
      return { value: a.id, label, title: label, badge: <CodexAccountPlanBadge account={a} /> };
    }),
  ];
  if (selectedOAuth && !oauth.some(a => a.id === selectedOAuth)) {
    oauthOptions.push({ value: selectedOAuth, label: t('common.reauthorize') });
  }

  async function execute(start: boolean, cli: boolean, imageAccountIds: string[], imageAccountModels: Record<string, string>) {
    if (info?.needsLogin) throw new Error(formatAcpCodexError(t, 'workbuddy_cli_login_required'));
    if (!source || !info || !settings || !current) throw new Error(error || t('codex.launchPreview.configLoading'));
    const launchMode = cli ? 'cli' : 'app';
    let id = target === CREATE ? createdId.current ?? CREATE : target;
    if (id === CREATE) {
      const defaults = await instances.getInstanceDefaults();
      const suffix = crypto.randomUUID().slice(0, 8);
      const created = await instances.createInstance({
        name: `${info.name} · ${suffix}`, userDataDir: `${defaults.rootDir}/acp-${suffix}`,
        workingDir: directory, initMode: 'empty', copySourceInstanceId: DEFAULT, launchMode,
      });
      id = created.id;
      // Keep the new home if saving the connection fails, so retry won't create another instance.
      createdId.current = id;
      void useCodexInstanceStore.getState().fetchInstances();
    }
    const saved = await saveAcpLaunch(source, id, {
      ...settings, workingDir: directory ?? null, imageAccountIds, imageAccountModels,
    }, cli && (start || fixed));
    if (target === CREATE) setTarget(id);
    persistCodexLaunchPreviewLastInstanceId(saved.id, id);
    void useCodexAccountStore.getState().fetchAccounts();
    if (fixed) {
      if (cli && directory && id !== DEFAULT) await instances.updateInstance({ instanceId: id, workingDir: directory, deferBindAccountApplication: true });
      return;
    }
    const binding = resolveCodexProviderBindAccountId(saved);
    try {
      if (id === DEFAULT) {
        await useCodexAccountStore.getState().switchAccount(saved.id, { launchAfterSwitch: start, launchMode });
      } else if (start) {
        await instances.startInstance(id, {
          pendingSwitch: { bindAccountId: binding, launchMode, ...(cli && directory ? { workingDir: directory } : {}) },
        });
      } else {
        await instances.switchInstanceAccount(id, binding, saved.app_speed ?? 'standard', launchMode, cli ? directory || undefined : undefined);
      }
      if (cli && start) {
        await instances.executeCodexInstanceLaunchCommand(id, undefined, undefined, { afterSwitch: true });
      }
      guideUsed(source.platform, source.sourceId);
      guideUsed('codex', saved.id);
    } finally {
      void useCodexInstanceStore.getState().fetchInstances();
    }
  }

  const options = available.map(i => ({ value: i.id, label: i.isDefault ? t('instances.defaultName') : i.name }));
  if (!options.some(o => o.value === DEFAULT)) options.unshift({ value: DEFAULT, label: t('instances.defaultName') });
  options.push({ value: CREATE, label: t('instances.actions.create') });
  const browse = async () => {
    try {
      const selected = await open({ directory: true, multiple: false, defaultPath: directory || client?.workingDir || undefined });
      if (typeof selected === 'string') setDirectory(selected);
    } catch (reason) { setError(String(reason)); }
  };
  const fields = <div className="codex-platform-fields">
    <div className="codex-launch-preview-tool-row">
      <div className="codex-launch-preview-tool-icon"><Boxes size={16} /></div>
      <div className="codex-launch-preview-tool-copy"><h3>{t('codex.launchPreview.defaultModel')}</h3></div>
      <div className="codex-platform-model-picker">
        <SingleSelectDropdown value={current?.id ?? ''} disabled={!visible.length} options={visible.map(m => ({ value: m.id, label: m.name, title: m.name }))}
          placeholder={error || t('codex.launchPreview.configLoading')} ariaLabel={t('codex.launchPreview.defaultModel')}
          onChange={id => setSettings(s => s && ({ ...s, ...chooseModel(visible, id, null) }))} />
        <button type="button" className="btn btn-secondary btn-sm" aria-label={t('common.refresh')} title={t('common.refresh')}
          disabled={loading && ready} onClick={() => ready ? setRetry(v => v + 1) : setReload(v => v + 1)}><RefreshCw className={loading ? 'spin' : ''} size={14} /></button>
      </div>
    </div>
    <CodexVisibleModelPicker models={models} selectedIds={visible.map(({ id }) => id)}
      onChange={ids => setSettings(s => s && ({
        ...s, visibleModelIds: ids.length === models.length ? null : ids,
        ...chooseModel(visibleAcpModels(models, ids), s.modelId, s.reasoningEffort),
      }))} />
    {runtimeFailure && <AcpRuntimeHelp platform={source.platform} reported onReady={() => setRetry(v => v + 1)} />}
    {error && !runtimeFailure && <div className="codex-platform-error" role="status">{error}</div>}
    <div className="codex-launch-preview-tool-row">
      <div className="codex-launch-preview-tool-icon"><Brain size={16} /></div>
      <div className="codex-launch-preview-tool-copy"><h3>{t('codex.wakeup.reasoningEffortLabel')}</h3></div>
      {current?.reasoningEfforts.length ? <SingleSelectDropdown value={settings?.reasoningEffort ?? ''}
        ariaLabel={t('codex.wakeup.reasoningEffortLabel')}
        options={current.reasoningEfforts.map(level => ({ value: level, label: t(`codex.wakeup.reasoningEfforts.${level}`, level) }))}
        onChange={reasoningEffort => setSettings(s => s && ({ ...s, reasoningEffort }))} /> : <span>{t('codex.acpLaunch.effortManagedByModel')}</span>}
    </div>
    <div className="codex-launch-preview-tool-row">
      <div className="codex-launch-preview-tool-icon"><Link2 size={16} /></div>
      <div className="codex-launch-preview-tool-copy"><h3>{t('codex.api.oauthBinding.label')}</h3></div>
      <SingleSelectDropdown ariaLabel={t('codex.api.oauthBinding.label')} options={oauthOptions}
        value={selectedOAuth ?? ''} disabled={!settings} onChange={id => setSettings(s => s && ({ ...s, oauthAccountId: id || null }))} />
    </div>
    {(!fixed || client?.launchMode === 'cli') && <div className="codex-launch-preview-tool-row">
      <div className="codex-launch-preview-tool-icon"><FolderOpen size={16} /></div>
      <div className="codex-launch-preview-tool-copy"><h3>{t('instances.form.launchModeCli')}</h3>
        <p className="codex-acp-launch-directory-path" title={directory || client?.workingDir || ''}>{directory || client?.workingDir || t('codex.acpLaunch.terminalHint')}</p>
      </div>
      <button type="button" className="btn btn-outline btn-sm" onClick={() => void browse()}>{t('instances.launchDialog.chooseDirectory')}</button>
    </div>}
  </div>;
  return { ...info, fields, target, options, setTarget, execute, canLaunch: !!current && !info.needsLogin, instanceCli: client?.launchMode === 'cli' };
}
