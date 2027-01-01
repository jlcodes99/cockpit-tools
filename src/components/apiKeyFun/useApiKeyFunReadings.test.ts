import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function fixture() {
  const timers = new Set<() => void>();
  const modelCalls: Array<ReturnType<typeof deferred<unknown>>> = [];
  const calls: Array<{
    apiKey: string; baseUrl: string;
    usage: ReturnType<typeof deferred<unknown>>;
  }> = [];
  const t = (key: string) => key;
  const hook = loadHookModule(new URL('./useApiKeyFunReadings.ts', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t }) },
    '../../utils/apiKeyFunPrefill': {},
    '../../utils/apikeyFunLinks': {},
    '../../services/modelProviderUsageService': {
      queryModelProviderUsage(input: { apiKey: string; baseUrl: string }) {
        const call = { ...input, usage: deferred<unknown>() };
        calls.push(call);
        return call.usage.promise;
      },
      listModelProviderModels() {
        const models = deferred<unknown>();
        modelCalls.push(models);
        return models.promise;
      },
    },
  }, { window: {
    setTimeout(fn: () => void) { timers.add(fn); return fn; },
    clearTimeout(fn: () => void) { timers.delete(fn); },
  } });
  const saved: string[] = [];
  const save = (key: string) => saved.push(key);
  return {
    ...hook, calls, modelCalls, saved,
    run: (key: string, base = 'global') => hook.render(() => hook.exports.useApiKeyFunReadings(key, base, save)),
    tick() { const next = [...timers]; timers.clear(); next.forEach(fn => fn()); },
  };
}

test('opening without a saved key never queries and stale results cannot be associated with a different key or route', async t => {
  const app = fixture();
  t.after(app.unmount);
  assert.equal(app.run('').queryingUsage, false);
  app.tick();
  assert.equal(app.calls.length, 0);
  app.run('typing');
  app.run('first');
  app.replayEffects();
  app.tick();
  assert.equal(app.calls.length, 1);
  assert.equal(app.calls[0].apiKey, 'first');
  app.run('second');
  app.tick();
  app.run('second', 'mainland');
  app.tick();
  const [abandoned, priorRoute, current] = app.calls;
  assert.equal(current.baseUrl, 'mainland');
  app.modelCalls[2].resolve({ models: [{ id: 'gpt-a' }, { id: ' GPT-A ' }, { id: ' ' }] });
  current.usage.resolve({ remaining: 0 });
  await settlePromises();
  app.modelCalls[1].resolve({ models: [{ id: 'wrong' }] });
  priorRoute.usage.reject(new Error());
  abandoned.usage.resolve({ remaining: 1000 });
  app.modelCalls[0].reject(new Error());
  await settlePromises();
  const view = app.flush();
  assert.equal(view.usage.remaining, 0);
  assert.equal(view.apiKeyFunModelCatalog.join(), 'gpt-a');
  assert.equal(view.queryError, undefined);
  assert.deepEqual(app.saved, ['second']);
  const fresh = app.run('third');
  assert.equal(fresh.usage, null);
  assert.equal(fresh.apiKeyFunModelCatalog.length, 0);
  assert.equal(fresh.queryingUsage, true);
  app.run('');
  app.tick();
  assert.equal(app.calls.length, 3);
});

test('usage and models fail independently, identical requests share pending work and a completed read can be refreshed', async t => {
  const app = fixture();
  t.after(app.unmount);
  app.run('sample');
  app.tick();
  const shared = app.exports.relayReadings('global', 'sample');
  assert.equal(app.calls.length, 1);
  assert.equal(shared.models, app.modelCalls[0].promise);
  app.calls[0].usage.reject(new Error('offline'));
  app.modelCalls[0].resolve({ models: [{ id: 'gpt-test' }] });
  await settlePromises();
  const first = app.flush();
  assert.equal(first.queryError, 'apiKeyFun.error.queryFailed');
  assert.equal(first.apiKeyFunModelCatalog[0], 'gpt-test');
  first.refresh();
  assert.equal(app.flush().queryError, undefined);
  app.tick();
  assert.equal(app.calls.length, 2);
  app.calls[1].usage.resolve({ remaining: 12 });
  app.modelCalls[1].reject(new Error('offline'));
  await settlePromises();
  const second = app.flush();
  assert.equal(second.usage.remaining, 12);
  assert.equal(second.modelsError, 'apiKeyFun.models.queryFailed');
  assert.equal(second.apiKeyFunModelCatalog.length, 0);
});

test('the selected vault item is identified by id, not by a repeated alias or the displayed key prefix', () => {
  const { selectedRelayKey, usagePrimaryValue } = fixture().exports;
  const keys = [{ id: 'a', name: 'Work' }, { id: 'b', name: 'Work' }];
  assert.equal(selectedRelayKey(keys, 'b'), keys[1]);
  assert.equal(selectedRelayKey(keys, null), keys[0]);
  assert.equal(selectedRelayKey([], 'a'), undefined);
  assert.equal(usagePrimaryValue({ remaining: 0, balance: 50, unit: 'USD' }, '∞'), '0 USD');
  assert.equal(usagePrimaryValue({ quotaUnlimited: true, remaining: 0 }, '∞'), '∞');
  assert.equal(usagePrimaryValue(null, '∞'), '—');
});

test('retrying a failed balance never replays its rejection or duplicates an unfinished model request', async t => {
  const app = fixture();
  t.after(app.unmount);
  app.run('sample');
  app.tick();
  app.calls[0].usage.reject(new Error('timeout'));
  await settlePromises();
  const first = app.flush();
  assert.ok(first.queryError && first.queryingModels && !first.queryingUsage);
  first.refresh();
  app.flush();
  app.tick();
  assert.equal(app.calls.length, 2);
  assert.equal(app.modelCalls.length, 1);
  assert.deepEqual(app.saved, []);
  app.calls[1].usage.resolve({ remaining: 0, isValid: true });
  app.modelCalls[0].resolve({ models: [{ id: 'gpt-example' }] });
  await settlePromises();
  const next = app.flush();
  assert.equal(next.usage.remaining, 0);
  assert.equal(next.queryError, undefined);
  assert.equal(next.apiKeyFunModelCatalog[0], 'gpt-example');
  assert.deepEqual(app.saved, ['sample']);
});

test('only known balance and validity fields can replace a saved observation', () => {
  const { savedRelayUsage } = fixture().exports;
  const previous = { lastRemaining: '403 USD', lastStatus: 'ok' };
  const update = (value: unknown) => ({ ...previous, ...savedRelayUsage(value, '∞') });
  assert.deepEqual(update(null), previous);
  assert.deepEqual(update({ totalRequests: 7 }), previous);
  assert.deepEqual(update({ isValid: false }), { lastRemaining: '403 USD', lastStatus: 'bad' });
  assert.deepEqual(update({ balance: 0, unit: 'USD', isValid: true }), { lastRemaining: '0 USD', lastStatus: 'ok' });
  assert.equal(update({ quotaUnlimited: true }).lastRemaining, '∞');
});

test('a failed model lookup allows retry while the original balance request is still running', async t => {
  const app = fixture();
  t.after(app.unmount);
  app.run('sample');
  app.tick();
  app.modelCalls[0].reject(new Error('offline'));
  await settlePromises();
  const partial = app.flush();
  assert.ok(partial.queryingUsage && partial.modelsError);
  assert.equal(partial.retryAvailable, true);
  partial.refresh();
  assert.equal(app.flush().retryAvailable, false);
  app.tick();
  assert.equal(app.calls.length, 1);
  assert.equal(app.modelCalls.length, 2);
  app.modelCalls[1].resolve({ models: [{ id: 'new-model' }] });
  app.calls[0].usage.resolve({ remaining: 42 });
  await settlePromises();
  const next = app.flush();
  assert.equal(next.usage.remaining, 42);
  assert.equal(next.apiKeyFunModelCatalog[0], 'new-model');
  assert.deepEqual(app.saved, ['sample']);
});
