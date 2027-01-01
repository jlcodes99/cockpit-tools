import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import type { WebdavBackupFileEntry, WebdavSyncSettings } from '../services/webdavSyncService';

const saved: WebdavSyncSettings = {
  enabled: true, url: 'https://backup.example.invalid', username: 'test', remote_dir: 'daily',
  has_password: true, retention_days: 15, last_download_at: null, last_download_file_name: null,
  last_upload_at: null, last_upload_file_name: null,
};
const row: WebdavBackupFileEntry = {
  file_name: 'backup.json', file_kind: 'json', size_bytes: 50, modified_at: null,
};

function list() {
  const requests: ReturnType<typeof deferred<WebdavBackupFileEntry[]>>[] = [];
  const h = loadHookModule(new URL('./useWebdavBackupList.ts', import.meta.url), {
    '../services/webdavSyncService': {
      listWebdavBackupFiles: () => {
        const request = deferred<WebdavBackupFileEntry[]>();
        requests.push(request);
        return request.promise;
      },
    },
  });
  h.render(() => h.exports.useWebdavBackupList());
  const state = () => h.flush() as ReturnType<typeof import('./useWebdavBackupList').useWebdavBackupList>;
  state().selectSource(saved);
  return { requests, state };
}

test('WebDAV keeps the current list on a failed refresh and accepts a real empty result', async () => {
  const { requests, state } = list();
  const read = state().refresh();
  assert.equal(state().refresh(), read);
  assert.equal(requests.length, 1);
  requests[0].resolve([row]);
  await read;
  const refresh = state().refresh();
  assert.equal(state().loading, true);
  assert.equal(state().files[0], row);
  requests[1].reject(Error('offline'));
  await refresh;
  assert.equal(state().loading, false);
  assert.match(String(state().error), /offline/);
  assert.equal(state().files[0], row);
  const retry = state().refresh();
  requests[2].resolve([]);
  await retry;
  assert.equal(state().files.length, 0);
  assert.equal(state().error, null);
});

test('a WebDAV request cannot expose the previous destination after a settings change', async () => {
  for (const change of [{ username: 'other' }, { url: 'https://other.example.invalid' }, { remote_dir: 'other' }, { has_password: false }]) {
    const { requests, state } = list();
    state().update(saved, () => [row]);
    state().selectSource({ ...saved, retention_days: 2 });
    assert.equal(state().files.length, 1);
    const old = state().refresh();
    state().selectSource({ ...saved, ...change });
    assert.equal(state().files.length, 0);
    const active = state().refresh();
    requests[0].resolve([row]);
    await old;
    assert.equal(state().loading, true);
    assert.equal(state().files.length, 0);
    requests[1].resolve([]);
    await active;
    state().update(saved, () => [row]);
    assert.equal(state().files.length, 0);
  }
});

test('a stale list cannot restore a successfully deleted archive after partial group deletion', async () => {
  const { requests, state } = list();
  const pair = [row, { ...row, file_name: 'backup.zip', file_kind: 'zip' as const }];
  state().update(saved, () => pair);
  const old = state().refresh();
  state().update(saved, files => files.filter(file => file.file_kind !== 'zip'));
  requests[0].resolve(pair);
  await old;
  assert.deepEqual(state().files, [row]);
  assert.equal(state().loading, false);
});
