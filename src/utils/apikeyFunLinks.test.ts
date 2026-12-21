import test from 'node:test';
import assert from 'node:assert/strict';
import {
  applyRelayRoutes, relayRoute, normalizeApiKeyFunProviderBaseUrl, APIKEY_FUN_REGISTER_URL,
  APIKEY_FUN_PROVIDER_BASE_URL,
} from './apikeyFunLinks';
import { APIKEY_FUN_FAMILIES, buildApiKeyFunClientPreview } from './apikeyFunClientConfigs';
import { isApiKeyFunUsageAccount } from './codexDeepSeekAccess';

test('relay migration preserves the selected line, protocol path and custom addresses', () => {
  for (const tld of ['fun', 'fan']) {
    for (const path of ['', '/v1']) {
      for (const [old, next] of [['api', 'ai'], ['slb', 'slb']]) {
        const migrated = normalizeApiKeyFunProviderBaseUrl(`https://${old}.apikey.${tld}${path}/`);
        assert.equal(migrated, `https://${next}.api.tm${path}`);
        assert.ok(isApiKeyFunUsageAccount({api_base_url: migrated}));
      }
    }
  }
  for (const raw of ['https://test.api.tm', 'https://ai.api.tm:9999', 'https://api.apikey.fan/custom',
    'https://slb.apikey.fan?region=xyz', 'https://apikey.fan', 'https://ai.api.tm.example.org']) {
    assert.equal(normalizeApiKeyFunProviderBaseUrl(raw), raw);
    assert.equal(relayRoute(raw), undefined);
  }
});

test('all client previews follow the selected route without changing the API key', () => {
  for (const family of APIKEY_FUN_FAMILIES) {
    for (const client of family.clients) {
      for (const endpoint of ['https://ai.api.tm', 'https://slb.api.tm']) {
        const preview = buildApiKeyFunClientPreview({
          family, client, endpoint, apiKey: 'fixture-token', model: family.fallbackModel, platform: 'windows',
        });
        const text = preview.blocks.map(b => b.text).join('\n');
        assert.ok(text.includes('fixture-token'));
        assert.ok(text.includes(endpoint));
        assert.ok(!text.includes(endpoint.includes('slb.') ? 'https://ai.api.tm' : 'https://slb.api.tm'));
        if (!client.startsWith('codex')) assert.ok(!text.includes(endpoint + '/v1'));
      }
    }
  }
});

test('verified route changes update templates, reject stale state and allow a higher revision rollback', () => {
  const global = ['https://ai.api.tm','https://api.apikey.fan','https://api.apikey.fun'];
  const mainland = ['https://slb.api.tm','https://slb.apikey.fan','https://slb.apikey.fun'];
  const next = {revision: 2, global: ['https://next.invalid', ...global], mainland};
  assert.equal(applyRelayRoutes(next),true);
  assert.equal(APIKEY_FUN_PROVIDER_BASE_URL,'https://next.invalid/v1');
  assert.equal(normalizeApiKeyFunProviderBaseUrl(global[0]),next.global[0]);
  assert.equal(APIKEY_FUN_REGISTER_URL,'https://apikey.fan/register?aff=cockpit');
  assert.equal(applyRelayRoutes({...next, revision: 1}),false);
  assert.equal(applyRelayRoutes({revision: 3, global: [...global,next.global[0]], mainland}),true);
  assert.equal(normalizeApiKeyFunProviderBaseUrl(next.global[0]),global[0]);
});
