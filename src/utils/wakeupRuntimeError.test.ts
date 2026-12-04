import assert from 'node:assert/strict';
import test from 'node:test';
import { formatWakeupRuntimeError } from './wakeupRuntimeError';

test('ACP probe timeout has a different hint from a missing CLI or a timed-out wakeup', () => {
  const translate = (key: string) => key;

  assert.equal(formatWakeupRuntimeError('WAKEUP_ACP_PROBE_TIMEOUT', translate), 'wakeup.errorUi.acpProbeTimeout');
  assert.equal(formatWakeupRuntimeError('WAKEUP_ACP_CLI_UNAVAILABLE', translate), 'wakeup.errorUi.acpCliUnavailable');
  assert.equal(formatWakeupRuntimeError('WAKEUP_ACP_TIMEOUT', translate), 'wakeup.errorUi.acpTimeout');
});
