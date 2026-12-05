import { useEffect, useId, useRef, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { FolderOpen } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { validateCodexCustomBrowser, type CodexBrowser } from '../../services/codexService';
import {
  CODEX_CUSTOM_BROWSERS_KEY, hydrateDurableUiSettings, readDurableUiSetting, saveDurableUiSetting,
} from '../../utils/durableUiSettings';

export function parseCustomBrowsers(value: string | null): CodexBrowser[] {
  try {
    const parsed: unknown = value ? JSON.parse(value) : null;
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((item): item is CodexBrowser =>
      typeof item?.id === 'string' && item.id.startsWith('custom:') &&
      typeof item.name === 'string' && Boolean(item.name.trim()));
  } catch {
    return [];
  }
}

export function CodexCustomBrowserEditor({ onSave, onBack }: {
  onSave: (browser: CodexBrowser) => void;
  onBack: () => void;
}) {
  const { t } = useTranslation();
  const field = useId();
  const input = useRef<HTMLInputElement>(null);
  const pending = useRef(false);
  const active = useRef(false);
  const [busy, setBusy] = useState(false);
  const [path, setPath] = useState('');
  const [error, setError] = useState<'invalidProgram' | 'pickerFailed' | 'saveFailed' | null>(null);

  useEffect(() => {
    active.current = true;
    input.current?.focus();
    return () => { active.current = false; };
  }, []);

  useEffect(() => {
    if (error === 'invalidProgram' && !busy) input.current?.focus();
  }, [busy, error]);

  const run = async (action: () => Promise<void>, failure: 'pickerFailed' | 'saveFailed') => {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (reason) {
      if (active.current) {
        setError(String(reason).replace(/^Error:\s*/, '') === 'CODEX_BROWSER_INVALID_PROGRAM'
          ? 'invalidProgram' : failure);
      }
    } finally {
      pending.current = false;
      if (active.current) setBusy(false);
    }
  };

  const choose = () => run(async () => {
    const selected = await open({ multiple: false, directory: false, title: t('codex.oauth.browser.programPath') });
    if (active.current && typeof selected === 'string') setPath(selected);
  }, 'pickerFailed');

  const save = () => run(async () => {
    const browser = await validateCodexCustomBrowser(path.trim());
    await hydrateDurableUiSettings();
    if (!active.current) return;
    const saved = parseCustomBrowsers(readDurableUiSetting(CODEX_CUSTOM_BROWSERS_KEY));
    if (!saved.some(item => item.id === browser.id)) {
      await saveDurableUiSetting(CODEX_CUSTOM_BROWSERS_KEY, JSON.stringify([...saved, browser]), true);
    }
    if (active.current) onSave(browser);
  }, 'saveFailed');

  return (
    <div className="codex-custom-browser-editor">
      <label htmlFor={field}>{t('codex.oauth.browser.programPath')}</label>
      <div className="codex-custom-browser-field">
        <input id={field} ref={input} className="codex-account-browser-link"
          value={path} disabled={busy} title={path} aria-invalid={error === 'invalidProgram'}
          aria-describedby={error ? `${field}-error` : undefined}
          onChange={event => { setPath(event.currentTarget.value); setError(null); }} />
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => void choose()}
          aria-label={t('codex.oauth.browser.chooseProgram')} title={t('codex.oauth.browser.chooseProgram')}>
          <FolderOpen size={16} />
        </button>
      </div>
      {error && <p id={`${field}-error`} role="alert">{t(`codex.oauth.browser.${error}`)}</p>}
      <div className="codex-custom-browser-actions">
        <button type="button" className="btn btn-secondary" onClick={onBack}>{t('common.back')}</button>
        <button type="button" className="btn btn-primary" disabled={busy || !path.trim()} onClick={() => void save()}>
          {t(busy ? 'common.loading' : 'common.save')}
        </button>
      </div>
    </div>
  );
}
