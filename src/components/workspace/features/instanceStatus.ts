import type { InstanceProfile } from '../../../types/instance';

// CLI instances prepare a launch command. A completed preparation doesn't imply a live desktop process.
export function instanceStatus(instance: InstanceProfile, terminal: boolean, starting: boolean, restarting: boolean) {
  if (restarting) return 'restarting';
  if (starting) return 'starting';
  if (instance.running) return 'running';
  return terminal && instance.lastLaunchedAt ? 'ready' : 'stopped';
}

export type InstanceStatus = ReturnType<typeof instanceStatus>;

export function instanceStatusIndex(
  rows: InstanceProfile[], terminal: (row: InstanceProfile) => boolean, starting: ReadonlySet<string>, restarting: boolean,
) {
  const statuses = new Map<string, InstanceStatus>();
  const counts = { running: 0, ready: 0, starting: 0, restarting: 0, stopped: 0 };
  for (const row of rows) {
    const status = instanceStatus(row, terminal(row), starting.has(row.id), restarting);
    statuses.set(row.id, status);
    counts[status]++;
  }
  return { statuses, counts };
}
