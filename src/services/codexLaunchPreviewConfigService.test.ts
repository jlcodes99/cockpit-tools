import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexQuickConfig } from '../types/codex';
import { createCodexLaunchPreviewConfigService } from './codexLaunchPreviewConfigService';

test('concurrent launch previews isolate account and API service results for one profile', async () => {
  const calls: (string | null | undefined)[] = [];
  const service = createCodexLaunchPreviewConfigService({
    loader: async (_, api, id) => {
      calls.push(id);
      return {
        experimental_model_catalog_source: 'instance',
        preview_account_catalog_modes: api ? undefined : id === 'vendor' ? ['default'] : [],
      } as CodexQuickConfig;
    },
  });
  const load = service.loadCodexLaunchPreviewConfig;
  const a = load('profile', false, 'vendor');
  assert.equal(load('profile', false, 'vendor'), a);
  const b = load('profile', false, 'oauth');
  const c = load('profile', true);
  const [vendor, oauth, pool] = await Promise.all([a, b, c]);
  assert.deepEqual(calls, ['vendor', 'oauth', undefined]);
  assert.deepEqual(vendor.preview_account_catalog_modes, ['default']);
  assert.deepEqual(oauth.preview_account_catalog_modes, []);
  assert.equal(pool.preview_account_catalog_modes, undefined);
  const cached = service.getCachedCodexLaunchPreviewConfig;
  assert.equal(cached('profile', false, 'vendor'), vendor);
  assert.equal(cached('profile', false, 'oauth'), oauth);
  assert.equal(cached('profile', true), pool);
  service.rememberCodexLaunchPreviewConfig('profile', oauth, false, 'oauth');
  assert.equal(cached('profile', false, 'vendor'), null);
  assert.equal(cached('profile', true), null);
});

test('late reads cannot repopulate stale snapshots after a save on the same profile', async () => {
  let finish!: (value: CodexQuickConfig) => void;
  const service = createCodexLaunchPreviewConfigService({
    loader: () => new Promise((resolve) => { finish = resolve; }),
  });
  const stale = service.loadCodexLaunchPreviewConfig('profile', false, 'old');
  await Promise.resolve();
  const changed = assert.rejects(stale, /CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED/);
  service.rememberCodexLaunchPreviewConfig('profile', {} as CodexQuickConfig, false, 'new');
  finish({} as CodexQuickConfig);
  await changed;
  assert.equal(service.getCachedCodexLaunchPreviewConfig('profile', false, 'old'), null);
  const quickSave = service.loadCodexLaunchPreviewConfig('profile', false, 'other');
  const invalidated = assert.rejects(quickSave, /CODEX_LAUNCH_PREVIEW_CONFIG_CHANGED/);
  service.invalidatePreviewCache('profile');
  await invalidated;
  assert.equal(service.getCachedCodexLaunchPreviewConfig('profile', false, 'new'), null);
});
