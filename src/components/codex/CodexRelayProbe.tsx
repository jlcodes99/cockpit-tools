import { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Activity, CheckCircle2, CircleAlert, Loader2, X } from 'lucide-react';
import { create } from 'zustand';
import type { CodexAccount } from '../../types/codex';
import { platformPlanBadgeClasses } from '../../presentation/platformPlanBadge';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import {
  cancelCodexModelProviderChatTest, testCodexModelProviderChatBatch,
  type CodexModelProviderChatTestTarget,
} from '../../services/codexModelProviderService';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { canProbeRelay, relayProbeBinding, probeRelaySelection, type RelayResult } from './relayProbeRun';
import './CodexRelayProbe.css';

const testKey = 'codex.modelProviders.batchTest.';
const cacheKey = 'codex.relay.probe.v1.';
const useProbe = create<{
  ids: string[]; running?: string; results: Record<string, RelayResult>;
}>(() => ({ ids: [], results: {} }));

function restore(id: string): RelayResult | undefined {
  try {
    const result = JSON.parse(localStorage.getItem(cacheKey + id) ?? 'null');
    if (typeof result?.success === 'boolean' && typeof result.model === 'string'
      && Number.isFinite(result.checkedAt) && typeof result.binding === 'string') return result;
  } catch { /* Storage may be unavailable in this WebView. */ }
}

function save(id: string, result: RelayResult) {
  useProbe.setState(state => ({ results: { ...state.results, [id]: result } }));
  try { localStorage.setItem(cacheKey + id, JSON.stringify(result)); }
  catch { console.warn('[Codex] Cannot persist relay test status'); }
}

function open(ids: string[]) {
  if (!useProbe.getState().ids.length) useProbe.setState({ ids });
}

export function RelayProbeSelection({ ids }: { ids: string[] }) {
  const { t } = useTranslation();
  return <button type="button" className="btn btn-secondary" onClick={() => open(ids)}>
    <Activity size={14} />{t('relayProbe.title')} ({ids.length})
  </button>;
}

function RelayStatus({ account, detail = false }: { account: CodexAccount; detail?: boolean }) {
  const { t } = useTranslation();
  const running = useProbe(s => s.running === account.id);
  const [saved] = useState(() => restore(account.id));
  const latest = useProbe(s => s.results[account.id]) ?? saved;
  const result = latest && latest.binding === relayProbeBinding(account) ? latest : undefined;
  const Icon = running ? Loader2 : !result ? Activity : result.success ? CheckCircle2 : CircleAlert;
  const label = running ? t(testKey + 'status.running') : !result ? t('relayProbe.title')
    : result.success ? t('relayProbe.passed') : t('relayProbe.failed');
  const meta = result && !running ? [result.model || t(testKey + 'modelUnknown'),
    result.durationMs != null && result.durationMs + ' ms', result.httpStatus && 'HTTP ' + result.httpStatus,
    new Date(result.checkedAt).toLocaleString()].filter(Boolean).join(' · ') : '';
  const title = [label, meta].filter(Boolean).join(' · ');
  const state = running ? 'busy' : !result ? 'idle' : result.success ? 'ok' : 'failed';
  if (detail) return <div className="codex-relay-result" data-state={state} title={title}>
    <span>{result || running ? label : t(testKey + 'status.pending')}</span>
    {meta && <span className="codex-relay-text">{meta}</span>}
  </div>;
  return <button type="button" className="btn btn-secondary codex-relay-trigger" data-state={state}
    onClick={() => open([account.id])} title={title} aria-label={t('relayProbe.title') + ' · ' + title}>
    <Icon size={13} className={running ? 'spin' : undefined} />
    <span className="codex-relay-text">{label}{result?.model && !running ? ' · ' + result.model : ''}</span>
  </button>;
}

export function RelayProbeButton({ account }: { account: CodexAccount }) {
  return canProbeRelay(account) ? <RelayStatus key={account.id} account={account} /> : null;
}

async function testOne(target: CodexModelProviderChatTestTarget, model: string, signal: AbortSignal) {
  const runId = 'relay-' + Date.now() + '-' + Math.random().toString(36).slice(2);
  const cancel = () => { void cancelCodexModelProviderChatTest(runId).catch(() => console.warn('[Codex] Relay test cancellation failed')); };
  signal.addEventListener('abort', cancel, { once: true });
  try {
    const batch = await testCodexModelProviderChatBatch({ targets: [target], model, runId });
    return batch.records[0];
  } finally {
    signal.removeEventListener('abort', cancel);
  }
}

type RelayProps = {
  accounts: CodexAccount[];
  mask: (text: string) => string;
  present: (account: CodexAccount) => { displayName: string; planLabel: string; planClass: string };
};

export function CodexRelayProbe(props: RelayProps) {
  const ids = useProbe(s => s.ids);
  if (!ids.length) return null;
  return <RelayDialog {...props} ids={ids} />;
}

function RelayDialog({ accounts, mask, present, ids }: RelayProps & { ids: string[] }) {
  const { t } = useTranslation();
  const dialog = useRef<HTMLDivElement>(null);
  const selection = useMemo(() => {
    const allowed = new Set(ids);
    return new Map(accounts.filter(a => allowed.has(a.id) && canProbeRelay(a)).map(a => [a.id, a]));
  }, [accounts, ids]);
  const current = useRef(selection);
  current.current = selection;
  const items = [...selection.values()];
  const [model, setModel] = useState('');
  const [custom, setCustom] = useState('');
  const [progress, setProgress] = useState<number | null>(null);
  const abort = useRef<AbortController | null>(null);
  const error = useModalErrorState();
  const running = progress !== null;
  const stop = () => {
    abort.current?.abort();
    abort.current = null;
    useProbe.setState({ running: undefined });
    setProgress(null);
  };
  const close = () => { stop(); useProbe.setState({ ids: [] }); };
  useModalFocusTrap(dialog, true);
  useEscCloseTopmost(true, close, dialog);
  useModalScrollLock(true);
  useEffect(() => () => {
    abort.current?.abort();
    abort.current = null;
    useProbe.setState({ running: undefined });
  }, []);
  const models = [...new Set(items.flatMap(a => a.api_model_catalog ?? []))].filter(Boolean);
  const start = async () => {
    if (abort.current) return;
    error.clear();
    const controller = new AbortController();
    abort.current = controller;
    try {
      const result = await probeRelaySelection({
        accounts: items, current: id => current.current.get(id),
        model: model === 'custom' ? custom : model.slice(1), signal: controller.signal,
        report: save, probe: testOne,
        progress: (running, completed) => { useProbe.setState({ running }); setProgress(completed); },
      });
      if (!controller.signal.aborted && result.incomplete) error.report(t('relayProbe.incomplete'));
    } catch {
      if (!controller.signal.aborted) error.report(t('relayProbe.incomplete'));
    } finally {
      if (abort.current === controller) stop();
    }
  };
  return createPortal(<div className="modal-overlay codex-relay-overlay">
    <div className="modal codex-relay-dialog" ref={dialog} role="dialog" aria-modal="true" aria-labelledby="codex-relay-title" tabIndex={-1}>
      <div className="modal-header">
        <h3 id="codex-relay-title">{t('relayProbe.title')}</h3>
        <button type="button" className="modal-close" onClick={close} aria-label={t('common.close')}><X size={18} /></button>
      </div>
      <div className="modal-body">
        <div className="codex-relay-field">
          <span>{t(testKey + 'modelLabel')}</span>
          <SingleSelectDropdown value={model} disabled={running} ariaLabel={t(testKey + 'modelLabel')}
            onChange={value => { setModel(value); error.clear(); }} options={[
              { value: '', label: t(testKey + 'modelAuto') },
              ...models.map(label => ({ value: '@' + label, label })),
              { value: 'custom', label: t(testKey + 'modelCustom') },
            ]} />
          {model === 'custom' && <input className="form-input" value={custom} disabled={running}
            aria-label={t(testKey + 'modelCustom')} placeholder={t(testKey + 'modelCustomPlaceholder')}
            onChange={event => { setCustom(event.target.value); error.clear(); }} />}
          <span className="codex-relay-note">{t('relayProbe.cost')}</span>
        </div>
        <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
        {!items.length && <div role="alert">{t(testKey + 'emptySelection')}</div>}
        {items.map(account => {
          const info = present(account);
          const name = mask(info.displayName);
          return <div className="codex-relay-row" key={account.id}>
            <div className="codex-relay-name">
              <strong className="codex-relay-text" title={name}>{name}</strong>
              <span className={platformPlanBadgeClasses('codex', info.planClass || 'unknown')}>{info.planLabel}</span>
            </div>
            <RelayStatus account={account} detail />
          </div>;
        })}
      </div>
      <div className="modal-footer">
        {running && <span role="status">{progress! + 1} / {items.length}</span>}
        <button type="button" className="btn btn-secondary" onClick={running ? stop : close}>
          {t(running ? 'common.cancel' : 'common.close')}
        </button>
        <button type="button" className="btn btn-primary" disabled={running || !items.length || (model === 'custom' && !custom.trim())}
          onClick={() => void start()}>{t(testKey + 'start')}</button>
      </div>
    </div>
  </div>, document.body);
}
