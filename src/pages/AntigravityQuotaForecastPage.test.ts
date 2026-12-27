import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { QuotaCalibrationRequest } from '../types/antigravityTokenUsage';
import { quotaForecastHistoryRange } from '../utils/antigravityQuotaForecast';

function setup(t: TestContext, now = new Date(2026, 11, 27, 12).getTime()) {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'], now });
  const reads: { request: QuotaCalibrationRequest; task: ReturnType<typeof deferred<unknown>> }[] = [];
  let accountReads = 0;
  const state = { accounts: [], error: null as string | null, async fetchAccounts() { accountReads++; } };
  const Report = () => null;
  const hook = loadHookModule(new URL('./AntigravityQuotaForecastPage.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../components/OverviewTabsHeader': { OverviewTabsHeader: () => null },
    '../components/antigravity/AntigravityQuotaForecast': { AntigravityQuotaForecast: Report },
    '../services/antigravityTokenUsageService': {
      analyzeAntigravityQuotaCapacity(request: QuotaCalibrationRequest) {
        const task = deferred<unknown>();
        reads.push({ request, task });
        return task.promise;
      },
    },
    '../stores/useAccountStore': {
      useAccountStore: Object.assign((select: (s: typeof state) => unknown) => select(state), { getState: () => state }),
    },
  }, {
    Date,
    window: Object.assign(new EventTarget(), { setTimeout, clearTimeout }),
    document: Object.assign(new EventTarget(), { visibilityState: 'visible' }),
  });
  t.after(hook.unmount);
  hook.render(() => hook.exports.default({ onNavigate() {} }));
  const panel = () => hook.flush().props.children[1].props;
  const reload = () => {
    const button = panel().children[0].props.children[1].props;
    assert.equal(button.disabled, false);
    button.onClick();
    hook.flush();
  };
  return {
    reads, state, reload, replay: hook.replayEffects, accountReads: () => accountReads,
    busy: () => panel()['aria-busy'],
    error: () => panel().children.some((child: any) => child?.props?.role === 'alert'),
    report: () => panel().children.find((child: any) => child?.type === Report)?.props.forecast,
  };
}

test('replaying effects or retrying a slow forecast does not duplicate local reads and a late success recovers', async t => {
  const page = setup(t);
  page.replay();
  assert.equal(page.busy(), true);
  assert.deepEqual({ ...page.reads[0].request }, { tier: 'pro', ...quotaForecastHistoryRange(Date.now()) });
  t.mock.timers.tick(15_000);
  assert.equal(page.busy(), false);
  assert.equal(page.error(), true);
  assert.equal(page.report(), undefined);
  page.reload();
  assert.equal(page.reads.length, 1);
  assert.equal(page.accountReads(), 1);
  assert.equal(page.error(), false);
  page.reads[0].task.resolve({ accounts: [] });
  await settlePromises();
  assert.equal(page.report().days.length, 14);
  assert.equal(page.busy(), false);
});

test('a failed refresh keeps same-day results, and a shared account error is never presented as empty history', async t => {
  const page = setup(t);
  page.reads[0].task.resolve({ accounts: [] });
  await settlePromises();
  assert.ok(page.report());
  page.reload();
  assert.equal(page.busy(), true);
  assert.ok(page.report());
  page.reads[1].task.reject(new Error('offline'));
  await settlePromises();
  assert.ok(page.report());
  assert.equal(page.error(), true);
  page.reload();
  page.state.error = 'accounts unavailable';
  page.reads[2].task.resolve({ accounts: [] });
  await settlePromises();
  assert.equal(page.error(), true);
  page.state.error = null;
  page.reload();
  page.reads[3].task.resolve({ accounts: [] });
  await settlePromises();
  assert.equal(page.error(), false);
  assert.ok(page.report());
});

test('midnight advances the local history window and ignores a late response for the previous day', async t => {
  const midnight = new Date(2027, 0, 1).getTime();
  const page = setup(t, midnight - 2000);
  t.mock.timers.tick(2000);
  assert.equal(page.busy(), true);
  assert.equal(page.reads.length, 2);
  assert.equal(page.reads[1].request.untilMs, midnight - 1);
  page.reads[1].task.resolve({ accounts: [] });
  await settlePromises();
  page.reads[0].task.reject(new Error('old day'));
  await settlePromises();
  assert.equal(page.error(), false);
  assert.equal(page.report().days[0].from, midnight);
});
