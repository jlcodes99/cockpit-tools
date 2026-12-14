import type { SshCodexSyncStatus } from '../types/sshServer';

// verified describes the remote files. A refresh warning must remain visible.
export function sshSyncSucceeded(status: Pick<SshCodexSyncStatus, 'verified' | 'error'>): boolean {
  return status.verified && !status.error;
}

const refreshMessages = new Map([
  ['ssh_daemon_launch_unsupported', 'daemonUnsupported'],
  ['ssh_daemon_stop_pending', 'daemonStopPending'],
  ['ssh_daemon_start_failed', 'daemonStartFailed'],
  ['ssh_daemon_unavailable', 'daemonUnavailable'],
  ['ssh_daemon_probe_timeout', 'daemonUnavailable'],
  ['ssh_daemon_changed', 'projectionChanged'],
  ['ssh_projection_changed', 'projectionChanged'],
  ['account_mismatch', 'accountUnconfirmed'],
  ['account_unavailable', 'accountUnconfirmed'],
  ['ssh_daemon_restart_unconfirmed', 'restartUnconfirmed'],
  ['ssh_daemon_restart_timeout', 'restartUnconfirmed'],
]);

export function sshRefreshMessageKey(status: Pick<SshCodexSyncStatus, 'verified' | 'error'>) {
  if (!status.verified || !status.error) return null;
  const reason = status.error.replace(/^ssh_connection_refresh_failed:\s*/, '');
  return refreshMessages.get(reason) ?? 'connectionRefreshFailed';
}

export function sshSyncClass(status: Pick<SshCodexSyncStatus, 'verified' | 'error'>) {
  return sshSyncSucceeded(status) ? ' is-ok' : ' is-fail';
}
