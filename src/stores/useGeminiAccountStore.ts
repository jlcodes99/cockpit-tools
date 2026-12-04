import { create } from 'zustand';
import * as service from '../services/geminiDesktopService';
import type { GeminiDesktopAccount, GeminiDesktopClientInfo, GeminiUsageSnapshot } from '../types/geminiDesktop';
import { isPlatformAvailable } from '../types/platform';
import { emitAccountsChanged, emitCurrentAccountChanged } from '../utils/accountSyncEvents';

const CACHE_KEY = 'agtools.gemini_desktop.accounts.cache.v1';
const CURRENT_ACCOUNT_KEY = 'agtools.gemini_desktop.current_account_id';
const LAUNCH_ON_SWITCH_KEY = 'agtools.gemini_desktop.launch_on_switch';

interface GeminiDisplayCache {
  accounts: GeminiDesktopAccount[];
  lastSuccessfulUsage: Record<string, GeminiUsageSnapshot>;
}

function readCache(): GeminiDisplayCache {
  if (!isPlatformAvailable('gemini_desktop')) return { accounts: [], lastSuccessfulUsage: {} };
  try {
    const cached = JSON.parse(localStorage.getItem(CACHE_KEY) ?? 'null') as GeminiDisplayCache | null;
    if (cached && Array.isArray(cached.accounts) && cached.lastSuccessfulUsage) return cached;
  } catch {
    // Local storage can be unavailable.
  }
  return { accounts: [], lastSuccessfulUsage: {} };
}

function persistCache(accounts: GeminiDesktopAccount[], lastSuccessfulUsage: GeminiDisplayCache['lastSuccessfulUsage']) {
  try {
    // These account summaries contain no credential material. Keep free-form backend errors out of storage.
    const summaries = accounts.map(({ reauth_reason: _reason, note: _note, usage, ...account }) => {
      if (!usage) return account;
      const { error_message: _message, ...snapshot } = usage;
      return { ...account, usage: snapshot };
    });
    localStorage.setItem(CACHE_KEY, JSON.stringify({ accounts: summaries, lastSuccessfulUsage }));
  } catch {
    // Keep the current in-memory state when local storage is unavailable.
  }
}

function readLaunchPreference(fallback = true): boolean {
  try {
    const stored = localStorage.getItem(LAUNCH_ON_SWITCH_KEY);
    return stored === null ? fallback : stored !== 'false';
  } catch {
    return fallback;
  }
}

function readCachedCurrentAccountId(): string | null {
  if (!isPlatformAvailable('gemini_desktop')) return null;
  try {
    return localStorage.getItem(CURRENT_ACCOUNT_KEY) || null;
  } catch {
    return null;
  }
}

interface GeminiAccountState extends GeminiDisplayCache {
  currentAccountId: string | null;
  clientInfo: GeminiDesktopClientInfo | null;
  clientLoading: boolean;
  clientError: boolean;
  loading: boolean;
  hasLoadedAccounts: boolean;
  error: boolean;
  launchOnSwitch: boolean;
  setLaunchOnSwitch: (value: boolean) => void;
  fetchAccounts: (fresh?: boolean) => Promise<void>;
  fetchCurrentAccountId: () => Promise<void>;
  fetchClientInfo: () => Promise<void>;
  accountsChanged: (reason: string) => Promise<void>;
  switchAccount: (id: string) => Promise<Awaited<ReturnType<typeof service.switchGeminiDesktopAccount>>>;
}

let pendingAccounts: Promise<void> | undefined;
let pendingClient: Promise<void> | undefined;
let pendingSwitch: ReturnType<typeof service.switchGeminiDesktopAccount> | undefined;
let refreshAgain = false;
let currentRequest = 0;

export const useGeminiAccountStore = create<GeminiAccountState>((set, get) => ({
  ...readCache(),
  currentAccountId: readCachedCurrentAccountId(),
  clientInfo: null,
  clientLoading: false,
  clientError: false,
  loading: false,
  hasLoadedAccounts: false,
  error: false,
  launchOnSwitch: readLaunchPreference(),

  setLaunchOnSwitch: (value) => {
    try {
      localStorage.setItem(LAUNCH_ON_SWITCH_KEY, String(value));
    } catch {
      // The preference is still usable for this session.
    }
    set({ launchOnSwitch: value });
  },

  fetchAccounts: (fresh = false) => {
    if (pendingAccounts) {
      refreshAgain ||= fresh;
      return pendingAccounts;
    }
    pendingAccounts = Promise.resolve().then(async () => {
      do {
        refreshAgain = false;
        set({ loading: true, error: false });
        const list = service.listGeminiDesktopAccounts().then((accounts) => {
          if (refreshAgain) return;
          const previous = get().lastSuccessfulUsage;
          const lastSuccessfulUsage: GeminiDisplayCache['lastSuccessfulUsage'] = Object.fromEntries(
            accounts.flatMap((account) => {
              const snapshot = account.usage?.status === 'ok' ? account.usage : previous[account.id];
              if (!snapshot) return [];
              const { error_message: _message, ...usage } = snapshot;
              return [[account.id, usage]];
            }),
          );
          set({ accounts, lastSuccessfulUsage, hasLoadedAccounts: true, loading: false });
          persistCache(accounts, lastSuccessfulUsage);
        }, () => {
          if (!refreshAgain) set({ error: true, loading: false });
        });
        await Promise.all([list, get().fetchCurrentAccountId()]);
      } while (refreshAgain);
    }).finally(() => {
      pendingAccounts = undefined;
      set({ loading: false });
    });
    return pendingAccounts;
  },

  fetchCurrentAccountId: async () => {
    const request = ++currentRequest;
    try {
      const currentAccountId = await service.getCurrentGeminiDesktopAccountId();
      if (request !== currentRequest) return;
      set({ currentAccountId });
      try {
        localStorage.setItem(CURRENT_ACCOUNT_KEY, currentAccountId ?? '');
      } catch {
        // The current ID remains available in memory.
      }
    } catch {
      if (request === currentRequest) set({ error: true });
    }
  },

  fetchClientInfo: () => {
    if (!pendingClient) {
      pendingClient = Promise.resolve().then(async () => {
        set({ clientLoading: true, clientError: false });
        try {
          set({ clientInfo: await service.getGeminiDesktopClientInfo() });
        } catch {
          set({ clientError: true });
        }
      }).finally(() => {
        pendingClient = undefined;
        set({ clientLoading: false });
      });
    }
    return pendingClient;
  },

  accountsChanged: async (reason) => {
    await get().fetchAccounts(true);
    void emitAccountsChanged({ platformId: 'gemini_desktop', reason });
  },

  switchAccount: (id) => {
    if (pendingSwitch) return Promise.reject(new Error('GEMINI_SWITCH_IN_PROGRESS'));
    pendingSwitch = service.switchGeminiDesktopAccount(id, readLaunchPreference(get().launchOnSwitch))
      .then(async (result) => {
        await get().accountsChanged('switch');
        void get().fetchClientInfo();
        if (result.switched) {
          void emitCurrentAccountChanged({ platformId: 'gemini_desktop', accountId: result.account.id, reason: 'switch' });
        }
        return result;
      }).finally(() => { pendingSwitch = undefined; });
    return pendingSwitch;
  },
}));
