import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

test('Antigravity service entry is local-only and no dialog survives SSH selection', () => {
  let environment = 'local';
  const harness = loadHookModule(new URL('./useAntigravityApiServiceEntry.ts', import.meta.url), {
    '../../stores/useRemoteEnvironmentStore': {
      LOCAL_ENVIRONMENT_ID: 'local',
      useRemoteEnvironmentStore: (select: (s: { activeEnvironmentId: string }) => unknown) => select({ activeEnvironmentId: environment }),
    },
  });
  let state = harness.render(() => harness.exports.useAntigravityApiServiceEntry());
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
  assert.equal(state.available, true);
  assert.equal(state.open, false);
});
