import { useCallback, useEffect, useRef, useState } from 'react';
import type { CodexBrowser } from '../services/codexService';
import { useDurableUiSetting } from './useDurableUiSetting';
import { CODEX_ACCOUNT_BROWSER_PREFIX, saveDurableUiSetting } from '../utils/durableUiSettings';

const preferenceKey = (accountId: string) =>
  `${CODEX_ACCOUNT_BROWSER_PREFIX}${encodeURIComponent(accountId)}` as const;

function parseBrowser(value: string | null): CodexBrowser | null {
  try {
    const browser = value ? JSON.parse(value) : null;
    if (typeof browser?.id === 'string' && browser.id && typeof browser.name === 'string' && browser.name.trim()) {
      return { id: browser.id, name: browser.name };
    }
  } catch {
    // An unreadable setting is treated as the system default.
  }
  return null;
}

export function useCodexBrowserPreference(active: boolean, accountId: string | null, onSaveError: () => void) {
  const stored = parseBrowser(useDurableUiSetting(active && accountId ? preferenceKey(accountId) : undefined));
  const [draft, setDraft] = useState<{ browser: CodexBrowser | null; remember: boolean }>();
  const browser = draft ? draft.browser : stored;
  const remember = draft?.remember ?? (stored !== null);
  const writeSequence = useRef(0);
  const latest = useRef({ active, accountId, browser, remember, onSaveError });
  latest.current = { active, accountId, browser, remember, onSaveError };

  useEffect(() => {
    writeSequence.current += 1;
    setDraft(undefined);
  }, [active, accountId]);

  const save = useCallback(async (id: string, value: CodexBrowser | null) => {
    const write = ++writeSequence.current;
    try {
      await saveDurableUiSetting(preferenceKey(id), JSON.stringify(value), true);
    } catch {
      if (latest.current.active && writeSequence.current === write) {
        latest.current.onSaveError();
      }
    }
  }, []);

  const select = (next: CodexBrowser | null) => {
    setDraft({ browser: next, remember: Boolean(next && remember) });
    if (accountId && remember) void save(accountId, next);
  };
  const setRemember = (next: boolean) => {
    setDraft({ browser, remember: next });
    if (accountId) void save(accountId, next ? browser : null);
  };
  const rememberNewAccount = useCallback((savedId: string) => {
    const selection = latest.current;
    if (selection.active && !selection.accountId && selection.browser && selection.remember) {
      void save(savedId, selection.browser);
    }
  }, [save]);

  return { browser, remember, select, setRemember, rememberNewAccount };
}
