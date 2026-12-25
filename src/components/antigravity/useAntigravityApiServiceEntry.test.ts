import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

test('Antigravity service entry is local-only and no dialog survives SSH or LAN selection', async () => {
  let environment = 'local';
  let accessScope = 'localhost';
  let refresh!: () => Promise<void>;
  const harness = loadHookModule(new URL('./useAntigravityApiServiceEntry.ts', import.meta.url), {
    '../../services/codexLocalAccessService': { getCodexServiceOverview: async () => ({ accessScope }) },
    '../../utils/codexLocalAccessStateUpdates': {
      subscribeCodexLocalAccessStateUpdates: (callback: typeof refresh) => { refresh = callback; return () => {}; },
    },
    '../../stores/useRemoteEnvironmentStore': {
      LOCAL_ENVIRONMENT_ID: 'local',
      useRemoteEnvironmentStore: (select: (s: { activeEnvironmentId: string }) => unknown) => select({ activeEnvironmentId: environment }),
    },
  });
  let state = harness.render(() => harness.exports.useAntigravityApiServiceEntry());
  assert.equal(state.available, false);
  await settlePromises();
  state = harness.flush();
  assert.equal(state.available, true);
  assert.equal(state.open, false);
  state.show();
  state = harness.flush();
  assert.equal(state.open, true);
  environment = 'ssh-fixture';
  state = harness.flush();
  assert.equal(state.available, false);
  assert.equal(state.open, false);
  state.show();
  assert.equal(harness.flush().open, false);
  environment = 'local';
  state = harness.flush();
  assert.equal(state.available, false);
  await settlePromises();
  state = harness.flush();
  assert.equal(state.available, true);
  assert.equal(state.open, false);
  state.show();
  assert.equal(harness.flush().open, true);
  accessScope = 'lan';
  await refresh();
  assert.equal(harness.flush().available, false);
  accessScope = 'localhost';
  await refresh();
  assert.equal(harness.flush().open, false);
  assert.equal(harness.flush().available, true);
});

test('opening a LAN pool never exposes the local key action, even during a delayed read', async () => {
  let complete!: (scope: { accessScope: string }) => void;
  let refresh!: () => Promise<void>;
  const harness = loadHookModule(new URL('./useAntigravityApiServiceEntry.ts', import.meta.url), {
    '../../services/codexLocalAccessService': {
      getCodexServiceOverview: () => new Promise((resolve) => { complete = resolve; }),
    },
    '../../utils/codexLocalAccessStateUpdates': {
      subscribeCodexLocalAccessStateUpdates: (callback: typeof refresh) => { refresh = callback; return () => {}; },
    },
    '../../stores/useRemoteEnvironmentStore': {
      LOCAL_ENVIRONMENT_ID: 'local',
      useRemoteEnvironmentStore: () => 'local',
    },
  });
  const state = harness.render(() => harness.exports.useAntigravityApiServiceEntry());
  assert.equal(state.available, false);
  const stale = complete;
  const newer = refresh();
  complete({ accessScope: 'lan' });
  await newer;
  assert.equal(harness.flush().available, false);
  stale({ accessScope: 'localhost' });
  await settlePromises();
  assert.equal(harness.flush().available, false);
  harness.unmount();
});
