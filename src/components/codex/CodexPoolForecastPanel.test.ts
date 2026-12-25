import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import * as model from './codexPoolForecast';
import type { QuotaHistory } from './codexQuotaHistoryChart';

function find(node: any, test: (item: any) => boolean): any {
  if (Array.isArray(node)) return node.map(child => find(child, test)).find(Boolean);
  if (!node?.props) return undefined;
  return test(node) ? node : find(node.props.children, test);
}

test('pool history shares one read across windows and ignores late results from a different owner', async t => {
  const requests: ReturnType<typeof deferred<QuotaHistory>>[] = [];
  const now = model.DAY * 30;
  t.mock.timers.enable({ apis: ['Date'], now });
  let cleanup!: () => void;
  const i18n = { language: 'en' };
  const page = loadHookModule(new URL('./CodexPoolForecastPanel.tsx', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke(name: string, args: { members: { id: string }[]; from: number; to: number }) {
        assert.equal(name, 'get_codex_pool_quota_history');
        assert.equal(args.members[0].id, 'one');
        assert.equal(args.to - args.from, model.DAY);
        const request = deferred<QuotaHistory>();
        requests.push(request);
        return request.promise.then(history => [{ id: 'one', history }]);
      },
    },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n }) },
    '../../utils/tauriEventListener': {
      subscribeTauriEvent(name: string, cb: () => void) {
        assert.equal(name, 'codex:quota-history-cleaned');
        cleanup = cb;
        return () => {};
      },
    },
    './codexPoolForecast': model,
    './CodexAccountPlanBadge': {},
    '../../types/codex': {formatCodexResetTime: () => ''},
  }, { Date, window: { setInterval, clearInterval } });
  t.after(page.unmount);
  const account = { id: 'one', organization_id: 'A', quota: {
    hourly_percentage: 60, weekly_percentage: 90, hourly_window_minutes: 300, weekly_window_minutes: 10080,
  }};
  const history: QuotaHistory = {
    shortConsumed: 4, weeklyConsumed: 2, intervalMinutes: 15,
    points: [{ bucketStart: now - model.DAY, observedAt: now - model.DAY, shortRemaining: 61, weeklyRemaining: 91 }],
  };
  page.render(() => page.exports.CodexPoolForecast({accounts: [account], resolveDisplayName: () => 'test'}));
  page.replayEffects();
  await settlePromises();
  const plot = () => find(page.flush(), item => !!item.props.accounts);
  const click = (text: string) => {
    find(page.flush(), item => item.type === 'button' && item.props.children === text).props.onClick();
    page.flush();
  };
  assert.equal(requests.length, 1);
  const weekButton = (lang: string) => {
    const label = new Intl.NumberFormat(lang, {style: 'unit', unit: 'week', unitDisplay: 'short'}).format(8);
    return find(page.flush(), item => item.type === 'button' && item.props.children === label);
  };
  assert.ok(weekButton('en'));
  i18n.language = 'zh-CN';
  assert.ok(weekButton('zh-CN'));
  assert.equal(weekButton('en'), undefined);
  click('codex.thresholds.shortCycle');
  await settlePromises();
  assert.equal(requests.length, 1);
  account.organization_id = 'B';
  page.flush();
  await settlePromises();
  requests[1].resolve(history);
  await settlePromises();
  assert.equal(plot().props.points[0].value, 61);
  requests[0].reject(new Error('stale'));
  await settlePromises();
  click('codex.thresholds.weekly');
  assert.equal(plot().props.points[0].value, 91);
  cleanup();
  assert.equal(plot(), undefined);
  await settlePromises();
  requests[2].reject(new Error('locked'));
  await settlePromises();
  assert.ok(find(page.flush(), item => item.props.role === 'alert'));
  click('common.retry');
  await settlePromises();
  requests[3].resolve({...history, points: []});
  await settlePromises();
  assert.equal(find(page.flush(), item => item.props.role === 'alert'), undefined);
  assert.equal(plot(), undefined);
});

test('one unreadable short member never invalidates weekly totals and can be retried on its own', async t => {
  const now = model.DAY * 30;
  t.mock.timers.enable({ apis: ['Date'], now });
  const batches: string[][] = [];
  const page = loadHookModule(new URL('./CodexPoolForecastPanel.tsx', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(name: string, args: { members: {id:string}[] }) {
        assert.equal(name,'get_codex_pool_quota_history');
        batches.push(args.members.map(m => m.id));
        return args.members.map(({id}) => ({
          id, history: id === 'short' && batches.length === 1 ? null : {
            points: [{ bucketStart: now - model.DAY, observedAt: now - model.DAY, weeklyRemaining: 30, shortRemaining: 20 }],
            shortConsumed: 2, weeklyConsumed: 4, intervalMinutes: 15,
          },
        }));
      },
    },
    'react-i18next': { useTranslation: () => ({ t: (key:string) => key, i18n:{language:'en'} }) },
    '../../utils/tauriEventListener': { subscribeTauriEvent: () => () => {} },
    './codexPoolForecast':model, './CodexAccountPlanBadge':{},
    '../../types/codex': {formatCodexResetTime: () => ''},
  }, { Date, window:{setInterval, clearInterval} });
  t.after(page.unmount);
  const accounts = ['one','short','two'].map(id => ({id,created_at:1,quota:{
    hourly_percentage:50,weekly_percentage:70,hourly_window_minutes:300,weekly_window_minutes:10080,
    weekly_window_present: id !== 'short',hourly_window_present:true,
  }}));
  page.render(() => page.exports.CodexPoolForecast({accounts,resolveDisplayName: (a:{id:string}) => a.id}));
  const plot = () => find(page.flush(), item => !!item.props.accounts);
  const click = (text:string) => {
    find(page.flush(),item=>item.type==='button' && item.props.children===text).props.onClick();
    page.flush();
  };
  await settlePromises();
  assert.deepEqual(Array.from(batches[0]), ['one','short','two']);
  assert.equal(plot().props.points[0].value,60);
  click('codex.thresholds.shortCycle');
  assert.ok(find(page.flush(),item=>item.props.role==='alert'));
  assert.equal(plot(),undefined);
  click('common.retry');
  await settlePromises();
  assert.deepEqual(Array.from(batches[1]),['short']);
  assert.equal(plot().props.points[0].value,60);
  click('codex.thresholds.weekly');
  assert.equal(plot().props.points[0].value,60);
  assert.equal(batches.length,2);
});

test('retry during a later history batch does not redispatch members still being read', async t => {
  const now = model.DAY * 30;
  t.mock.timers.enable({ apis: ['Date'], now });
  const next = deferred<void>();
  const batches: string[][] = [];
  const page = loadHookModule(new URL('./CodexPoolForecastPanel.tsx', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(_: string, args: { members: {id:string}[] }) {
        const index = batches.length;
        batches.push(Array.from(args.members, m => m.id));
        if (index === 1) await next.promise;
        return args.members.map(({id}) => ({
          id, history: index === 0 && id === '00' ? null : {
            points: [], shortConsumed: 2, weeklyConsumed: 4, intervalMinutes: 15,
          },
        }));
      },
    },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: {language: 'en'} }) },
    '../../utils/tauriEventListener': { subscribeTauriEvent: () => () => {} },
    './codexPoolForecast': model, './CodexAccountPlanBadge': {},
    '../../types/codex': {formatCodexResetTime: () => ''},
  }, { Date, window: { setInterval, clearInterval } });
  t.after(page.unmount);
  const accounts = Array.from({ length: 34 }, (_, i) => ({
    id: String(i).padStart(2, '0'), created_at: 1, quota: {
      hourly_percentage: 50, weekly_percentage: 70, hourly_window_minutes: 300, weekly_window_minutes: 10080,
    },
  }));
  page.render(() => page.exports.CodexPoolForecast({accounts, resolveDisplayName: (a:{ id:string }) => a.id}));
  await settlePromises();
  assert.deepEqual(batches.map(batch => batch.length), [32,2]);
  const retry = find(page.flush(), node => node.type === 'button' && node.props.children === 'common.retry');
  retry.props.onClick();
  page.flush();
  await settlePromises();
  next.resolve();
  await settlePromises();
  assert.deepEqual(batches.slice(1), [['32','33'],['00']]);
  assert.equal(find(page.flush(), item => item.props.role === 'alert'), undefined);
});
