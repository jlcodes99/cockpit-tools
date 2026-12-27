import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Activity, Check, Eye, EyeOff, Lock, RefreshCw, Server, ShieldCheck, X } from 'lucide-react';
import type { Account } from '../../types/account';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { antigravityProxyApi, type AntigravityProxyExitSummary, type AntigravityProxyView } from '../../services/antigravityProxyService';
import { useAntigravityProxyStore } from '../../stores/useAntigravityProxyStore';
import { cancelProxyCatalog, catalogErrorKey, getProxyCatalog, probeProxyCatalog, type ProxyCatalog } from '../../services/codexProxyCatalogService';
import { restoreExitChoice, sameExitChoice, type CodexProxyExitChoice } from '../../utils/codexProxyDraft';
import { defaultProxySelections, sourceDefaultDraft } from '../../utils/codexProxySelection';
import { proxySourceInspectable } from '../../utils/codexProxyPickerModel';
import { emptyProxyForm, proxyFormUrl, proxySummary, type ProxyFormDraft } from '../../utils/codexProxyPresentation';
import { CodexProxyPicker } from '../codex/CodexProxyPicker';
import { CodexProxyResources } from '../codex/CodexProxyResources';
import { useProxyLatency } from '../codex/useProxyLatency';
import { useCodexProxyAccountName } from '../codex/useCodexProxyExitEditor';
import type { CodexProxyProbeResult } from '../../services/codexAccountProxyService';
import '../../styles/pages/codex-proxy-accounts.css';

type ExitMode = 'follow' | 'independent' | 'disabled';
type ExitSource = 'resource' | 'direct';
const PROTOCOLS = ['http', 'https', 'socks5', 'socks5h'];
const normalizeHost = (value: string) => value.trim().replace(/^\[|\]$/g, '').toLowerCase();

function antigravityErrorKey(error: unknown): string {
  const code = String(error).replace(/^Error:\s*/, '');
  if (code === 'ANTIGRAVITY_PROXY_DIRECT_INVALID') return 'antigravity.proxy.invalidUrl';
  if (code === 'ANTIGRAVITY_PROXY_DIRECT_AUTH_INVALID') return 'antigravity.proxy.directAuthRequired';
  if (code === 'ANTIGRAVITY_PROXY_ENTRY_UNAVAILABLE') return 'antigravity.proxy.entryUnavailable';
  if (code === 'ANTIGRAVITY_PROXY_STALE') return 'codex.proxy.unified.errorStale';
  return catalogErrorKey(error);
}

function formFromSummary(summary: AntigravityProxyExitSummary | null | undefined): ProxyFormDraft {
  if (!summary) return emptyProxyForm();
  return {
    protocol: (summary.protocol || 'http').toLowerCase(),
    host: summary.server ?? '',
    port: summary.port ? String(summary.port) : '',
    username: '',
    password: '',
  };
}

/** Uses the real shared picker for resource exits, plus a direct form for authenticated proxies. */
export function AntigravityProxyAccountDialog({
  account, onClose, onGoResources,
}: { account: Account; onClose(): void; onGoResources?(): void }) {
  const { t } = useTranslation();
  const translate = useRef(t);
  translate.current = t;
  const dialog = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const accept = useAntigravityProxyStore((state) => state.accept);
  const [view, setView] = useState<AntigravityProxyView | null>(null);
  const [catalog, setCatalog] = useState<ProxyCatalog>({ sources: [] });
  const [catalogError, setCatalogError] = useState('');
  const [catalogLoading, setCatalogLoading] = useState(true);
  const [catalogRevision, setCatalogRevision] = useState(0);
  const [loading, setLoading] = useState(true);
  const [revision, setRevision] = useState(0);
  const [mode, setMode] = useState<ExitMode>('follow');
  const [source, setSource] = useState<ExitSource>('resource');
  const [form, setForm] = useState<ProxyFormDraft>(emptyProxyForm);
  const [clearAuth, setClearAuth] = useState(false);
  const [showPassword, setShowPassword] = useState(false);
  const [draft, setDraft] = useState<CodexProxyExitChoice | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const [resources, setResources] = useState(false);
  const [result, setResult] = useState<CodexProxyProbeResult | null>(null);
  const live = useRef(false);
  const operation = useRef(false);
  const requestId = useRef<string | null>(null);
  const displayName = useCodexProxyAccountName();
  const restored = useMemo(() => restoreExitChoice(catalog, view?.binding), [catalog, view?.binding]);
  const choice = draft ?? restored;
  const catalogSource = catalog.sources.find((entry) => entry.id === choice.sourceId);
  const sources = catalog.sources.filter(proxySourceInspectable);
  const selections = catalogSource ? defaultProxySelections(catalogSource, choice.itemId, choice.selections) : null;
  const latency = useProxyLatency(catalogSource);
  const savedSummary = (view?.direct ? view?.binding : view?.legacy) as AntigravityProxyExitSummary | null | undefined;
  const savedHasAuth = Boolean(savedSummary?.hasAuth);
  const sameSavedHost = Boolean(savedSummary?.server) && normalizeHost(form.host) === normalizeHost(savedSummary?.server ?? '');
  const reusableAuth = savedHasAuth && sameSavedHost && !clearAuth;
  const directUrl = proxyFormUrl(form);
  const directDirty = form.protocol !== (savedSummary?.protocol ?? '').toLowerCase()
    || normalizeHost(form.host) !== normalizeHost(savedSummary?.server ?? '')
    || form.port.trim() !== (savedSummary?.port ? String(savedSummary.port) : '')
    || (savedHasAuth && sameSavedHost && clearAuth)
    || Boolean(form.username) || Boolean(form.password);
  // Blank credential fields reuse the saved ones only when targeting the same host and not cleared.
  const keepPassword = reusableAuth && !form.password;
  // A legacy URL or a resource binding is a different exit: a valid form is always savable.
  const canSaveDirect = Boolean(directUrl) && (directDirty || !view?.direct);
  const unchanged = Boolean(view?.binding) && !view?.error && !view?.direct && sameExitChoice(restored, choice);
  const locked = loading || busy || pending || latency.running;
  const canRestore = Boolean(view?.binding || view?.legacyBound || view?.error || view?.disabled);
  const canSave = Boolean(view) && !locked && (
    mode === 'follow' ? canRestore
      : mode === 'disabled' ? !view?.disabled
        : source === 'direct' ? canSaveDirect
          : !catalogLoading && !catalogError && selections !== null && (!unchanged || draft !== null)
  );

  useEscCloseTopmost(true, () => { if (!operation.current && !pending) onClose(); }, dialog);
  useModalScrollLock(true);
  useModalFocusTrap(dialog, true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      if (requestId.current) void cancelProxyCatalog(requestId.current).catch(() => {});
    };
  }, []);
  useEffect(() => {
    let current = true;
    setLoading(true); setView(null); setError('');
    void antigravityProxyApi.get(account.id).then((saved) => {
      if (!current) return;
      setView(saved); accept(saved);
      setMode(saved.disabled ? 'disabled' : saved.binding || saved.legacyBound || saved.error ? 'independent' : 'follow');
      setSource(saved.direct ? 'direct' : 'resource');
      setForm(formFromSummary(saved.direct ? saved.binding : saved.legacy));
      setClearAuth(false);
      setDraft(null);
    }).catch((caught) => { if (current) setError(translate.current(antigravityErrorKey(caught))); })
      .finally(() => { if (current) setLoading(false); });
    return () => { current = false; };
  }, [account.id, revision, accept]);

  useEffect(() => {
    let current = true;
    setCatalogLoading(true); setCatalogError('');
    void getProxyCatalog().then((next) => {
      if (current) setCatalog(next);
    }).catch((caught) => {
      if (current) setCatalogError(catalogErrorKey(caught));
    }).finally(() => {
      if (current) setCatalogLoading(false);
    });
    return () => { current = false; };
  }, [catalogRevision]);

  const openResources = () => onGoResources ? onGoResources() : setResources(true);
  const reloadResources = () => {
    setResources(false);
    setRevision((value) => value + 1);
    setCatalogRevision((value) => value + 1);
  };

  const select = (next: CodexProxyExitChoice) => {
    if (operation.current) return;
    setDraft(next); setResult(null); setError('');
  };
  const submit = async () => {
    if (!canSave || operation.current) return;
    operation.current = true; setBusy(true); setError(''); latency.cancel();
    try {
      const updated = mode === 'follow' ? await antigravityProxyApi.clear(account.id)
        : mode === 'disabled' ? await antigravityProxyApi.setMode(account.id, true)
          : source === 'direct' ? await antigravityProxyApi.bindDirect(account.id, directUrl!, keepPassword)
            : await antigravityProxyApi.bind(account.id, choice.sourceId, choice.itemId, selections!, choice.groupId);
      accept(updated);
      if (live.current) onClose();
    } catch (caught) { if (live.current) setError(t(antigravityErrorKey(caught))); }
    finally { operation.current = false; if (live.current) setBusy(false); }
  };
  const probe = async () => {
    if (operation.current || !selections || !catalogSource) return;
    operation.current = true; setBusy(true); setError(''); setResult(null); latency.cancel();
    const id = crypto.randomUUID(); requestId.current = id;
    try {
      const checked = await probeProxyCatalog(id, catalogSource.id, choice.itemId, selections);
      if (live.current) setResult(checked);
    } catch (caught) { if (live.current) setError(t(antigravityErrorKey(caught))); }
    finally { requestId.current = null; operation.current = false; if (live.current) setBusy(false); }
  };
  const title = view?.disabled ? t('codex.proxy.modeDisabled')
    : view?.binding ? proxySummary(view.binding)
      : view?.legacyBound ? t('codex.proxy.legacyBoundHint')
        : t('codex.proxy.modeDefault');
  const migrate = () => { setMode('independent'); setSource('direct'); setClearAuth(false); setError(''); };

  const dialogAccountName = displayName({ id: account.id, email: account.email, account_name: account.name });
  return createPortal(<div className="modal-overlay codex-proxy-account-dialog-overlay">
    <div className="modal codex-proxy-account-dialog" ref={dialog} role="dialog" aria-modal="true" aria-labelledby={titleId} tabIndex={-1}>
      <header className="modal-header">
        <div className="codex-proxy-account-heading">
          <h2 id={titleId} title={dialogAccountName}>{dialogAccountName}</h2>
          <p title={title}><span>{t('codex.proxy.managerAccounts.proxy')}</span>{title}</p>
        </div>
        <button type="button" className="btn btn-secondary compact" disabled={busy || pending} onClick={onClose} aria-label={t('common.close')}><X size={18} /></button></header>
      <div className="modal-body">
        <ModalErrorMessage message={error || (view?.error ? t('codex.proxy.unified.errorStale') : '')} />
        {loading ? <p role="status">{t('common.loading')}</p> : !view ? <button type="button" className="btn btn-secondary" onClick={() => setRevision((value) => value + 1)}>{t('common.retry')}</button>
          : resources ? <><button type="button" className="btn btn-secondary compact" onClick={reloadResources}>{t('common.back')}</button>
            <CodexProxyResources onBindingsChanged={async () => { await useAntigravityProxyStore.getState().reload(); }}
              onAssign={(sourceId, itemId, selected, groupId, next) => { setCatalog(next); setMode('independent'); setSource('resource'); setDraft({ sourceId, itemId, selections: selected, groupId }); setResources(false); }} /></>
            : <>
              {view.legacyBound && <div className="codex-proxy-account-follow-preview"><Lock size={20} /><div>
                <span>{t('antigravity.proxy.legacyNotice')}</span>
                <button type="button" className="btn btn-secondary compact" onClick={migrate}>{t('antigravity.proxy.legacyMigrate')}</button>
              </div></div>}
              <div className="codex-proxy-account-mode-options" role="radiogroup" aria-label={t('codex.proxy.managerAccounts.mode')}>
                {(['follow', 'independent', 'disabled'] as const).map((value) => <button type="button" key={value} role="radio" aria-checked={mode === value}
                  className={`btn codex-proxy-account-mode-option${mode === value ? ' active' : ''}`} disabled={locked} onClick={() => { setMode(value); setResult(null); setError(''); latency.cancel(); }}>
                  <span className="codex-proxy-account-mode-dot">{mode === value && <Check size={12} />}</span><span>
                    <strong>{t(value === 'follow' ? 'proxyManagement.inheritsPlatform' : value === 'disabled' ? 'codex.proxy.modeDisabled' : 'codex.proxy.modeIndependent')}</strong>
                    <small>{t(value === 'follow' ? 'proxyManagement.inheritsPlatformHint' : value === 'disabled' ? 'codex.proxy.disabledHint' : 'antigravity.proxy.independentHint')}</small></span></button>)}
              </div>
              {mode === 'follow' ? <div className="codex-proxy-account-follow-preview"><ShieldCheck size={21} /><div><span>{t('settings.network.proxyTitle')}</span><strong>{t('proxyManagement.inheritsPlatformHint')}</strong></div></div>
                : mode === 'disabled' ? <p className="codex-proxy-page-note">{t('codex.proxy.disabledWarning')}</p>
                  : <>
                    <div className="ag-proxy-source-tabs" role="tablist" aria-label={t('antigravity.proxy.sourceLabel')}>
                      {(['resource', 'direct'] as const).map((value) => <button type="button" key={value} role="tab" aria-selected={source === value}
                        className={`btn btn-secondary compact${source === value ? ' active' : ''}`} disabled={locked} onClick={() => { setSource(value); setError(''); setResult(null); }}>
                        {t(value === 'resource' ? 'antigravity.proxy.sourceResource' : 'antigravity.proxy.sourceDirect')}</button>)}
                    </div>
                    {source === 'resource' ? (catalogLoading ? <p role="status">{t('common.loading')}</p>
                      : catalogError ? <div>
                        <ModalErrorMessage message={t(catalogError)} />
                        <button type="button" className="btn btn-secondary compact" onClick={() => setCatalogRevision((value) => value + 1)}>{t('common.retry')}</button>
                      </div>
                      : sources.length === 0 ? <div className="codex-proxy-account-guide"><Server size={24} /><p>{t('codex.proxy.unified.emptyCatalog')}</p>
                      <button type="button" className="btn btn-primary" onClick={openResources}>{t('codex.proxy.manager.proxies')}</button></div>
                      : <div className="codex-proxy-account-choice"><label className="codex-proxy-field"><span>{t('codex.proxy.catalog.sources')}</span>
                        <SingleSelectDropdown value={choice.sourceId} disabled={locked} ariaLabel={t('codex.proxy.catalog.sources')}
                          options={sources.map((entry) => ({ value: entry.id, label: entry.name }))} onChange={(sourceId) => {
                            const preset = sourceDefaultDraft(catalog.sources.find((entry) => entry.id === sourceId));
                            select({ sourceId, itemId: preset?.itemId ?? '', groupId: preset?.groupId ?? '', selections: preset?.selections ?? {} });
                          }} /></label>
                        {catalogSource && <CodexProxyPicker source={catalogSource} itemId={choice.itemId} selectedGroupId={choice.groupId} selections={choice.selections} busy={busy}
                          latency={latency} onCatalogChange={setCatalog} onPendingChange={setPending}
                          choose={(itemId, groupId) => select({ sourceId: choice.sourceId, itemId, groupId, selections: {} })}
                          chooseMember={(id, member) => select({ ...choice, selections: { ...choice.selections, [id]: member } })} />}
                        <div className="codex-proxy-account-check-actions"><button type="button" className="btn btn-secondary compact" disabled={locked || selections === null} onClick={() => void probe()}>
                          <Activity size={15} />{t('codex.proxy.test')}</button>
                          {requestId.current && <button type="button" className="btn btn-secondary compact" onClick={() => { if (requestId.current) void cancelProxyCatalog(requestId.current).catch(() => {}); }}>{t('codex.proxy.cancelCheck')}</button>}
                          <button type="button" className="btn btn-secondary compact" disabled={locked} onClick={openResources}>{t('codex.proxy.manager.proxies')}</button></div>
                      </div>)
                      : <div className="codex-proxy-account-choice">
                        <label className="codex-proxy-field"><span>{t('codex.proxy.protocol')}</span>
                          <SingleSelectDropdown value={form.protocol} disabled={locked} ariaLabel={t('codex.proxy.protocol')}
                            options={PROTOCOLS.map((protocol) => ({ value: protocol, label: protocol.toUpperCase() }))}
                            onChange={(protocol) => { setForm({ ...form, protocol }); setError(''); }} /></label>
                        <div className="codex-proxy-direct-row">
                          <label className="codex-proxy-field"><span>{t('codex.proxy.host')}</span>
                            <input value={form.host} disabled={locked} spellCheck={false} placeholder="127.0.0.1"
                              onChange={(event) => { setForm({ ...form, host: event.target.value }); setError(''); }} /></label>
                          <label className="codex-proxy-field"><span>{t('codex.proxy.port')}</span>
                            <input value={form.port} disabled={locked} inputMode="numeric" placeholder="8080"
                              onChange={(event) => { setForm({ ...form, port: event.target.value.replace(/[^\d]/g, '') }); setError(''); }} /></label>
                        </div>
                        <div className="codex-proxy-direct-row">
                          <label className="codex-proxy-field"><span>{t('codex.proxy.username')}</span>
                            <input value={form.username} disabled={locked} spellCheck={false} autoComplete="off"
                              placeholder={reusableAuth ? '••••••••' : ''}
                              onChange={(event) => { const username = event.target.value; setForm({ ...form, username }); if (username) setClearAuth(false); setError(''); }} /></label>
                          <label className="codex-proxy-field"><span>{t('codex.proxy.password')}</span>
                            <span className="ag-proxy-password">
                              <input type={showPassword ? 'text' : 'password'} value={form.password} disabled={locked} autoComplete="new-password"
                                placeholder={reusableAuth ? '••••••••' : ''}
                                onChange={(event) => { const password = event.target.value; setForm({ ...form, password }); if (password) setClearAuth(false); setError(''); }} />
                              <button type="button" className="btn btn-secondary compact" disabled={locked}
                                aria-label={t(showPassword ? 'antigravity.proxy.hidePassword' : 'antigravity.proxy.showPassword')}
                                aria-pressed={showPassword} onClick={() => setShowPassword((value) => !value)}>
                                {showPassword ? <EyeOff size={15} /> : <Eye size={15} />}</button>
                            </span></label>
                        </div>
                        {reusableAuth && <div className="codex-proxy-account-check-actions">
                          <span className="codex-proxy-page-note">{t('antigravity.proxy.directAuthSaved')}</span>
                          <button type="button" className="btn btn-secondary compact" disabled={locked}
                            onClick={() => { setClearAuth(true); setForm({ ...form, username: '', password: '' }); setError(''); }}>{t('common.clear')}</button>
                        </div>}
                        {form.password && !form.username && <p className="codex-proxy-page-note" role="alert">{t('antigravity.proxy.directAuthRequired')}</p>}
                        <p className="codex-proxy-page-note">{t('antigravity.proxy.directHint')}</p>
                      </div>}
                  </>}
              {result && <output className="codex-proxy-check-result" aria-live="polite"><ShieldCheck size={18} /><div><strong>{t('codex.proxy.testPassed')}</strong><span>{result.protocol} · {result.ip} · {result.latencyMs} ms</span><span>{t('codex.proxy.draftTested')}</span></div></output>}
              {mode === 'independent' && <p className="codex-proxy-page-note">{t('antigravity.proxy.quotaHint')}</p>}
              <p className="codex-proxy-page-note">{t('antigravity.proxy.restartHint')}</p>
              <p className="codex-proxy-page-note">{t('codex.proxy.unified.restartHint')}</p>
              <p className="codex-proxy-page-note">{t('antigravity.proxy.hostHint')}</p>
            </>}
      </div>
      <footer className="modal-footer"><button type="button" className="btn btn-secondary" disabled={busy || pending} onClick={onClose}>{t('common.close')}</button>
        {!resources && <button type="button" className="btn btn-primary" disabled={!canSave} onClick={() => void submit()}>{busy ? <RefreshCw size={15} className="loading-spinner" /> : <Check size={15} />}{t('common.save')}</button>}</footer>
    </div>
  </div>, document.body);
}
