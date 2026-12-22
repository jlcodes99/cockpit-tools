import test from 'node:test';
import assert from 'node:assert/strict';
import type { CodexTokenBreakdown } from '../types/codexLocalAccess';
import { requestUsageStatus } from './codexRequestDiagnostics';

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
