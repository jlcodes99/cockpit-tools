import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';
import { restartableUpload, sshRefreshMessageKey, sshSyncClass, sshSyncSucceeded } from '../../src/utils/sshSyncStatus.ts';

const read = (path: string) => readFileSync(new URL('../../' + path, import.meta.url), 'utf8');
const warning = (reason: string) => ({ verified: true, error: 'ssh_connection_refresh_failed: ' + reason });

test('SSH no longer requests Desktop debugging or imports renderer code', () => {
  const modules = 'src-tauri/src/modules/';
  const injection = read(modules + 'codex_app_injection.rs');
  assert.doesNotMatch(injection, /ssh_reconnect|refresh_ssh_connection|ssh_server::has_auto_sync_targets/);
  for (const file of ['ssh_server.rs', 'ssh_server_daemon.rs', 'ssh_server_refresh.rs',
    'ssh_server_account.rs', 'ssh_server_api_service.rs']) {
    assert.doesNotMatch(read(modules + file),
      /codex_app_injection|ssh_server_desktop_state|ssh_server_identity|wait_for_desktop|remote_debugging_port|Runtime\.evaluate/i);
  }
});

test('only busy is a deferred retry, never a successful activation', () => {
  const status = warning('ssh_daemon_busy');
  assert.equal(sshRefreshMessageKey(status), 'daemonBusy');
  assert.equal(sshSyncClass(status), ' is-pending');
  assert.equal(sshSyncSucceeded(status), false);
  assert.equal(sshSyncClass(warning('ssh_daemon_busy_timeout')), ' is-fail');
  assert.equal(sshRefreshMessageKey(warning('ssh_daemon_busy_timeout')), 'daemonStillBusy');
});

test('failed uploads, verified uploads and unconfirmed activations remain distinct', () => {
  const failed = { verified: false, error: 'ssh_remote_write_failed' };
  assert.equal(sshRefreshMessageKey(failed), null);
  assert.equal(sshSyncClass(failed), ' is-fail');
  assert.equal(sshSyncClass({ verified: true, error: null }), ' is-ok');
  assert.equal(sshRefreshMessageKey(warning('account_mismatch')), 'accountUnconfirmed');
  assert.equal(sshRefreshMessageKey(warning('ssh_daemon_restart_timeout')), 'restartUnconfirmed');
  assert.equal(sshRefreshMessageKey(warning('bridge_failed')), 'connectionRefreshFailed');
});

test('interrupt is only offered for a busy upload and is bound to its hash', () => {
  const upload = { ...warning('ssh_daemon_busy'), bundle_hash: 'upload', account_id: 'a',
    account_email: 'a@example.invalid', token_generation: 0, synced_at: 123 };
  assert.equal(restartableUpload(upload), 'upload');
  assert.equal(restartableUpload({ ...upload, verified: false }), undefined);
  assert.equal(restartableUpload({ ...upload, ...warning('ssh_daemon_restart_unconfirmed') }), undefined);
  assert.equal(restartableUpload({ ...upload, error: null }), undefined);
});

test('all refresh outcomes have localized explanations', () => {
  for (const file of readdirSync(new URL('../../src/locales/', import.meta.url))) {
    if (!file.endsWith('.json')) continue;
    const language = file.slice(0, -5);
    const strings = JSON.parse(read('src/locales/' + language + '.json')).codex.ssh;
    assert.ok(strings.interruptRestart && strings.syncOnSwitchHint);
    for (const error of ['ssh_daemon_busy', 'ssh_daemon_busy_timeout', 'ssh_daemon_idle_unconfirmed',
      'ssh_daemon_unavailable', 'ssh_daemon_probe_timeout', 'ssh_daemon_changed',
      'ssh_daemon_launch_unsupported', 'ssh_daemon_stop_pending', 'ssh_daemon_start_failed',
      'ssh_projection_changed', 'account_mismatch', 'account_unavailable',
      'ssh_daemon_restart_unconfirmed', 'ssh_daemon_restart_timeout', 'bridge_failed']) {
      const key = sshRefreshMessageKey(warning(error));
      assert.ok(key && strings[key]?.length, language + ': ' + error);
    }
  }
});
