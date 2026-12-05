import { useCallback, useEffect, useRef, useState } from 'react';
import type { AuthorizationBrowser } from '../services/authorizationBrowserService';
import { useDurableUiSetting } from './useDurableUiSetting';
import { AUTHORIZATION_BROWSER_PREFIX, CODEX_ACCOUNT_BROWSER_PREFIX, saveDurableUiSetting, type DurableUiSettingKey } from '../utils/durableUiSettings';

function preferenceKey(platform: string, accountId: string | null): DurableUiSettingKey | undefined {
  if (platform === 'codex') {
    return accountId ? `${CODEX_ACCOUNT_BROWSER_PREFIX}${encodeURIComponent(accountId)}` : undefined;
  }
  const key = `${AUTHORIZATION_BROWSER_PREFIX}${encodeURIComponent(platform)}` as const;
  return accountId ? `${key}.account.${encodeURIComponent(accountId)}` : key;
}

function parseBrowser(value: string | null): AuthorizationBrowser | null {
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

export function useAuthorizationBrowserPreference(active: boolean, accountId: string | null, onSaveError: () => void, platform = 'codex') {
  const key = preferenceKey(platform, accountId);
  const stored = parseBrowser(useDurableUiSetting(active ? key : undefined));
  const [draft, setDraft] = useState<{
    key: DurableUiSettingKey | undefined;
    browser: AuthorizationBrowser | null;
    remember: boolean;
  }>();
  const currentDraft = active && draft?.key === key ? draft : undefined;
  const browser = currentDraft ? currentDraft.browser : stored;
  const remember = currentDraft?.remember ?? (stored !== null);
  const writeSequence = useRef(0);
  const latest = useRef({ active, accountId, platform, browser, remember, onSaveError });
  latest.current = { active, accountId, platform, browser, remember, onSaveError };

  useEffect(() => {
    writeSequence.current += 1;
    setDraft(undefined);
  }, [active, key]);

  const save = useCallback(async (key: DurableUiSettingKey, value: AuthorizationBrowser | null) => {
    const write = ++writeSequence.current;
    try {
      await saveDurableUiSetting(key, JSON.stringify(value), true);
    } catch {
      if (latest.current.active && writeSequence.current === write) {
        latest.current.onSaveError();
      }
    }
  }, []);

  const select = (next: AuthorizationBrowser | null) => {
    setDraft({ key, browser: next, remember: Boolean(next && remember) });
    if (key && remember) void save(key, next);
  };
  const setRemember = (next: boolean) => {
    setDraft({ key, browser, remember: next });
    if (key) void save(key, next ? browser : null);
  };
  const rememberNewAccount = useCallback((savedId: string) => {
    const selection = latest.current;
    if (selection.active && !selection.accountId && selection.browser && selection.remember) {
      const key = preferenceKey(selection.platform, savedId);
      if (key) void save(key, selection.browser);
    }
  }, [save]);

  return { browser, remember, select, setRemember, rememberNewAccount };
}
