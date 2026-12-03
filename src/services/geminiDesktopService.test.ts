import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { after, afterEach, before, test } from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { isPlatformAvailable } from '../types/platform';
import type { TFunction } from 'i18next';
import { normalizeProviderPagePlatformId } from '../utils/accountSyncEvents';
import { normalizePlatform } from './platformGroupService';
import { providerAccountProxyApi } from './platformAccountProxyApi';
import { listProviderProxyAccounts } from './platformAccountProxyService';
import { deleteRecycledAccounts, listRecycledAccounts, saveRecycledAccounts } from './accountRecycleBinService';
import { buildAccountTransferBundle } from './accountTransferService';
import {
  launchGeminiDesktop,
  readGeminiDesktopStatus,
  refreshGeminiDesktopAccount,
} from './geminiDesktopService';

before(() => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
});
afterEach(clearMocks);
after(() => {
  Reflect.deleteProperty(globalThis, 'window');
});

for (const [platform, userAgent, available] of [
  ['MacIntel', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', true],
  ['Win32', 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)', false],
  ['Linux x86_64', 'Mozilla/5.0 (X11; Linux x86_64)', false],
] as const) {
  test(`Gemini desktop platform availability on ${platform}`, () => {
    // The registries read navigator when the app imports them.
    execFileSync(process.execPath, ['--import', 'tsx', '--input-type=module', '--eval', `
      import assert from 'node:assert/strict';
      Object.defineProperty(globalThis, 'navigator', {
        value: ${JSON.stringify({ platform, userAgent })},
      });
      const stored = new Map([
        ['agtools.gemini_desktop.accounts.cache.v1', JSON.stringify({
          accounts: [{ id: 'cached-account' }], lastSuccessfulUsage: {},
        })],
        ['agtools.gemini_desktop.current_account_id', 'cached-account'],
      ]);
      Object.defineProperty(globalThis, 'localStorage', { value: {
        getItem: (key) => stored.get(key) ?? null,
      } });
      const { ALL_PLATFORM_IDS, MENU_VISIBLE_PLATFORM_IDS, isTrayPlatform } = await import('./src/types/platform.ts');
      const { isMainWindowNavigablePage } = await import('./src/types/navigation.ts');
      const { PROXY_ACCOUNT_PLATFORMS } = await import('./src/utils/proxyManagementNavigation.ts');
      const { resolvePlatformIdFromPage } = await import('./src/utils/accountSyncEvents.ts');
      const { resolveClassicPlatformSections } = await import('./src/utils/sideNavPlatformEntries.ts');
      const { useGeminiAccountStore } = await import('./src/stores/useGeminiAccountStore.ts');
      const id = 'gemini_desktop';
      const available = ${available};
      assert.equal(ALL_PLATFORM_IDS.includes(id), available);
      assert.equal(isTrayPlatform(id), available);
      assert.equal(isMainWindowNavigablePage('gemini-desktop'), available);
      assert.equal(resolvePlatformIdFromPage('gemini-desktop'), available ? id : null);
      assert.equal(PROXY_ACCOUNT_PLATFORMS.includes(id), available);
      assert.equal(useGeminiAccountStore.getState().accounts.length, available ? 1 : 0);
      assert.equal(useGeminiAccountStore.getState().currentAccountId, available ? 'cached-account' : null);
      const existing = { sidebar: ['antigravity', 'codex'], more: [id, 'zed'] };
      const sections = resolveClassicPlatformSections(MENU_VISIBLE_PLATFORM_IDS, new Set(), existing);
      assert.deepEqual(sections.sidebar, existing.sidebar);
      assert.equal(sections.more.includes(id), available);
      const legacy = resolveClassicPlatformSections(MENU_VISIBLE_PLATFORM_IDS, new Set(), {
        ...existing, more: ['zed'],
      });
      assert.equal(legacy.more.includes(id), available);
    `], { stdio: 'pipe' });
  });
}

test('Gemini detection shares an in-flight probe and can retry after failure', async () => {
  let rejectProbe!: (error: Error) => void;
  const probe = new Promise<never>((_resolve, reject) => { rejectProbe = reject; });
  let requests = 0;
  mockIPC((command) => {
    assert.equal(command, 'gemini_desktop_status');
    return requests++ === 0 ? probe : 'not_found';
  });

  const first = readGeminiDesktopStatus();
  assert.equal(readGeminiDesktopStatus(), first);
  assert.equal(requests, 1);
  rejectProbe(new Error('probe failed'));
  await assert.rejects(first, /probe failed/);
  assert.equal(await readGeminiDesktopStatus(), 'not_found');
  assert.equal(requests, 2);
});

test('Gemini launch invokes the native app command without an account or token', async () => {
  let launched = false;
  mockIPC((command, args) => {
    assert.equal(command, 'gemini_desktop_launch');
    assert.deepEqual(args, {});
    launched = true;
  });

  await launchGeminiDesktop();
  assert.ok(launched);
});

test('Gemini desktop aliases resolve to the independent group and sync scope', () => {
  for (const id of ['gemini-desktop', 'gemini_desktop', 'geminidesktop']) {
    assert.equal(normalizeProviderPagePlatformId(id), 'gemini_desktop');
    assert.equal(normalizePlatform(id), 'gemini_desktop');
  }
  assert.equal(normalizePlatform('gemini'), 'antigravity');
});

test('Gemini proxy rows use the native platform key and preserve the raw tier', async () => {
  mockIPC((command, args) => {
    if (command === 'list_gemini_desktop_accounts') {
      return [{ id: 'a', email: null, user_alias: 'local-user', plan_tier: 'TIER_NEON' }];
    }
    assert.equal(command, 'platform_account_proxy_list');
    assert.deepEqual(args, { platform: 'gemini_desktop' });
    return [];
  });
  await providerAccountProxyApi('gemini_desktop').list();
  const [row] = await listProviderProxyAccounts('gemini_desktop', ((key: string) => key) as TFunction);
  assert.equal(row.displayName, 'local-user');
  assert.equal(row.planLabel, 'TIER_NEON');
  assert.match(row.planClass, /gemini-desktop-tier-neon/);
});

test('Gemini recycle bin lists and deletes local entries without offering export', async () => {
  const requests: string[] = [];
  mockIPC((command, args) => {
    requests.push(command);
    switch (command) {
      case 'list_gemini_desktop_recycled_accounts':
        return [{ recycle_id: 'record', account: { id: 'a', email: null, display_name: 'Account', plan_tier: 'TIER2' }, deleted_at: 123 }];
      case 'delete_gemini_desktop_recycled_accounts':
        assert.deepEqual(args, { recycleIds: ['record'] });
        return;
      default:
        assert.fail(command);
    }
  });
  const records = await listRecycledAccounts('gemini_desktop');
  assert.deepEqual(records, [{
    id: 'record', account_id: 'a', email: 'Account', account_name: 'Account', plan_type: 'TIER2', deleted_at: 123,
  }]);
  assert.equal(await saveRecycledAccounts('gemini_desktop', ['record']), false);
  await deleteRecycledAccounts('gemini_desktop', ['record'], false);
  assert.deepEqual(requests, [
    'list_gemini_desktop_recycled_accounts',
    'delete_gemini_desktop_recycled_accounts',
  ]);
});

test('Gemini refresh shares work for the same account and retries after failure', async () => {
  let rejectRefresh!: (error: Error) => void;
  const firstRefresh = new Promise<never>((_resolve, reject) => { rejectRefresh = reject; });
  const ids: string[] = [];
  mockIPC((command, args) => {
    assert.equal(command, 'refresh_gemini_desktop_account');
    const id = (args as { accountId: string }).accountId;
    ids.push(id);
    return ids.length === 1 ? firstRefresh : { id, email: null };
  });
  const first = refreshGeminiDesktopAccount('a');
  assert.equal(refreshGeminiDesktopAccount('a'), first);
  assert.equal((await refreshGeminiDesktopAccount('b')).id, 'b');
  rejectRefresh(new Error('refresh failed'));
  await assert.rejects(first, /refresh failed/);
  assert.equal((await refreshGeminiDesktopAccount('a')).email, '');
  assert.deepEqual(ids, ['a', 'b', 'a']);
});

test('Account transfer never exports Gemini credentials', async () => {
  mockIPC((command) => {
    assert.notEqual(command, 'list_gemini_desktop_accounts');
    return [];
  });
  const bundle = await buildAccountTransferBundle();
  const expected = isPlatformAvailable('gemini_desktop') ? { account_count: 0, exported_data: [] } : undefined;
  assert.deepEqual(bundle.platforms.gemini_desktop, expected);
});
