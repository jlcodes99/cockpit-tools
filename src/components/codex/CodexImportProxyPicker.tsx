import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CodexImportProxy } from '../../services/codexService';
import { catalogErrorKey, getProxyCatalog, type ProxyCatalog } from '../../services/codexProxyCatalogService';
import { proxySourceInspectable } from '../../utils/codexProxyPickerModel';
import { sourceDefaultDraft } from '../../utils/codexProxySelection';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { CodexProxyPicker } from './CodexProxyPicker';
import { useProxyLatency } from './useProxyLatency';

interface Props {
  value: CodexImportProxy | null;
  onChange: (choice: CodexImportProxy | null) => void;
  busy: boolean;
}

/** An import-scoped choice. Clearing the field does not turn off proxy selection. */
export function CodexImportProxyPicker({ value, onChange, busy }: Props) {
  const { t } = useTranslation();
  const enabled = value !== null;
  const [catalog, setCatalog] = useState<ProxyCatalog | null>(null);
  const [error, setError] = useState('');
  const [pending, setPending] = useState(false);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    if (!enabled) return;
    let ignore = false;
    setError('');
    void getProxyCatalog().then(result => {
      if (!ignore) setCatalog(result);
    }, cause => {
      if (!ignore) setError(catalogErrorKey(cause));
    });
    return () => { ignore = true; };
  }, [enabled, revision]);
  const sources = catalog?.sources.filter(proxySourceInspectable) ?? [];
  const selected = value && typeof value === 'object' ? value : null;
  const source = sources.find(item => item.id === selected?.sourceId);
  const latency = useProxyLatency(source);
  const blocked = busy || pending;
  const selectSource = (sourceId: string) => {
    if (!sourceId) return onChange('');
    const draft = sourceDefaultDraft(sources.find(item => item.id === sourceId));
    onChange({ sourceId, itemId: draft?.itemId ?? '', groupId: draft?.groupId || null,
      selections: draft?.selections ?? {} });
  };
  return <div className="codex-oauth-proxy-setup">
    <label className="codex-import-api-service-toggle">
      <span className="codex-import-api-service-toggle-copy">
        <strong>{t('codex.oauthProxy.import')}</strong>
        <small>{t('codex.oauthProxy.importHint')}</small>
      </span>
      <input type="checkbox" checked={enabled} disabled={blocked}
        onChange={event => onChange(event.target.checked ? '' : null)} />
      <span className="codex-import-api-service-switch" />
    </label>
    {enabled && <>
      <SingleSelectDropdown variant="compact" value={selected?.sourceId ?? ''} disabled={blocked}
        ariaLabel={t('codex.proxy.catalog.sources')}
        options={[{ value: '', label: t('codex.oauthProxy.urlLabel') },
          ...sources.map(item => ({ value: item.id, label: item.name }))]} onChange={selectSource} />
      {typeof value === 'string' && <div className="codex-oauth-proxy-field">
        <input type="password" value={value} disabled={blocked} autoComplete="off" spellCheck={false}
          aria-label={t('codex.oauthProxy.urlLabel')} placeholder={t('codex.oauthProxy.urlPlaceholder')}
          onChange={event => onChange(event.target.value)} />
      </div>}
      {selected && source && <CodexProxyPicker key={source.id} source={source} itemId={selected.itemId}
        selectedGroupId={selected.groupId ?? ''} selections={selected.selections}
        busy={busy} latency={latency} onCatalogChange={setCatalog} onPendingChange={setPending}
        choose={(itemId, groupId) => onChange({ ...selected, itemId, groupId: groupId || null, selections: {} })}
        chooseMember={(group, member) => onChange({ ...selected, selections: { ...selected.selections, [group]: member } })} />}
      {selected && catalog && !source && <ModalErrorMessage message={t('codex.proxy.sourceUnavailable')} />}
      {error && <><ModalErrorMessage message={t(error)} />
        <button type="button" className="btn btn-secondary" disabled={blocked}
          onClick={() => setRevision(current => current + 1)}>{t('common.retry')}</button></>}
    </>}
  </div>;
}
