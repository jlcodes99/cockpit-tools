import assert from 'node:assert/strict';
import test from 'node:test';
import { getCodexModelContextTemplate } from './codexModelContext';

test('official models without a compact limit use 90% of the default window, not the maximum', () => {
  assert.deepEqual(getCodexModelContextTemplate('gpt-6.3-astra'), {
    context_window: 272000, max_context_window: 872000, auto_compact_token_limit: 244800,
  });
  assert.equal(getCodexModelContextTemplate('gpt-6.2-sol')?.auto_compact_token_limit, 450000);
  assert.equal(getCodexModelContextTemplate('unknown-model'), undefined);
});
