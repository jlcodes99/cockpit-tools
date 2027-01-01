import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { CodexServiceOverview } from '../../services/codexLocalAccessService';
import type { WorkspaceCodexService } from './useWorkspaceCodexService';

const running: CodexServiceOverview = {
  accessScope: 'localhost', configured: true, enabled: true, running: true, memberCount: 3,
};

function workspace() {
  const bindings: ReturnType<typeof deferred<boolean>>[] = [];
  const snapshots: ReturnType<typeof deferred<CodexServiceOverview>>[] = [];
  const onLeave = test.mock.fn(() => {});
  const window = new EventTarget();
  let update: (() => void) | undefined;
  let change: ((event: { payload: { platformId: string } }) => void) | undefined;
  const hook = loadHookModule(new URL('./useWorkspaceCodexService.ts', import.meta.url), {
    '../../services/codexLocalAccessService': {
      isCodexApiServiceCurrent() {
        const result = deferred<boolean>();
        bindings.push(result);
        return result.promise;
      },
      getCodexServiceOverview() {
        const result = deferred<CodexServiceOverview>();
        snapshots.push(result);
        return result.promise;
      },
    },
    '../../utils/accountSyncEvents': { CURRENT_ACCOUNT_CHANGED_EVENT: 'accounts:current-changed' },
    '../../utils/tauriEventListener': {
      subscribeTauriEvent: (event: string, listener: typeof change) => {
        assert.equal(event, 'accounts:current-changed');
        change = listener;
        return () => { change = undefined; };
      },
    },
    '../../utils/codexLocalAccessStateUpdates': {
      subscribeCodexLocalAccessStateUpdates: (listener: typeof update) => {
        update = listener;
        return () => { update = undefined; };
      },
    },
  }, { window, console: { warn() {} } });
  return {
    bindings, snapshots, window, onLeave,
    render: (local: boolean) => hook.render(() => hook.exports.useWorkspaceCodexService(local, onLeave)),
    read: (): WorkspaceCodexService => hook.flush(),
    switchAccount: (platformId: string) => change?.({ payload: { platformId } }),
    updated: () => update?.(), unmount: hook.unmount,
  };
}

test('only the local default binding selects the service, and switching discards a late runtime snapshot', async t => {
  const page = workspace();
  t.after(page.unmount);
  assert.equal(page.render(false), undefined);
  assert.equal(page.bindings.length, 0);
  assert.equal(page.render(true).current, undefined);
  page.bindings[0].resolve(true);
  await settlePromises();
  assert.equal(page.read().current, true);
  assert.equal(page.read().overview, undefined);
  page.switchAccount('codex');
  page.updated();
  page.window.dispatchEvent(new Event('focus'));
  assert.equal(page.bindings.length, 1);
  page.snapshots[0].resolve(running);
  await settlePromises();
  assert.equal(page.read().overview, undefined);
  assert.equal(page.bindings.length, 2);
  page.bindings[1].resolve(false);
  await settlePromises();
  assert.equal(page.read().current, false);
  assert.equal(page.snapshots.length, 1);
  assert.equal(page.onLeave.mock.callCount(), 1);
  page.switchAccount('claude_manager');
  assert.equal(page.bindings.length, 2);
  page.window.dispatchEvent(new Event('config-updated'));
  assert.equal(page.render(false), undefined);
  page.bindings[2].resolve(true);
  await settlePromises();
  page.updated();
  page.switchAccount('codex');
  page.window.dispatchEvent(new Event('focus'));
  assert.equal(page.bindings.length, 3);
  assert.equal(page.snapshots.length, 1);
});

test('failed binding and runtime reads are distinguishable, retryable, and never fabricate an empty pool', async t => {
  const page = workspace();
  t.after(page.unmount);
  page.render(true);
  page.bindings[0].reject(new Error('registry unavailable'));
  await settlePromises();
  assert.equal(page.read().current, undefined);
  assert.equal(page.read().failed, true);
  page.read().retry();
  page.bindings[1].resolve(true);
  await settlePromises();
  page.snapshots[0].reject(new Error('gateway unavailable'));
  await settlePromises();
  assert.equal(page.read().current, true);
  assert.equal(page.read().failed, true);
  assert.equal(page.read().overview, undefined);
  page.read().retry();
  page.bindings[2].resolve(true);
  await settlePromises();
  page.snapshots[1].resolve(running);
  await settlePromises();
  assert.ok(!page.read().failed);
  assert.equal(page.read().overview?.memberCount, 3);
  page.updated();
  page.bindings[3].resolve(true);
  await settlePromises();
  page.snapshots[2].resolve({ ...running, running: false, memberCount: 0 });
  await settlePromises();
  assert.equal(page.read().current, true);
  assert.equal(page.read().overview?.running, false);
  assert.equal(page.read().overview?.memberCount, 0);
});
