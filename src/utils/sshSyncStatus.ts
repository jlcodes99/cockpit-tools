import type { SshCodexSyncStatus } from '../types/sshServer';

// verified describes the remote files. A refresh warning must remain visible.
export function sshSyncSucceeded(status: Pick<SshCodexSyncStatus, 'verified' | 'error'>): boolean {
  return status.verified && !status.error;
}

export function sshRefreshMessageKey(status: Pick<SshCodexSyncStatus, 'verified' | 'error'>) {
  if (!status.verified || !status.error) return null;
  switch (status.error.replace(/^ssh_connection_refresh_failed:\s*/, '')) {
    case 'ssh_daemon_busy': return 'daemonBusy';
    case 'ssh_daemon_busy_timeout': return 'daemonStillBusy';
    case 'ssh_daemon_idle_unconfirmed': return 'daemonIdleUnknown';
    case 'ssh_daemon_launch_unsupported': return 'daemonUnsupported';
    case 'ssh_daemon_stop_pending': return 'daemonStopPending';
    case 'ssh_daemon_start_failed': return 'daemonStartFailed';
    case 'ssh_daemon_unavailable':
    case 'ssh_daemon_probe_timeout': return 'daemonUnavailable';
    case 'ssh_daemon_changed':
    case 'ssh_projection_changed': return 'projectionChanged';
    case 'account_mismatch':
    case 'account_unavailable': return 'accountUnconfirmed';
    case 'ssh_daemon_restart_unconfirmed':
    case 'ssh_daemon_restart_timeout': return 'restartUnconfirmed';
    default: return 'connectionRefreshFailed';
  }
}

export function sshSyncClass(status: Pick<SshCodexSyncStatus, 'verified' | 'error'>) {
  if (sshSyncSucceeded(status)) return ' is-ok';
  return sshRefreshMessageKey(status) === 'daemonBusy' ? ' is-pending' : ' is-fail';
}

// The restart intent belongs to the verified upload visible when the user clicked.
export function restartableUpload(status: SshCodexSyncStatus | null): string | undefined {
  if (!status?.bundle_hash) return undefined;
  const reason = sshRefreshMessageKey(status);
  return reason === 'daemonBusy' || reason === 'daemonStillBusy' ? status.bundle_hash : undefined;
}
