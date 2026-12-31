import test from 'node:test';
import assert from 'node:assert/strict';
import type { CodexTokenBreakdown } from '../types/codexLocalAccess';
import { accountQueueTimeout, requestUsageStatus, requestDiagnosticErrorSource, requestDiagnosticPhaseKey } from './codexRequestDiagnostics';
import type { CodexLocalAccessRequestDetail } from '../types/codexLocalAccess';

test('unsent upload preparation stays a local gateway stage', () => {
  assert.equal(requestDiagnosticErrorSource({ failurePhase: 'preparation' } as CodexLocalAccessRequestDetail), 'gateway');
  assert.equal(requestDiagnosticPhaseKey('preparation'), 'codex.requestDiagnostics.phases.preparation');
});

test('request usage distinguishes a tool handoff, missing usage and a confirmed zero', () => {
  const event = { accountId: 'antigravity-oauth:example', inputTokens: 0, outputTokens: 0, totalTokens: 0 };
  const details = (quality: string, tool_handoff?: boolean) => ({ ...event,
    tokenBreakdown: { quality, acp: { tool_handoff } } as CodexTokenBreakdown,
  });
  assert.equal(requestUsageStatus(event), 'common.unknown');
  assert.equal(requestUsageStatus(details('unknown', true)), 'codex.apiService.logs.turnAccounting');
  assert.equal(requestUsageStatus(details('unknown')), 'common.unknown');
  assert.equal(requestUsageStatus(details('complete')), null);
  assert.equal(requestUsageStatus({ ...event, totalTokens: 1 }), null);
  assert.equal(requestUsageStatus({ ...event, accountId: 'standard-oauth' }), null);
});

test('only a confirmed local queue timeout reports an unsent request and its recorded limits', () => {
  const event = { success: false, httpStatus: 429, errorCategory: 'account_busy', errorMessage: 'Account concurrency wait timed out' };
  const detail = { failurePhase: 'routing', attempts: [], truncated: false };
  const message = (policy: string) =>
    `Local account concurrency wait timed out (wait_ms=120000, ${policy}). This routing attempt was not sent upstream.`;
  assert.deepEqual(accountQueueTimeout(event, detail), {});
  for (const source of ['global', 'override']) {
    assert.deepEqual(accountQueueTimeout({ ...event, errorMessage: message(`limit=2, source=${source}`) }, detail),
      { seconds: 120, limit: 2, inherited: source === 'global' });
  }
  assert.deepEqual(accountQueueTimeout({ ...event, errorMessage: message('candidates=2') }, detail), { seconds: 120 });
  assert.equal(accountQueueTimeout(event, null), null);
  assert.equal(accountQueueTimeout(event, { ...detail, failurePhase: 'upstream' }), null);
  assert.equal(accountQueueTimeout(event, { ...detail, truncated: true }), null);
  assert.equal(accountQueueTimeout(event, { ...detail, attempts: Array(1) }), null);
  assert.equal(accountQueueTimeout({ ...event, errorCategory: 'quota_reserved' }, detail), null);
  assert.equal(accountQueueTimeout({ ...event, errorMessage: 'Account concurrency wait queue is full' }, detail), null);
});
