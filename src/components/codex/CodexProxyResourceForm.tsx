import { useEffect, useRef, useState } from 'react';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { previewDurableUiSetting } from '../../utils/durableUiSettings';
import { createPortal } from 'react-dom';
import { open } from '@tauri-apps/plugin-dialog';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useTranslation } from 'react-i18next';
import { Download, Eye, EyeOff, ClipboardPaste, FileUp, RefreshCw, Server, X } from 'lucide-react';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { detectProxyInputKind, emptyProxyForm, isSubscriptionProxy, PROXY_IMPORT_MAX_BYTES, proxyFormUrl } from '../../utils/codexProxyPresentation';
import { catalogErrorKey, catalogUnsupportedKey, previewProxyImport, type ProxyImportOptions, type ProxyImportPreview } from '../../services/codexProxyCatalogService';
export interface ProxySourceDraft { name: string; kind: 'subscription' | 'manual'; input: string; options: ProxyImportOptions }
interface Props { busy: boolean; error: string; onSubmit: (draft: ProxySourceDraft) => void; onClose: () => void; onCancel?: () => void; onEdit: () => void }
const protocols = ['http', 'https', 'socks5', 'socks5h'];
const PROXY_IMPORT_PROTOCOL_KEY = 'codex.proxyImportProtocol';
export function CodexProxyResourceForm({ busy, error, onSubmit, onClose, onCancel, onEdit }: Props) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<'paste' | 'manual'>('paste');
  const [kind, setKind] = useState('auto');
  const [name, setName] = useState('');
  const [resourceDirectory, setResourceDirectory] = useState('');
  const [input, setInput] = useState('');
  const fileInput = useRef<HTMLInputElement>(null);
  const reader = useRef<FileReader | null>(null);
  const [reading, setReading] = useState(false);
  const [fileName, setFileName] = useState('');
  const [fileError, setFileError] = useState('');
  const [userAgent, setUserAgent] = useState('');
  const [downloadMode, setDownloadMode] = useState('system');
  const [downloadProxy, setDownloadProxy] = useState('');
  const [form, setForm] = useState(emptyProxyForm);
  const savedProtocol = useDurableUiSetting(PROXY_IMPORT_PROTOCOL_KEY);
  const protocol = savedProtocol && protocols.includes(savedProtocol) ? savedProtocol : 'socks5';
  const [format, setFormat] = useState('auto');
  const [skipInvalid, setSkipInvalid] = useState(false);
  const [skipDuplicates, setSkipDuplicates] = useState(true);
  const [revealed, setRevealed] = useState(false);
  const [invalid, setInvalid] = useState(false);
  const [preview, setPreview] = useState<ProxyImportPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [previewError, setPreviewError] = useState('');
  const root = useRef<HTMLDivElement>(null);
  useModalFocusTrap(root, true);
  useModalScrollLock(true);
  useEscCloseTopmost(true, () => { if (!busy) onClose(); }, root);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const value = mode === 'manual' ? proxyFormUrl(form) ?? '' : input;
  const resolvedKind = mode === 'manual' ? 'manual' : kind === 'auto' ? detectProxyInputKind(value) : kind as 'manual' | 'subscription';
  const fallbackName = fileName || t('codex.proxy.catalog.listName');
  const directoryError = error === t('codex.proxy.catalog.resourceDirectoryRequired') ? error : '';
  const subscription = resolvedKind === 'subscription' ? {
    userAgent: userAgent.trim(), direct: downloadMode === 'direct', proxy: downloadMode === 'custom' ? downloadProxy.trim() : '',
  } : undefined;
  const proxyInvalid = !!subscription && downloadMode === 'custom' && !isSubscriptionProxy(subscription.proxy);
  const options = { protocol, format, skipInvalid, skipDuplicates, fallbackName, resourceDirectory, rulesName: t('codex.proxy.catalog.rulesName'), subscription };
  useEffect(() => () => {
    const pending = reader.current; reader.current = null; pending?.abort();
  }, []);
  useEffect(() => {
    let stale = false; setPreview(null); setPreviewError('');
    if (!value.trim() || resolvedKind !== 'manual') { setPreviewing(false); return; }
    setPreviewing(true);
    const timer = setTimeout(() => {
      void previewProxyImport(value, { protocol, format, skipInvalid, skipDuplicates, fallbackName })
        .then((result) => { if (!stale) setPreview(result); })
        .catch((caught) => { if (!stale) setPreviewError(catalogErrorKey(caught)); })
        .finally(() => { if (!stale) setPreviewing(false); });
    }, 300);
    return () => { stale = true; clearTimeout(timer); };
  }, [value, resolvedKind, protocol, format, skipInvalid, skipDuplicates, fallbackName]);
  useEffect(() => {
    if (!invalid && !error && !previewError && !fileError) return;
    const target = root.current?.querySelector<HTMLElement>('[aria-invalid="true"], [role="alert"]');
    target?.scrollIntoView({ block: 'nearest' }); target?.focus({ preventScroll: true });
  }, [invalid, error, previewError, fileError]);
  const edit = () => { setInvalid(false); setFileError(''); onEdit(); };
  const readFile = (file: File) => {
    edit();
    if (file.size > PROXY_IMPORT_MAX_BYTES) { setFileError('codex.proxy.catalog.tooLarge'); return; }
    const current = new FileReader();
    reader.current = current;
    setReading(true);
    const timeout = setTimeout(() => current.abort(), 10_000);
    current.onloadend = () => {
      clearTimeout(timeout);
      if (reader.current !== current) return;
      reader.current = null;
      setReading(false);
      if (current.error || typeof current.result !== 'string') { setFileError('codex.proxy.catalog.resourceMissing'); return; }
      if (!current.result.trim()) { setFileError('codex.proxy.catalog.invalidInput'); return; }
      setFileName(file.name.replace(/\.(?:ya?ml|json|txt)$/i, ''));
      setInput(current.result);
      setKind('auto');
      setRevealed(false);
    };
    current.readAsText(file);
  };
  const locateLine = (line: number) => {
    const field = textarea.current; if (!field) return;
    const start = input.split('\n').slice(0, line - 1).reduce((n, text) => n + text.length + 1, 0);
    field.focus(); field.setSelectionRange(start, input.indexOf('\n', start) < 0 ? input.length : input.indexOf('\n', start));
  };
  const blocked = reading || !!fileError || (resolvedKind === 'manual' && (!preview || previewing || !!previewError || (preview.invalid > 0 && !skipInvalid) || (!preview.nativeProfile && !preview.pendingProviders && preview.valid + (skipDuplicates ? 0 : preview.duplicates) === 0)));
  const submit = () => { if (!value.trim() || blocked || proxyInvalid) { setInvalid(true); return; } onSubmit({ name: name.trim(), kind: resolvedKind, input: value, options }); };
  return createPortal(<div className="modal-overlay codex-resource-add-overlay">
    <div ref={root} className="modal codex-resource-add-dialog" role="dialog" aria-modal="true" aria-labelledby="codex-resource-add-title" tabIndex={-1}>
    <header className="modal-header"><h2 id="codex-resource-add-title">{t('codex.proxy.managerResources.add')}</h2>
      <button type="button" className="btn btn-secondary compact" disabled={busy} aria-label={t('common.close')} onClick={onClose}><X size={16} /></button></header>
    <div className="modal-body codex-resource-add">
    <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.optionalName')}</span><div className="codex-proxy-secret"><input value={name} disabled={busy} maxLength={80} autoComplete="off" placeholder={t('codex.proxy.catalog.autoName')} onChange={(event) => { setName(event.target.value); edit(); }} /></div></label>
    <div className="codex-proxy-mode" role="group" aria-label={t('codex.proxy.inputMode')}>
      {(['paste', 'manual'] as const).map((option) => <button key={option} type="button" className={'btn btn-secondary compact' + (mode === option ? ' active' : '')}
        aria-pressed={mode === option} disabled={busy || reading} onClick={() => { setMode(option); setInput(''); setFileName(''); setForm(emptyProxyForm()); setRevealed(false); edit(); }}>
        {option === 'paste' ? <ClipboardPaste size={14} /> : <Server size={14} />}{t('codex.proxy.catalog.input_' + option)}</button>)}
    </div>
    {mode === 'paste' ? <>
      <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.pasteHint')}</span>
        <textarea ref={textarea} className={'codex-resource-links' + (revealed ? '' : ' concealed')} value={input} disabled={busy || reading} rows={4}
          autoComplete="off" spellCheck={false} aria-invalid={invalid && !value.trim()}
          onChange={(event) => { setFileName(''); setInput(event.target.value); edit(); }} />{invalid && !value.trim() && <span className="codex-strategy-field-error" role="alert">{t('codex.proxy.catalog.invalidInput')}</span>}</label>
      <div className="codex-resource-import-controls">
        <input hidden ref={fileInput} type="file" accept=".yaml,.yml,.json,.txt" onChange={(event) => {
          const file = event.target.files?.[0]; event.target.value = ''; if (file) readFile(file);
        }} />
        <button type="button" className="btn btn-secondary compact" disabled={busy || reading} onClick={() => fileInput.current?.click()}>
          <FileUp size={15} />{t(reading ? 'common.loading' : 'codex.proxy.catalog.chooseFile')}
        </button>
        <button type="button" className="btn btn-secondary compact" disabled={busy} onClick={() => setRevealed(!revealed)}>{revealed ? <EyeOff size={15} /> : <Eye size={15} />}{t(revealed ? 'codex.proxy.hideCredentials' : 'codex.proxy.showCredentials')}</button>
        <SingleSelectDropdown variant="compact" value={kind} disabled={busy || reading} ariaLabel={t('codex.proxy.catalog.inputType')}
          options={[{ value: 'auto', label: t('codex.proxy.catalog.autoDetect') }, { value: 'subscription', label: t('codex.proxy.catalog.input_subscription') }, { value: 'manual', label: t('codex.proxy.catalog.input_text') }]}
          onChange={(next) => { setKind(next); edit(); }} /></div>
      {fileError && <div role="alert" tabIndex={-1} className="codex-proxy-page-error">{t(fileError)}</div>}
      {!!value && !preview?.nativeProfile && <p className="codex-proxy-page-note">{t(resolvedKind === 'subscription' ? 'codex.proxy.catalog.detectedSubscription' : 'codex.proxy.catalog.detectedNodes')}</p>}
      {subscription && <div className="codex-resource-import-controls">
        <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.downloadVia')}</span>
          <SingleSelectDropdown variant="compact" disabled={busy} value={downloadMode} options={[
            { value: 'system', label: t('codex.proxy.catalog.downloadSystem') },
            { value: 'direct', label: t('codex.proxy.catalog.downloadDirect') },
            { value: 'custom', label: t('codex.proxy.catalog.downloadProxy') },
          ]} onChange={(next) => { setDownloadMode(next); edit(); }} />
        </label>
        <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.userAgent')}</span>
          <div className="codex-proxy-secret"><input value={userAgent} disabled={busy} placeholder="Clash Verge" autoComplete="off" spellCheck={false}
            onChange={(event) => { setUserAgent(event.target.value); edit(); }} /></div>
        </label>
        {downloadMode === 'custom' && <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.downloadProxy')}</span>
          <div className="codex-proxy-secret"><input value={downloadProxy} disabled={busy} type={revealed ? 'text' : 'password'} autoComplete="off" spellCheck={false}
            placeholder="http://127.0.0.1:7890" aria-invalid={invalid && proxyInvalid} onChange={(event) => { setDownloadProxy(event.target.value); edit(); }} /></div>
          {invalid && proxyInvalid && <span className="codex-strategy-field-error" role="alert">{t('codex.proxy.invalidUrl')}</span>}
        </label>}
      </div>}
      {resolvedKind === 'manual' && !(preview?.nativeProfile && preview.structured) && <div className="codex-resource-import-controls">
        <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.defaultProtocol')}</span><SingleSelectDropdown variant="compact" value={protocol} disabled={busy} options={protocols.map((p) => ({ value: p, label: p.toUpperCase() }))} onChange={(next) => {
          previewDurableUiSetting(PROXY_IMPORT_PROTOCOL_KEY, next); edit();
        }} /></label>
        <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.credentialFormat')}</span><SingleSelectDropdown variant="compact" value={format} disabled={busy}
          options={[{ value: 'auto', label: t('codex.proxy.catalog.autoDetect') }, { value: 'host_auth', label: 'host:port:username:password' }, { value: 'auth_at_host', label: 'username:password@host:port' }, { value: 'host_at_auth', label: 'host:port@username:password' }]}
          onChange={(next) => { setFormat(next); edit(); }} /></label></div>}
    </> : <div className="codex-proxy-form">
      <label className="codex-proxy-field"><span>{t('codex.proxy.protocol')}</span><SingleSelectDropdown variant="compact" value={form.protocol} disabled={busy} options={protocols.map((p) => ({ value: p, label: p.toUpperCase() }))} onChange={(next) => { setForm({ ...form, protocol: next }); edit(); }} /></label>
      {(['host', 'port', 'username', 'password'] as const).map((field) => <label className={'codex-proxy-field field-' + field} key={field}><span>{t('codex.proxy.' + field)}</span><div className="codex-proxy-secret">
        <input value={form[field]} type={['username', 'password'].includes(field) && !revealed ? 'password' : 'text'} autoComplete="off" spellCheck={false} disabled={busy} maxLength={field === 'port' ? 5 : 2048} inputMode={field === 'port' ? 'numeric' : undefined}
          aria-invalid={invalid && !value && ['host', 'port'].includes(field)} onChange={(event) => { setForm({ ...form, [field]: event.target.value }); edit(); }} />
        {field === 'password' && <button type="button" className="btn btn-secondary compact" disabled={busy} aria-label={t(revealed ? 'codex.proxy.hideCredentials' : 'codex.proxy.showCredentials')} onClick={() => setRevealed(!revealed)}>{revealed ? <EyeOff size={14} /> : <Eye size={14} />}</button>}</div></label>)}
    </div>}
    {mode === 'paste' && <label className="codex-proxy-field"><span>{t('codex.proxy.catalog.resourceDirectory')}</span>
      <div className="codex-proxy-secret"><input value={resourceDirectory} disabled={busy} autoComplete="off" aria-invalid={!!directoryError} onChange={(event) => { setResourceDirectory(event.target.value); setPreviewError(''); edit(); }} />
      <button type="button" className="btn btn-secondary compact" disabled={busy} onClick={() => {
        setPreviewError(''); void open({ directory: true, multiple: false }).then((selected) => {
          if (typeof selected === 'string') { setResourceDirectory(selected); edit(); }
        }).catch(() => setPreviewError('codex.proxy.catalog.resourceMissing'));
      }}>{t('codex.proxy.catalog.browseResources')}</button></div>
      <small>{t('codex.proxy.catalog.resourceDirectoryHint')}</small></label>}
    {directoryError && <span className="codex-strategy-field-error" role="alert">{directoryError}</span>}
    {previewing && <p role="status" className="codex-proxy-page-note">{t('codex.proxy.catalog.recognizing')}</p>}
    {previewError && <div role="alert" tabIndex={-1} className="codex-proxy-page-error">{t(previewError)}</div>}
    {preview && <div className="codex-resource-preview">
      <p role="status">{preview.nativeProfile ? t('codex.proxy.catalog.nativePreview') : preview.pendingProviders ? t('codex.proxy.catalog.pendingProviders', { count: preview.pendingProviders }) : t('codex.proxy.catalog.previewCount', { valid: preview.valid, invalid: preview.invalid, duplicates: preview.duplicates })}</p>
      <div className="codex-resource-preview-rows">{[...preview.rows].sort((a, b) => Number(!!b.error) - Number(!!a.error)).slice(0, 100).map((row) => <div key={row.line} className={row.error ? 'invalid' : ''}>
        <button type="button" className="btn btn-secondary compact" disabled={busy || preview.structured} onClick={() => locateLine(row.line)}>{preview.structured ? '#' + row.line : t('codex.proxy.catalog.line', { line: row.line })}</button><span>
          {row.error ? t(row.error === 'IMPORT_AMBIGUOUS' ? 'codex.proxy.catalog.ambiguous' : row.error === 'IMPORT_INVALID' ? 'codex.proxy.catalog.invalidInput' : catalogUnsupportedKey({ error: row.error })) : row.name}
          {!row.error && <small>{row.protocol}{(row.duplicate || row.authenticated !== null) && <> · {t(row.duplicate ? 'codex.proxy.catalog.duplicate' : row.authenticated ? 'codex.proxy.catalog.authenticated' : 'codex.proxy.catalog.noAuth')}</>}</small>}</span></div>)}</div>
      {preview.rows.length > 100 && <p className="codex-proxy-page-note">{t('codex.proxy.catalog.previewLimit')}</p>}
      <div className="codex-resource-import-controls">
        {preview.invalid > 0 && <button type="button" className={'btn btn-secondary compact' + (skipInvalid ? ' active' : '')} disabled={busy} aria-pressed={skipInvalid} onClick={() => { setSkipInvalid(!skipInvalid); edit(); }}>{t('codex.proxy.catalog.skipInvalid')}</button>}
        {preview.duplicates > 0 && <button type="button" className={'btn btn-secondary compact' + (skipDuplicates ? ' active' : '')} disabled={busy} aria-pressed={skipDuplicates} onClick={() => { setSkipDuplicates(!skipDuplicates); edit(); }}>{t('codex.proxy.catalog.skipDuplicates')}</button>}</div>
    </div>}
    {invalid && mode === 'manual' && <div className="codex-proxy-page-error" role="alert">{t('codex.proxy.catalog.invalidInput')}</div>}
    {error && !directoryError && <div className="codex-proxy-page-error" role="alert" tabIndex={-1}>{error}</div>}
    <details className="codex-proxy-page-details codex-resource-import-notice"><summary>{t('common.advancedSettings')}</summary><p className="codex-proxy-page-note">{t('codex.proxy.catalog.importNotice')}</p></details>
    </div>
    <footer className="modal-footer">
      <button type="button" className="btn btn-secondary" disabled={busy && !onCancel} onClick={busy ? onCancel : onClose}>{t('common.cancel')}</button>
      <button type="button" className="btn btn-primary" disabled={busy || blocked} onClick={submit}>{busy ? <RefreshCw size={15} className="loading-spinner" /> : <Download size={15} />}{t(busy ? 'common.processing' : 'codex.proxy.catalog.import')}</button>
    </footer>
    </div>
  </div>, document.body);
}
