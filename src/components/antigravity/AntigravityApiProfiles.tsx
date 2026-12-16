import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { createPortal } from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { KeyRound, Pencil, Plus, Terminal, Trash2, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { AccountCard } from '../platform/AccountAppearance';
import { AntigravityLaunchDialog } from '../AntigravityLaunchDialog';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import './AntigravityApiProfiles.css';

interface Profile {
  id: string;
  name: string;
  baseUrl: string;
  model: string;
}

type Action = { kind: 'add' } | { kind: 'edit' | 'delete' | 'launch'; profile: Profile };
type Mask = (value: string) => string;

export function AntigravityApiProfiles({ mask, onPresenceChange }: {
  mask: Mask;
  onPresenceChange: (present: boolean) => void;
}) {
  const { t } = useTranslation();
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [action, setAction] = useState<Action>();
  const [state, setState] = useState<'loading' | 'ready' | 'failed'>('loading');
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let disposed = false;
    setState('loading');
    invoke<Profile[]>('list_antigravity_api_profiles').then((cards) => {
      if (disposed) return;
      setProfiles(cards);
      setState('ready');
    }).catch(() => { if (!disposed) setState('failed'); });
    return () => { disposed = true; };
  }, [attempt]);
  useEffect(() => { onPresenceChange(profiles.length > 0); }, [onPresenceChange, profiles.length]);

  const close = () => setAction(undefined);
  return (
    <section className="agy-api" aria-label="Gemini API · agy CLI" aria-busy={state === 'loading'}>
      <div className="agy-api-row">
        <strong><KeyRound size={15} aria-hidden /> Gemini API · agy CLI</strong>
        {state === 'failed' ? (
          <button className="btn btn-secondary" onClick={() => setAttempt(attempt + 1)}>{t('common.retry')}</button>
        ) : (
          <button className="btn btn-secondary" disabled={state !== 'ready'} onClick={() => setAction({ kind: 'add' })}>
            <Plus size={15} />{t(state === 'loading' ? 'common.loading' : 'codex.modelProviders.add')}
          </button>
        )}
      </div>
      {state === 'failed' && <p className="client-launch-hint" role="alert">{t('antigravityApi.failed')}</p>}
      {profiles.length > 0 && <div className="accounts-grid">
        {profiles.map((profile) => (
          <AccountCard key={profile.id} className="account-card agy-api-card">
            <strong>{mask(profile.name)}</strong>
            <span>{profile.baseUrl ? mask(profile.baseUrl) : 'Google Gemini API'}</span>
            {profile.model && <span>{mask(profile.model)}</span>}
            <div className="agy-api-row">
              <button className="btn btn-primary" onClick={() => setAction({ kind: 'launch', profile })}>
                <Terminal size={15} />{t('antigravityLaunch.launchIsolated')}
              </button>
              <button className="btn btn-secondary icon-only" aria-label={t('common.edit')} title={t('common.edit')}
                onClick={() => setAction({ kind: 'edit', profile })}><Pencil size={15} /></button>
              <button className="btn btn-secondary icon-only" aria-label={t('common.delete')} title={t('common.delete')}
                onClick={() => setAction({ kind: 'delete', profile })}><Trash2 size={15} /></button>
            </div>
          </AccountCard>
        ))}
      </div>}
      {action?.kind === 'launch' ? (
        <AntigravityLaunchDialog initialClient="cli" apiProfileId={action.profile.id}
          account={{ label: mask(action.profile.name), badge: 'Gemini API' }} onClose={close} />
      ) : action && (
        <ProfileEditor action={action} mask={mask} onClose={close} onSaved={(cards) => { setProfiles(cards); close(); }} />
      )}
    </section>
  );
}

function ProfileEditor({ action, mask, onClose, onSaved }: {
  action: Action;
  mask: Mask;
  onClose: () => void;
  onSaved: (profiles: Profile[]) => void;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const pending = useRef(false);
  const [busy, setBusy] = useState(false);
  const error = useModalErrorState();
  const profile = action.kind === 'add' ? undefined : action.profile;
  const removing = action.kind === 'delete';
  const [baseUrl, setBaseUrl] = useState(profile?.baseUrl ?? '');
  useModalFocusTrap(dialog, true);
  useEscCloseTopmost(true, () => { if (!pending.current) onClose(); }, dialog);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    error.clear();
    const form = new FormData(event.currentTarget);
    try {
      const cards = removing
        ? await invoke<Profile[]>('delete_antigravity_api_profile', { id: action.profile.id })
        : await invoke<Profile[]>('save_antigravity_api_profile', { draft: {
          id: profile?.id, name: form.get('name'), baseUrl, model: form.get('model'), apiKey: form.get('apiKey'),
        } });
      onSaved(cards);
    } catch (cause) {
      // Never display raw IPC failures for a request containing a key.
      const code = String(cause);
      error.report(code === 'ANTIGRAVITY_API_INVALID_URL' ? 'antigravityApi.invalidUrl'
        : code === 'ANTIGRAVITY_API_KEY_REQUIRED' ? 'antigravityApi.editKey'
        : code === 'ANTIGRAVITY_API_INVALID_FIELDS' ? 'antigravityApi.invalidFields' : 'antigravityApi.failed');
    } finally {
      pending.current = false;
      setBusy(false);
    }
  };

  return createPortal(
    <div className="modal-overlay">
      <div ref={dialog} className="modal client-launch-dialog agy-api-editor" role="dialog"
        aria-modal="true" aria-labelledby={titleId} tabIndex={-1}>
        <div className="modal-header">
          <h2 id={titleId} className="client-launch-heading">
            {t(removing ? 'common.delete' : profile ? 'common.edit' : 'codex.modelProviders.add')} · Gemini API
          </h2>
          <button className="modal-close" type="button" disabled={busy} aria-label={t('common.close')} onClick={onClose}><X /></button>
        </div>
        <form className="modal-body" id={titleId + '-form'} autoComplete="off" onSubmit={submit}>
          {removing ? <p>{t('antigravityApi.remove', { name: mask(action.profile.name) })}</p> : (
            <div className="cli-launch-fields">
              <p className="client-launch-hint">{t('antigravityApi.hint')}</p>
              <label className="cli-launch-field">{t('codex.modelProviders.fields.name')}
                <input className="cli-launch-input" name="name" defaultValue={profile?.name} disabled={busy} required />
              </label>
              <label className="cli-launch-field">{t('codex.modelProviders.baseUrl')}{t('common.optional')}
                <input className="cli-launch-input" name="baseUrl" placeholder="https://generativelanguage.googleapis.com"
                  value={baseUrl} onChange={(e) => setBaseUrl(e.currentTarget.value)} spellCheck={false} disabled={busy} />
              </label>
              <label className="cli-launch-field">{t('relay.apiKeyLabel')}
                <input className="cli-launch-input" name="apiKey" type="password" autoComplete="new-password"
                  disabled={busy} required={!profile || baseUrl.trim() !== profile.baseUrl} />
                {profile && <span className="cli-launch-note">{t('antigravityApi.editKey')}</span>}
              </label>
              <label className="cli-launch-field">{t('antigravityTokenUsage.filters.modelLabel')}{t('common.optional')}
                <input className="cli-launch-input" name="model" defaultValue={profile?.model} disabled={busy} spellCheck={false} />
                <span className="cli-launch-note">{t('antigravityApi.modelHint')}</span>
              </label>
            </div>
          )}
          <ModalErrorMessage message={error.message && t(error.message)} scrollKey={error.scrollKey} position="bottom" />
        </form>
        <div className="modal-footer">
          <button className="btn btn-secondary" type="button" onClick={onClose} disabled={busy}>{t('common.cancel')}</button>
          <button className={removing ? 'btn btn-danger' : 'btn btn-primary'} type="submit"
            form={titleId + '-form'} disabled={busy}>{t(removing ? 'common.delete' : 'common.save')}</button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
