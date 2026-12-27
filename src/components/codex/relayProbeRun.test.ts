import test from 'node:test';
import assert from 'node:assert/strict';
import type { CodexAccount } from '../../types/codex';
import type { CodexModelProviderChatTestRecord as Record } from '../../services/codexModelProviderService';
import { canProbeRelay, relayProbeTarget, relayProbeBinding, relayResult, probeRelaySelection } from './relayProbeRun';

const a = {
  id: 'a', email: 'fixture@example.org', auth_mode: 'apikey', openai_api_key: 'fixture-secret',
  api_base_url: 'https://relay.invalid/v1', api_wire_api: 'anthropic', api_auth_scheme: 'x-api-key',
  api_startup_model: 'configured', api_model_catalog: ['model-a', 'model-b'],
} as CodexAccount;
const b = { ...a, id: 'b', api_startup_model: undefined };
const record = { timestamp: 2000, success: true, modelId: 'model-a', durationMs: 201 } as Record;
const base = () => ({
  accounts: [a, b], current: (id: string) => id === a.id ? a : b,
  progress: () => {}, report: () => {}, signal: new AbortController().signal, model: '',
});

test('relay probe uses the configured protocol and excludes unrelated or missing credentials', () => {
  assert.ok(canProbeRelay(a));
  for (const change of [{ auth_mode: 'oauth' }, { api_provider_id: 'cockpit_chatgpt_plan' }, { openai_api_key: ' ' }, { api_base_url: '' }]) {
    assert.equal(canProbeRelay({ ...a, ...change }), false);
  }
  assert.deepEqual(relayProbeTarget(a), {
    providerId: 'relay-probe', providerName: 'API', baseUrl: a.api_base_url,
    apiKey: a.openai_api_key, authScheme: 'x-api-key', wireApi: 'anthropic', modelCatalog: a.api_model_catalog,
  });
});

test('status is specific to connection and model, without response, URL or echoed credentials', () => {
  for (const change of [{ api_wire_api: 'responses' as const }, { api_base_url: 'https://other.invalid' },
    { openai_api_key: 'other' }, { api_model_catalog: ['other'] }, { api_auth_scheme: 'bearer' as const }]) {
    assert.notEqual(relayProbeBinding(a), relayProbeBinding({ ...a, ...change }));
  }
  const status = relayResult(a, { ...record, success: false, modelId: 'echo fixture-secret', reply: a.email,
    error: 'Request failed (401): fixture-secret https://relay.invalid' }, '');
  assert.equal(status?.success, false);
  assert.equal(status?.httpStatus, '401');
  assert.doesNotMatch(JSON.stringify(status), /fixture|invalid|example/);
  assert.equal(relayResult(a, { ...record, error: 'MODEL_PROVIDER_CHAT_TEST_CANCELLED' }, ''), null);
});

test('batch sends once per selected key and uses either its startup model or a shared override', async () => {
  for (const override of ['', 'custom']) {
    const calls: string[] = [];
    const results: string[] = [];
    const outcome = await probeRelaySelection({ ...base(), accounts: [a, a, b], model: override,
      probe: async (_, model) => { calls.push(model); return { ...record, success: calls.length > 1 }; },
      report: (id, status) => results.push(id + '/' + status.success),
    });
    assert.equal(outcome.incomplete, false);
    assert.deepEqual(calls, [override || 'configured', override]);
    assert.deepEqual(results, ['a/false', 'b/true']);
  }
});

test('edited credentials discard late replies and skip queued requests. Cancellation never records a failure', async () => {
  for (const cancel of [false, true]) {
    const controller = new AbortController();
    let changed = false;
    let calls = 0;
    const outcome = await probeRelaySelection({ ...base(), signal: controller.signal,
      current: id => changed ? { ...a, id, openai_api_key: 'new' } : base().current(id),
      probe: async () => { calls++; changed = true; if (cancel) controller.abort(); return record; },
      report: () => assert.fail('stale response'),
    });
    assert.equal(outcome.incomplete, !cancel);
    assert.equal(calls, 1);
  }
});

test('a failed command cannot paint an untested model red or discard other selected probes', async () => {
  const completed: string[] = [];
  const result = await probeRelaySelection({ ...base(),
    probe: async (_, model) => { if (model === 'configured') throw Error('transport'); return record; },
    report: id => completed.push(id),
  });
  assert.equal(result.incomplete, true);
  assert.deepEqual(completed, ['b']);
});
