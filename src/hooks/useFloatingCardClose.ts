import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  hideCurrentFloatingCardWindow,
  hideFloatingCardWindow,
  setFloatingCardConfirmOnClose,
} from '../services/floatingCardService';

export function useFloatingCardClose(
  primary: boolean,
  prompt: boolean,
  setPrompt: (value: boolean) => void,
  reportError: (error: string | null) => void,
) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [skip, setSkip] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const pending = useRef<symbol | null>(null);

  function dismiss() {
    pending.current = null;
    setBusy(false);
    setError(null);
    setOpen(false);
    setSkip(false);
  }

  async function close(confirmed: boolean) {
    if (pending.current) return;
    const operation = Symbol();
    pending.current = operation;
    setBusy(true);
    setError(null);
    let saving = confirmed && primary && skip && prompt;
    try {
      if (saving) {
        await setFloatingCardConfirmOnClose(false);
        setPrompt(false);
        // Cancelling while a preference write is pending must not hide the
        // window later, even if a new confirmation has since been opened.
        if (pending.current !== operation) return;
        saving = false;
      }
      if (primary) await hideFloatingCardWindow();
      else await hideCurrentFloatingCardWindow();
      if (pending.current === operation) dismiss();
    } catch (cause) {
      if (pending.current !== operation) return;
      const message = t(saving ? 'floatingCard.errors.saveCloseFailed' : 'floatingCard.errors.closeFailed', {
        error: cause instanceof Error ? cause.message : String(cause),
      });
      if (confirmed) setError(message);
      else reportError(message);
    } finally {
      if (pending.current === operation) {
        pending.current = null;
        setBusy(false);
      }
    }
  }

  function request() {
    if (open || pending.current) return;
    reportError(null);
    if (!prompt) return close(false);
    setOpen(true);
  }

  return {
    open, busy, error, skip, dismiss, request,
    confirm: () => close(true),
    showPreference: primary && prompt,
    changeSkip: (value: boolean) => { setSkip(value); setError(null); },
  };
}
