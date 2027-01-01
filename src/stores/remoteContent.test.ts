import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred } from '../../tests/helpers/reactHookHarness';
import { useRemoteConfigStore as config } from './useRemoteConfigStore';
import { useSponsorStore as sponsors } from './useSponsorStore';
import { useTopRightAdStore as notices } from './useTopRightAdStore';

test.beforeEach(() => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  config.setState(config.getInitialState());
  sponsors.setState(sponsors.getInitialState());
  notices.setState(notices.getInitialState());
});
test.afterEach(() => {
  clearMocks();
  Reflect.deleteProperty(globalThis, 'localStorage');
  Reflect.deleteProperty(globalThis, 'window');
});

test('a temporary feed failure keeps the current route, but an explicit removal takes effect', async () => {
  const stale = deferred<unknown>();
  const module = { sponsorModule: { enabled: true, entryVisible: true, sponsors: [] } };
  let reads = 0;
  mockIPC(command => {
    if (command === 'announcement_force_refresh_sponsor_module') return module;
    if (command === 'announcement_sync_sponsor_routes') return { changed: false };
    if (command === 'announcement_get_sponsor_module') {
      if (++reads === 1) return stale.promise;
      if (reads === 2) throw Error('temporarily unavailable');
      return { sponsorModule: null };
    }
    throw Error(command);
  });
  const old = sponsors.getState().fetchState();
  await sponsors.getState().fetchState(true);
  stale.resolve({ sponsorModule: null });
  await old;
  assert.deepEqual(sponsors.getState().state, module);
  assert.deepEqual(await sponsors.getState().fetchState(), module);
  assert.deepEqual(sponsors.getState().state, module);
  await sponsors.getState().fetchState();
  assert.equal(sponsors.getState().state.sponsorModule, null);
});

test('an older language response cannot replace a newer banner or its saved copy', async () => {
  const stale = deferred<unknown>();
  let saved = '';
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    setItem: (_key: string, value: string) => { saved = value; },
  } });
  mockIPC(command => command === 'announcement_get_top_right_ad'
    ? stale.promise : { ads: [{ id: 'new' }] });
  const old = notices.getState().fetchState();
  await notices.getState().forceRefreshState();
  stale.resolve({ ads: [{ id: 'old' }] });
  await old;
  assert.equal(notices.getState().state.ad?.id, 'new');
  assert.equal(JSON.parse(saved).state.ad.id, 'new');
});

test('a stale cached config cannot replace a forced refresh and errors return the last usable interval', async () => {
  const delayed = deferred<unknown>();
  const started = deferred<void>();
  let reads = 0;
  mockIPC(command => {
    if (command === 'remote_config_cached_routes') return null;
    if (command === 'remote_config_force_refresh') return { hiddenPlatformIds: ['kiro'], refreshIntervalMs: 90000 };
    if (command === 'remote_config_get_state' && ++reads === 1) {
      started.resolve();
      return delayed.promise;
    }
    throw Error('offline');
  });
  const old = config.getState().fetchState();
  await started.promise;
  await config.getState().fetchState(true);
  delayed.resolve({ hiddenPlatformIds: [] });
  await old;
  assert.deepEqual(config.getState().hiddenPlatformIds, ['kiro']);
  const result = await config.getState().fetchState();
  assert.equal(result.refreshIntervalMs, 90000);
  assert.match(config.getState().lastError ?? '', /offline/);
});

test('concurrent update checks join the forced config read instead of superseding it', async () => {
  let requests = 0;
  mockIPC(command => {
    if (command === 'remote_config_cached_routes') return null;
    requests++;
    assert.equal(command, 'remote_config_force_refresh');
    return { version: 'current' };
  });
  const one = config.getState().fetchState(true);
  const two = config.getState().fetchState(false);
  const three = config.getState().fetchState(true);
  for (const result of await Promise.all([one, two, three])) assert.equal(result.version, 'current');
  assert.equal(requests, 1);
});
