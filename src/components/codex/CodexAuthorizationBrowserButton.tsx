import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { ChevronDown, ExternalLink, Loader2, Plus } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { listCodexBrowsers, type CodexBrowser } from '../../services/codexService';
import { dropdownLayer, dropdownPlacement, type DropdownPlacement } from '../../utils/dropdownPlacement';

import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { CODEX_CUSTOM_BROWSERS_KEY } from '../../utils/durableUiSettings';
import { CodexCustomBrowserEditor, parseCustomBrowsers } from './CodexCustomBrowserEditor';
import './CodexAuthorizationBrowserButton.css';

interface Props {
  label: string;
  busy: boolean;
  browser: CodexBrowser | null;
  remember: boolean;
  onSelect: (browser: CodexBrowser | null) => void;
  onRemember: (remember: boolean) => void;
  onOpenAuthorization: () => void;
}

export function CodexAuthorizationBrowserButton({
  label, busy, browser, remember, onSelect, onRemember, onOpenAuthorization,
}: Props) {
  const { t } = useTranslation();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [editingCustom, setEditingCustom] = useState(false);
  const customBrowsers = parseCustomBrowsers(useDurableUiSetting(CODEX_CUSTOM_BROWSERS_KEY));
  const [placement, setPlacement] = useState<DropdownPlacement | null>(null);
  const [browsers, setBrowsers] = useState<CodexBrowser[]>([]);
  const [listing, setListing] = useState<'loading' | 'ready' | 'error'>('loading');
  const anchor = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const visible = open && placement !== null && !busy;
  const close = () => {
    setOpen(false);
    anchor.current?.focus();
  };
  useEscCloseTopmost(visible, close, panel);
  useModalFocusTrap(panel, visible, false);

  useLayoutEffect(() => {
    if (!open || busy) return;
    const reposition = (event?: Event) => {
      if (event?.target instanceof Node && panel.current?.contains(event.target)) return;
      const trigger = anchor.current;
      if (!trigger) return;
      const layers = [];
      for (let element: Element | null = trigger; element; element = element.parentElement) {
        layers.push(window.getComputedStyle(element).zIndex);
      }
      setPlacement(dropdownPlacement(
        trigger.getBoundingClientRect(),
        { width: window.innerWidth, height: window.innerHeight },
        'down', 320, 280, dropdownLayer(layers),
      ));
    };
    const dismissOutside = (event: PointerEvent) => {
      if (event.target instanceof Node
        && !anchor.current?.contains(event.target) && !panel.current?.contains(event.target)) {
        setOpen(false);
      }
    };
    reposition();
    window.addEventListener('resize', reposition);
    window.addEventListener('scroll', reposition, true);
    document.addEventListener('pointerdown', dismissOutside);
    return () => {
      window.removeEventListener('resize', reposition);
      window.removeEventListener('scroll', reposition, true);
      document.removeEventListener('pointerdown', dismissOutside);
    };
  }, [busy, open]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    const timeout = window.setTimeout(() => {
      active = false;
      setListing('error');
    }, 5_000);
    void listCodexBrowsers().then((next) => {
      if (!active) return;
      setBrowsers(next);
      setListing('ready');
    }, () => {
      if (!active) return;
      setListing('error');
    }).finally(() => window.clearTimeout(timeout));
    return () => { active = false; window.clearTimeout(timeout); };
  }, [open]);

  useEffect(() => {
    if (visible && !editingCustom) {
      (panel.current?.querySelector<HTMLInputElement>('input[type="radio"]:checked')
        ?? panel.current?.querySelector<HTMLInputElement>('input[type="radio"]'))?.focus();
    }
  }, [visible, editingCustom]);

  const caption = t('codex.oauth.browser.choose');
  const browserName = browsers.find((item) => item.id === browser?.id)?.name ?? browser?.name;
  const buttonLabel = browserName && !busy
    ? t('codex.oauth.browser.open', { name: browserName })
    : label;
  const options = [
    { value: null, label: t('codex.oauth.browser.systemDefault') },
    ...[...(listing === 'ready' ? browsers : []), ...customBrowsers].map((item) => ({
      value: item, label: item.name,
    })),
  ];
  return (
    <div className="codex-oauth-browser-action">
      <button type="button" className="btn btn-primary codex-oauth-browser-submit"
        title={buttonLabel} disabled={busy} onClick={() => { setOpen(false); onOpenAuthorization(); }}>
        {busy ? <Loader2 size={17} className="codex-oauth-browser-spin" /> : <ExternalLink size={17} />}
        <span>{buttonLabel}</span>
      </button>
      <button type="button" className="btn btn-secondary codex-oauth-browser-arrow" ref={anchor}
        aria-haspopup="dialog" aria-expanded={visible} aria-controls={visible ? id : undefined}
        aria-label={caption} title={caption} disabled={busy}
        onClick={() => {
          if (open) { close(); return; }
          setEditingCustom(false);
          setListing('loading');
          setOpen(true);
        }}>
        <ChevronDown size={16} aria-hidden="true" />
      </button>
      {visible && createPortal(
        <div id={id} className="codex-oauth-browser-menu" role="dialog" aria-label={caption}
          ref={panel} tabIndex={-1} style={placement}>
          {editingCustom ? (
            <CodexCustomBrowserEditor
              onBack={() => setEditingCustom(false)}
              onSave={(choice) => {
                onSelect(choice);
                setEditingCustom(false);
              }}
            />
          ) : (
            <>
              <div role="radiogroup" aria-label={caption}>
                {options.map((option) => (
                  <label key={option.value?.id ?? ''} className="codex-oauth-browser-option">
                    <input type="radio" name={`${id}-browser`}
                      checked={option.value?.id === browser?.id}
                      onChange={() => onSelect(option.value)} />
                    <span title={option.value?.id.startsWith('custom:') ? option.value.id.slice('custom:'.length) : option.label}>{option.label}</span>
                  </label>
                ))}
              </div>
              {listing === 'loading' && <p role="status">{t('common.loading')}</p>}
              {listing === 'error' && <p role="alert">{t('codex.oauth.browser.loadFailed')}</p>}
              {listing === 'ready' && browsers.length + customBrowsers.length === 0 && <p role="status">{t('codex.oauth.browser.empty')}</p>}
              <label className="codex-oauth-browser-option codex-oauth-browser-remember">
                <input type="checkbox" checked={remember} disabled={!browser && !remember}
                  onChange={(event) => onRemember(event.currentTarget.checked)} />
                <span title={t('codex.oauth.browser.remember')}>{t('codex.oauth.browser.remember')}</span>
              </label>
              <button type="button" className="btn btn-secondary codex-oauth-browser-custom"
                onClick={() => setEditingCustom(true)}>
                <Plus size={15} />
                {t('codex.oauth.browser.custom')}
              </button>
            </>
          )}
        </div>, document.body,
      )}
    </div>
  );
}
