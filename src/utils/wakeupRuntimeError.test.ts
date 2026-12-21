import assert from 'node:assert/strict';
import test from 'node:test';
import { formatWakeupRuntimeError, getWakeupErrorDisplayText, parseWakeupStructuredError } from './wakeupRuntimeError';

test('ACP probe timeout has a different hint from a missing CLI or a timed-out wakeup', () => {
  const translate = (key: string) => key;

  assert.equal(formatWakeupRuntimeError('WAKEUP_ACP_PROBE_TIMEOUT', translate), 'wakeup.errorUi.acpProbeTimeout');
  assert.equal(formatWakeupRuntimeError('WAKEUP_ACP_CLI_UNAVAILABLE', translate), 'wakeup.errorUi.acpCliUnavailable');
  assert.equal(formatWakeupRuntimeError('WAKEUP_ACP_TIMEOUT', translate), 'wakeup.errorUi.acpTimeout');
});

test('wake-up actions are available separately and never printed as part of the error body', () => {
  const appealUrl = 'https://support.google.com/appeal?id=123';
  const raw = 'AG_WAKEUP_ERROR_JSON:' + JSON.stringify({ kind: 'tos_violation', message: 'Account blocked.', appealUrl });
  assert.equal(getWakeupErrorDisplayText(raw), 'Account blocked.');
  assert.equal(parseWakeupStructuredError(raw)?.appealUrl, appealUrl);
  assert.equal(getWakeupErrorDisplayText('AG_WAKEUP_ERROR_JSON:' + JSON.stringify({ appealUrl })), '');
});
