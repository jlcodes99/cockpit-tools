import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import * as status from '../../utils/codexLocalAccessStatus';
import type { CodexServiceOverview } from '../../services/codexLocalAccessService';

test('service tiles coalesce updates, discard stale counts and distinguish errors from an empty pool', async () => {
  const requests: ReturnType<typeof deferred<CodexServiceOverview>>[] = [];
  const window = new EventTarget();
  let updated: (() => void) | undefined;
  const page = loadHookModule(new URL('./CodexServiceStat.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../services/codexLocalAccessService': {
      getCodexServiceOverview: () => {
        const request = deferred<CodexServiceOverview>();
        requests.push(request);
        return request.promise;
      },
    },
    '../../utils/codexLocalAccessStatus': status,
    '../../utils/tauriEventListener': {
      subscribeTauriEvent: (event: string, callback: () => void) => {
        assert.equal(event, 'codex-local-access-state-updated');
        updated = callback;
        return () => { updated = undefined; };
      },
    },
  }, { window, console: { warn() {} } });
  const first = page.render(() => page.exports.CodexServiceStat());
  assert.equal(first.props.children, 'common.loading');
  assert.equal(requests.length, 1);
  updated?.();
  window.dispatchEvent(new Event('codex-local-access-state-updated'));
  assert.equal(requests.length, 1);
  requests[0].resolve({ accessScope: "localhost", configured: true, enabled: true, running: true, memberCount: 8 });
  await settlePromises();
  assert.equal(requests.length, 2);
  assert.equal(page.flush().props.children, 'common.loading');
  requests[1].resolve({ accessScope: "localhost", configured: true, enabled: true, running: true, memberCount: 4 });
  await settlePromises();
  assert.equal(page.flush().props.title, 'codex.localAccess.statusRunning · dashboard.serviceMembers 4');
  updated?.();
  requests[2].reject(new Error('unavailable'));
  await settlePromises();
  assert.equal(page.flush().props.children, 'common.unknown');
  window.dispatchEvent(new Event('focus'));
  requests[3].resolve({ accessScope: "localhost", configured: true, enabled: false, running: true, memberCount: 0 });
  await settlePromises();
  assert.equal(page.flush().props.title, 'codex.localAccess.statusDisabled · dashboard.serviceMembers 0');
  page.unmount();
  window.dispatchEvent(new Event('focus'));
  assert.equal(requests.length, 4);
  assert.equal(updated, undefined);
});
