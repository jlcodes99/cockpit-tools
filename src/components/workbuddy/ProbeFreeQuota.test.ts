import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

test('concurrent free quota reads share only the same platform, account and model until settlement', async () => {
  const pending = deferred<null>();
  const calls: unknown[] = [];
  const service = loadHookModule(new URL('../../services/workbuddyService.ts', import.meta.url), {
    './accountExport': { accountExporter: () => null },
    './providerJsonImport': {},
    '../i18n': {},
    '../utils/workbuddyAuth': {},
    '@tauri-apps/api/core': {
      invoke: (command: string, args: unknown) => {
        assert.equal(command, 'fetch_buddy_model_free_quota');
        calls.push(args);
        return pending.promise;
      },
    },
  });
  const fetch = service.exports.fetchBuddyModelFreeQuota;
  const a = fetch('workbuddy', 'a', 'model');
  assert.equal(fetch('workbuddy', 'a', 'model'), a);
  const b = fetch('workbuddy', 'b', 'model');
  const cn = fetch('codebuddy_cn', 'a', 'model');
  const other = fetch('workbuddy', 'a', 'other');
  assert.equal(calls.length, 4);
  pending.resolve(null);
  await Promise.all([a, b, cn, other]);
  await fetch('workbuddy', 'a', 'model');
  assert.equal(calls.length, 5);
});

function quotaPanel(fetch: (...args: string[]) => Promise<unknown>) {
  let now = 1_800_000_000_000;
  let tick: (() => void) | undefined;
  const t = (key: string, values?: Record<string, unknown>) => [key, ...Object.values(values ?? {})].join(' ');
  const h = loadHookModule(new URL('./WorkbuddyModelProbeModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t, i18n: { resolvedLanguage: 'en-US' } }) },
    '../../presentation/platformAccountPresentation': {},
    '../../hooks/useEscClose': {},
    '../../types/workbuddy': {},
    '../../utils/workbuddyProbeStatus': {},
    '../../services/workbuddyService': { fetchBuddyModelFreeQuota: fetch },
  }, {
    Date: { now: () => now },
    window: {
      setTimeout: (callback: () => void) => { tick = callback; return 1; },
      clearTimeout: () => { tick = undefined; },
    },
  });
  const seen: Array<[string, unknown]> = [];
  const onQuota = (key: string, quota: unknown) => seen.push([key, quota]);
  const select = (accountId: string) => h.render(() => h.exports.ProbeFreeQuota({
    platform: 'workbuddy', accountId, model: 'test', onQuota,
  }));
  return { ...h, select, seen, now, advance(ms: number) { now += ms; tick?.(); } };
}

test('a late model quota result cannot overwrite a different selection, expired percentages disappear', async () => {
  const first = deferred<unknown>();
  const h = quotaPanel(async (_, id) => id === 'a' ? first.promise : {
    remainPercent: 12.5, resetAt: h.now + 65 * 60_000,
  });
  assert.equal(h.select('a').props.role, 'status');
  h.select('b');
  await settlePromises();
  const values = () => h.flush().props.children.props.children.join(' ');
  assert.match(values(), /freeQuotaRemain 12.5.*freeQuotaReset 1 hr 5 min/);
  first.resolve({ remainPercent: 0, resetAt: null });
  await settlePromises();
  assert.match(values(), /freeQuotaRemain 12.5/);
  assert.deepEqual(h.seen, [['b\u0000test', { remainPercent: 12.5, resetAt: h.now + 65 * 60_000 }]]);
  h.advance(65 * 60_000);
  assert.equal(h.flush(), null);
  h.unmount();
});

test('quota fetch failure has an in-panel retry and zero is distinct from missing data', async () => {
  let count = 0;
  const h = quotaPanel(async (_, id) => {
    if (++count === 1) throw new Error('unavailable');
    return id === 'a' ? { remainPercent: 0, resetAt: null } : null;
  });
  h.select('a');
  await settlePromises();
  const error = h.flush();
  assert.equal(error.props.role, 'alert');
  error.props.children[1].props.onClick();
  h.flush();
  await settlePromises();
  assert.match(h.flush().props.children.props.children[0], /freeQuotaExhausted/);
  assert.deepEqual(h.seen, [['a\u0000test', null], ['a\u0000test', { remainPercent: 0, resetAt: null }]]);
  h.select('b');
  await settlePromises();
  assert.equal(h.flush(), null);
  h.unmount();
});
