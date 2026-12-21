import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { ChevronDown, Copy, ExternalLink, Loader2, Plus } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { listAuthorizationBrowsers, type AuthorizationBrowser } from '../../services/authorizationBrowserService';
import { dropdownLayer, dropdownPlacement, type DropdownPlacement } from '../../utils/dropdownPlacement';
import { containsWithScrollbar } from '../../utils/scrollbarContainment';

import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { CUSTOM_BROWSERS_KEY } from '../../utils/durableUiSettings';
import { CustomBrowserEditor, parseCustomBrowsers } from './CustomBrowserEditor';
import './AuthorizationBrowserButton.css';

interface Props {
  label: string;
  busy: boolean;
  disabled?: boolean;
  variant?: 'primary' | 'secondary' | 'danger';
  rememberLabel?: string;
  browser: AuthorizationBrowser | null;
  remember: boolean;
  onSelect: (browser: AuthorizationBrowser | null) => void;
  onRemember: (remember: boolean) => void;
  onOpenAuthorization: () => void;
  onCopyLink?: () => void;
}

export function AuthorizationBrowserButton({
  label, busy, disabled = false, variant = 'primary', rememberLabel,
  browser, remember, onSelect, onRemember, onOpenAuthorization, onCopyLink,
}: Props) {
  const { t } = useTranslation();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [editingCustom, setEditingCustom] = useState(false);
  const customBrowsers = parseCustomBrowsers(useDurableUiSetting(CUSTOM_BROWSERS_KEY));
  const [placement, setPlacement] = useState<DropdownPlacement | null>(null);
  const [browsers, setBrowsers] = useState<AuthorizationBrowser[]>([]);
  const [listing, setListing] = useState<'loading' | 'ready' | 'error'>('loading');
  const anchor = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const unavailable = disabled || busy;
  const visible = open && placement !== null && !unavailable;
  const close = () => {
    setOpen(false);
    anchor.current?.focus();
  };
  useEscCloseTopmost(visible, close, panel);
  useModalFocusTrap(panel, visible, false);

  useLayoutEffect(() => {
    if (!open || unavailable) return;
    const reposition = (event?: Event) => {
      if (event?.target instanceof Node && containsWithScrollbar(panel.current, event.target)) return;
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
        && !containsWithScrollbar(anchor.current, event.target)
        && !containsWithScrollbar(panel.current, event.target)) {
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
  }, [open, unavailable]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    const timeout = window.setTimeout(() => {
      active = false;
      setListing('error');
    }, 5_000);
    void listAuthorizationBrowsers().then((next) => {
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

  const caption = t('common.shared.authorizationBrowser.choose');
  const rememberText = rememberLabel ?? t('common.shared.authorizationBrowser.remember');
  const browserName = browsers.find((item) => item.id === browser?.id)?.name ?? browser?.name;
  const buttonLabel = browserName && !busy
    ? t('common.shared.authorizationBrowser.open', { name: browserName })
    : label;
  const options = [
    { value: null, label: t('common.shared.authorizationBrowser.systemDefault') },
    ...[...(listing === 'ready' ? browsers : []), ...customBrowsers].map((item) => ({
      value: item, label: item.name,
    })),
  ];
  return (
    <div className="authorization-browser-action">
      <button type="button" className={`btn btn-${variant} authorization-browser-submit`}
        title={buttonLabel} disabled={unavailable} onClick={() => { setOpen(false); onOpenAuthorization(); }}>
        {busy ? <Loader2 size={17} className="authorization-browser-spin" /> : <ExternalLink size={17} />}
        <span>{buttonLabel}</span>
      </button>
      <button type="button" className="btn btn-secondary authorization-browser-arrow" ref={anchor}
        aria-haspopup="dialog" aria-expanded={visible} aria-controls={visible ? id : undefined}
        aria-label={caption} title={caption} disabled={unavailable}
        onClick={() => {
          if (open) { close(); return; }
          setEditingCustom(false);
          setListing('loading');
          setOpen(true);
        }}>
        <ChevronDown size={16} aria-hidden="true" />
      </button>
      {visible && createPortal(
        <div id={id} className="authorization-browser-menu" role="dialog" aria-label={caption}
          ref={panel} tabIndex={-1} style={placement}>
          {editingCustom ? (
            <CustomBrowserEditor
              onBack={() => setEditingCustom(false)}
              onSave={(choice) => {
                onSelect(choice);
                setEditingCustom(false);
              }}
            />
          ) : (
            <>
              {onCopyLink && (
                <button type="button" className="btn btn-secondary authorization-browser-custom"
                  onClick={() => { close(); onCopyLink(); }}>
                  <Copy size={15} /> {t('common.shared.oauth.copyAuthLink')}
                </button>
              )}
              <div role="radiogroup" aria-label={caption}>
                {options.map((option) => (
                  <label key={option.value?.id ?? ''} className="authorization-browser-option">
                    <input type="radio" name={`${id}-browser`}
                      checked={option.value?.id === browser?.id}
                      onChange={() => onSelect(option.value)} />
                    <span title={option.value?.id.startsWith('custom:') ? option.value.id.slice('custom:'.length) : option.label}>{option.label}</span>
                  </label>
                ))}
              </div>
              {listing === 'loading' && <p role="status">{t('common.loading')}</p>}
              {listing === 'error' && <p role="alert">{t('common.shared.authorizationBrowser.loadFailed')}</p>}
              {listing === 'ready' && browsers.length + customBrowsers.length === 0 && <p role="status">{t('common.shared.authorizationBrowser.empty')}</p>}
              <label className="authorization-browser-option authorization-browser-remember">
                <input type="checkbox" checked={remember} disabled={!browser && !remember}
                  onChange={(event) => onRemember(event.currentTarget.checked)} />
                <span title={rememberText}>{rememberText}</span>
              </label>
              <button type="button" className="btn btn-secondary authorization-browser-custom"
                onClick={() => setEditingCustom(true)}>
                <Plus size={15} />
                {t('common.shared.authorizationBrowser.custom')}
              </button>
            </>
          )}
        </div>, document.body,
      )}
    </div>
  );
}
