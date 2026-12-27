import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer, type ViteDevServer } from 'vite';
import type { TraeAccount } from '../types/trae';

let server: ViteDevServer;
let WorkspaceProvider: typeof import('../components/workspace/WorkspaceProvider').WorkspaceProvider;
let TraeAccountsPage: typeof import('./TraeAccountsPage').TraeAccountsPage;
let store: typeof import('../stores/useTraeAccountStore').useTraeAccountStore;
let applyDurableUiSnapshot: typeof import('../utils/durableUiSettings').applyDurableUiSnapshot;
const originalWindow = Object.getOwnPropertyDescriptor(globalThis, 'window');
const originalStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');

before(async () => {
  const data = new Map<string, string>();
  const localStorage = {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => data.set(key, value),
    removeItem: (key: string) => data.delete(key),
  };
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: localStorage });
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    value: Object.assign(new EventTarget(), {
      localStorage, location: { hostname: 'localhost', search: '' },
      setTimeout: () => 0, clearTimeout: () => {}, matchMedia: () => ({ matches: false }),
    }),
  });
  // Server rendering exercises the real page and its view preferences without invoking Tauri.
  server = await createServer({
    server: { middlewareMode: true, watch: null, hmr: false },
    optimizeDeps: { noDiscovery: true, include: [] },
    appType: 'custom',
  });
  const { initI18n } = await server.ssrLoadModule('/src/i18n/index.ts');
  await initI18n();
  ({ WorkspaceProvider } = await server.ssrLoadModule('/src/components/workspace/WorkspaceProvider.tsx'));
  ({ TraeAccountsPage } = await server.ssrLoadModule('/src/pages/TraeAccountsPage.tsx'));
  ({ useTraeAccountStore: store } = await server.ssrLoadModule('/src/stores/useTraeAccountStore.ts'));
  ({ applyDurableUiSnapshot } = await server.ssrLoadModule('/src/utils/durableUiSettings.ts'));
});

after(async () => {
  await server?.close();
  for (const [key, descriptor] of [['window', originalWindow], ['localStorage', originalStorage]] as const) {
    if (descriptor) Object.defineProperty(globalThis, key, descriptor);
    else Reflect.deleteProperty(globalThis, key);
  }
});

function creditPack(productType: number, limit: number, used: number) {
  return {
    entitlement_base_info: { product_type: productType, quota: { credits_limit: limit } },
    usage: { credits_amount: used },
  };
}

for (const platformId of ['trae', 'trae_solo', 'trae_cn', 'trae_solo_cn'] as const) {
  for (const viewMode of ['grid', 'list'] as const) {
    test(`${platformId} ${viewMode} overview shows one remaining credit total per credits account`, () => {
      const account = (id: string, ...packs: unknown[]): TraeAccount => ({
        id,
        email: `${id}@example.test`,
        access_token: '',
        created_at: 1,
        last_used: 1,
        trae_auth_raw: { platformId },
        trae_usage_raw: { code: 0, is_credits_billing: true, user_entitlement_pack_list: packs },
      });
      const [balance, exhausted, unlimited, unknown, legacy] = [
        account('balance', creditPack(1, 100, 125), creditPack(2, 50, 12.5)),
        account('exhausted', creditPack(1, 100, 100)),
        account('unlimited', creditPack(1, -1, 10)),
        account('unknown'),
        { ...account('legacy'), trae_usage_raw: { code: 0 } },
      ];
      Object.assign(store.getInitialState(), { accounts: [balance, exhausted, unlimited, unknown, legacy] });
      applyDurableUiSnapshot({
        values: { [`agtools.${platformId}.accounts_overview_filters.v2_view_mode`]: JSON.stringify(viewMode) },
      });

      const html = renderToStaticMarkup(createElement(WorkspaceProvider, { children: createElement(TraeAccountsPage, { platformId }) }));

      assert.match(html, viewMode === 'grid' ? /class="ghcp-accounts-grid"/ : /<table class="account-table"/);
      const remaining = [...html.matchAll(/<span>Total credits left<\/span><strong>([^<]+)<\/strong>/g)]
        .map((match) => match[1])
        .sort();
      if (platformId === 'trae_cn' || platformId === 'trae_solo_cn') {
        assert.deepEqual(remaining, ['--', '0', '37.5', 'Unlimited']);
        assert.match(html, /Membership credits/);
        assert.match(html, /Bonus credits/);
      } else {
        assert.deepEqual(remaining, []);
        const compactTotals = [...html.matchAll(/class="trae-compact-quota-total"[^>]*>([^<]+)<\/span>/g)]
          .map((match) => match[1]);
        assert.deepEqual(
          compactTotals.filter((total) => total.startsWith('Credits left:') || total === 'Unlimited').sort(),
          ['Credits left: --', 'Credits left: 0', 'Credits left: 37.5', 'Unlimited'],
        );
      }
    });
  }
}
