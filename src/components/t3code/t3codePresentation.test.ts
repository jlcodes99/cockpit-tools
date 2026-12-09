import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import type { T3CodeProviderInstanceView, T3CodeProviderRuntimeView } from '../../types/t3code';
import { resolveProviderRowStatus } from './t3codePresentation';

const t = ((key: string) => key) as TFunction;
const provider: T3CodeProviderInstanceView = {
  instanceId: 'antigravity',
  driver: 'antigravity',
  displayName: 'Antigravity',
  enabled: true,
  isBuiltinDefault: true,
  boundAccountId: 'account',
  boundAccountEmail: 'account@example.test',
  boundIsApiService: false,
  bindingAppliedLive: true,
  windows: [],
};

test('an interrupted model refresh settles into a retryable failure', () => {
  const pending = resolveProviderRowStatus({ ...provider, modelRefreshPending: true }, undefined, true, t);
  assert.equal(pending.tone, 'pending');
  const failed = resolveProviderRowStatus({
    ...provider,
    modelRefreshError: 'Model refresh was interrupted',
  }, undefined, true, t);
  assert.equal(failed.tone, 'warning');
  assert.equal(failed.title, 'Model refresh was interrupted');
  assert.equal(failed.canRetryModels, true);
  assert.equal(failed.needsRestart, false);
});

test('an unverified model list is distinct from a confirmed pending restart', () => {
  const staged: T3CodeProviderRuntimeView = {
    instanceId: provider.instanceId, source: 'staged', modelCount: 3, matchesGateway: false,
  };
  const unverified = resolveProviderRowStatus(provider, staged, true, t);
  assert.equal(unverified.text, 't3code.providerWorkspace.modelsUnverified');
  assert.equal(unverified.canRetryModels, true);
  assert.equal(unverified.needsRestart, false);
  const pendingDefault = resolveProviderRowStatus({
    ...provider,
    pendingDefault: { state: 'restartRequired' },
  }, staged, true, t);
  assert.equal(pendingDefault.needsRestart, true);
});

test('a verified model list and a confirmed authentication failure keep their own statuses', () => {
  const runtime: T3CodeProviderRuntimeView = {
    instanceId: provider.instanceId,
    accountEmail: provider.boundAccountEmail,
    authStatus: 'authenticated',
    availability: 'available',
    modelCount: 2,
    matchesGateway: false,
  };
  assert.equal(resolveProviderRowStatus(provider, runtime, true, t).tone, 'ready');
  const auth = resolveProviderRowStatus(provider, { ...runtime, authStatus: 'unauthenticated' }, true, t);
  assert.equal(auth.text, 't3code.providerWorkspace.authRequired');
  assert.equal(auth.canRetryModels, undefined);
});
