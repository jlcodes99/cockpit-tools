import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { getLocalCodexProxyErrorCode } from './codexProxyRuntimeError';
import {
  captureCodexAccountRefreshBaseline,
  getCodexAccountRefreshFeedback,
  pruneStaleCodexRefreshStates,
  type CodexAccountRefreshState,
  type CodexRefreshReconcileAccount,
} from './codexQuotaRefreshFeedback';

const mockT = ((key: string, options?: Record<string, unknown>) => {
  if (key === 'common.shared.refreshFailed') return `刷新失败：${String(options?.error ?? '')}`;
  if (key === 'common.shared.refreshSuccess') return '刷新成功';
  return key;
}) as unknown as TFunction;

function makeAccount(
  overrides: Partial<CodexRefreshReconcileAccount> = {},
): CodexRefreshReconcileAccount {
  return {
    id: 'codex_acc_1',
    usage_updated_at: 1_797_917_000,
    token_generation: 3,
    token_updated_at: 1_797_916_900,
    quota_error: undefined,
    ...overrides,
  };
}

test('clears stale manual refresh error after re-login or temp-login updates credentials', () => {
  const failedAccount = makeAccount({
    quota_error: {
      code: 'token_expired',
      message: 'API 返回错误 401 Unauthorized [error_code:token_expired]',
      timestamp: 1_797_917_224,
    },
  });
  const states = new Map<string, CodexAccountRefreshState>([
    [
      failedAccount.id,
      {
        text: '刷新失败：API 返回错误 401 Unauthorized [error_code:token_expired]',
        tone: 'error',
        baseline: captureCodexAccountRefreshBaseline(failedAccount),
      },
    ],
  ]);

  assert.equal(pruneStaleCodexRefreshStates(states, [failedAccount]), states);

  const reloggedAccount = makeAccount({
    token_generation: 4,
    token_updated_at: 1_797_917_313,
    quota_error: failedAccount.quota_error,
  });
  const prunedAfterRelogin = pruneStaleCodexRefreshStates(states, [reloggedAccount]);
  assert.equal(prunedAfterRelogin.has(failedAccount.id), false);
});

test('clears stale manual refresh error after background quota sync succeeds', () => {
  const failedAccount = makeAccount({
    quota_error: {
      code: 'token_expired',
      message: 'API 返回错误 401 Unauthorized [error_code:token_expired]',
      timestamp: 1_797_917_224,
    },
  });
  const states = new Map<string, CodexAccountRefreshState>([
    [
      failedAccount.id,
      {
        text: '刷新失败：API 返回错误 401 Unauthorized [error_code:token_expired]',
        tone: 'error',
        baseline: captureCodexAccountRefreshBaseline(failedAccount),
      },
    ],
  ]);

  const syncedAccount = makeAccount({
    usage_updated_at: 1_797_917_317,
    quota_error: undefined,
  });
  const pruned = pruneStaleCodexRefreshStates(states, [syncedAccount]);
  assert.equal(pruned.has(failedAccount.id), false);
});

test('preserves local proxy refresh error until a newer quota refresh succeeds', () => {
  const account = makeAccount({ quota_error: undefined });
  const states = new Map<string, CodexAccountRefreshState>([
    [
      account.id,
      {
        text: '刷新失败：代理运行时繁忙',
        tone: 'error',
        baseline: captureCodexAccountRefreshBaseline(account),
      },
    ],
  ]);

  assert.equal(pruneStaleCodexRefreshStates(states, [account]), states);

  const failedAgain = makeAccount({
    quota_error: { message: 'API 返回错误 500 Internal Server Error', timestamp: 1_797_917_320 },
  });
  assert.equal(pruneStaleCodexRefreshStates(states, [failedAgain]), states);

  const succeededLater = makeAccount({
    usage_updated_at: 1_797_917_350,
    quota_error: undefined,
  });
  const pruned = pruneStaleCodexRefreshStates(states, [succeededLater]);
  assert.equal(pruned.has(account.id), false);
});

test('clears stale API key usage refresh error only after a newer successful usage update', () => {
  const account = makeAccount({ id: 'codex_apikey_1' });
  const states = new Map<string, CodexAccountRefreshState>([
    [
      account.id,
      {
        text: '刷新失败：timeout',
        tone: 'error',
        baseline: captureCodexAccountRefreshBaseline(account, { updatedAt: 1000 }),
      },
    ],
  ]);

  assert.equal(
    pruneStaleCodexRefreshStates(states, [account], {
      [account.id]: { loading: false, error: 'timeout', updatedAt: 2000 },
    }),
    states,
  );
  assert.equal(
    pruneStaleCodexRefreshStates(states, [account], {
      [account.id]: { loading: false, unavailable: true, updatedAt: 2100 },
    }),
    states,
  );
  assert.equal(
    pruneStaleCodexRefreshStates(states, [account], {
      [account.id]: { loading: false, summary: { mode: 'new_api' }, updatedAt: 1000 },
    }),
    states,
  );

  const pruned = pruneStaleCodexRefreshStates(states, [account], {
    [account.id]: { loading: false, summary: { mode: 'new_api' }, updatedAt: 3000 },
  });
  assert.equal(pruned.has(account.id), false);
});

test('keeps pending entries and removes feedback for deleted accounts', () => {
  const active = makeAccount({ id: 'active' });
  const deleted = makeAccount({ id: 'deleted' });
  const states = new Map<string, CodexAccountRefreshState>([
    [active.id, 'pending'],
    [
      deleted.id,
      {
        text: '刷新失败：401',
        tone: 'error',
        baseline: captureCodexAccountRefreshBaseline(deleted),
      },
    ],
  ]);

  const pruned = pruneStaleCodexRefreshStates(states, [active]);
  assert.equal(pruned.get(active.id), 'pending');
  assert.equal(pruned.has(deleted.id), false);
});

test('recognizes local proxy error codes after 401 refresh failure prefix', async () => {
  assert.equal(
    getLocalCodexProxyErrorCode('配额接口返回 401，刷新 Token 失败: PROXY_RUNTIME_BUSY'),
    'PROXY_RUNTIME_BUSY',
  );
  const feedback = await getCodexAccountRefreshFeedback(
    async () => ({
      ok: false,
      error: new Error('配额接口返回 401，刷新 Token 失败: PROXY_RUNTIME_BUSY'),
    }),
    mockT,
  );
  assert.deepEqual(feedback, {
    text: '刷新失败：codex.proxy.runtimeBusy',
    tone: 'error',
  });
});
