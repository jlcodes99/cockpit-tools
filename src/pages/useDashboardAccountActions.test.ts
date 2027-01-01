import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import type { useDashboardAccountActions } from './useDashboardAccountActions';

test('dashboard actions deduplicate double clicks, report failures, and isolate matching ids across platforms', async () => {
  const hook = loadHookModule(new URL('./useDashboardAccountActions.ts', import.meta.url), {});
  const useActions: typeof useDashboardAccountActions = hook.exports.useDashboardAccountActions;
  const first = deferred<void>();
  const calls: string[] = [];
  const errors: string[] = [];
  const view = () => {
    const actions = useActions(() => {}, (action, platform, id, error) => {
      errors.push([action, platform, id, error].join(' '));
    });
    return {
      codex: actions('codex', 'same', async id => { calls.push(id); await first.promise; }),
      kiro: actions('kiro', 'same', async () => { calls.push('kiro'); },
        async () => { throw new Error('offline'); }),
    };
  };
  const initial: ReturnType<typeof view> = hook.render(view);
  const switching = initial.codex.onSwitch();
  await initial.codex.onSwitch();
  assert.ok(hook.flush().codex.isSwitching);
  assert.equal(hook.flush().kiro.isSwitching, false);
  await initial.kiro.onSwitch();
  await initial.kiro.onRefresh!();
  assert.deepEqual(calls, ['same', 'kiro']);
  assert.equal(hook.flush().kiro.isRefreshing, false);
  first.reject(new Error('not available'));
  await switching;
  assert.equal(hook.flush().codex.isSwitching, false);
  assert.deepEqual(errors, ['refresh kiro same Error: offline', 'switch codex same Error: not available']);
});
