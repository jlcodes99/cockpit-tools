import { expandImpact, type Kind, type Snapshot } from './matrix';
import type { ClientReloadResult } from '../../types/clientExtensions';

export type NoticeState =
  | 'pending'
  | 'mcpAccepted'
  | 'skillsRefreshed'
  | 'automatic'
  | 'nextStart'
  | 'manual'
  | 'failed';

export interface ChannelNotice {
  state: NoticeState;
  channel?: 'desktop' | 'cli' | 'both';
}

export type ReloadNotices = Map<string, ChannelNotice[]>;

// The backend records actual writes, including successful destinations in a
// partially failed batch. Resolve shared roots from the just-read inventory.
export function changedClients(kind: Kind, snapshot: Snapshot) {
  const changed = new Set(snapshot.changedTargetIds);
  const clients = new Map<string, string>();
  for (const target of snapshot.targets) {
    if (!changed.has(target.targetId)) continue;
    for (const item of expandImpact(target, snapshot.targets, kind)) {
      if (item.platformKey !== 'agents') clients.set(item.targetId, item.platformKey);
    }
  }
  // A standalone shared folder still merits guidance if no reader was detected.
  if (!clients.size && changed.has('agents')) clients.set('agents', 'agents');
  return clients;
}

export function channelNotices(kind: Kind, result?: ClientReloadResult): ChannelNotice[] {
  if (!result) return [{ state: 'failed' }];
  const notices: ChannelNotice[] = [];
  for (const channel of ['desktop', 'cli'] as const) {
    const reply = result[channel];
    if (reply === 'absent') continue;
    const state = reply === 'accepted'
      ? kind === 'mcp' ? 'mcpAccepted' : 'skillsRefreshed'
      : reply === 'unavailable' ? 'manual' : 'failed';
    notices.push({ state, channel });
  }
  if (notices.length === 2 && notices[0].state === notices[1].state) {
    return [{ state: notices[0].state, channel: 'both' }];
  }
  return notices.length ? notices : [{ state: 'nextStart' }];
}

type Send = (kind: Kind, ids: string[]) => Promise<ClientReloadResult[]>;

// One queue per kind for the main window, surviving page switches. If the same
// profile is edited mid-flight, only the follow-up reply describes its new file.
export function createReloadQueue(kind: Kind, send: Send, publish: (view: ReloadNotices) => void) {
  const waiting = new Set<string>();
  let running = false;
  let notices: ReloadNotices = new Map();

  async function drain() {
    if (running) return;
    running = true;
    try {
      while (waiting.size) {
        const ids = [...waiting].slice(0, 4);
        for (const id of ids) waiting.delete(id);
        let replies: ClientReloadResult[] = [];
        let timer: ReturnType<typeof setTimeout> | undefined;
        try {
          replies = await Promise.race([
            send(kind, ids),
            new Promise<never>((_, reject) => {
              timer = setTimeout(() => reject(new Error('timeout')), 13_000);
            }),
          ]);
        } catch (error) {
          console.warn('[Extensions] Reload request failed', error);
        } finally {
          clearTimeout(timer);
        }
        const next = new Map(notices);
        for (const id of ids) {
          if (!waiting.has(id) && notices.has(id)) {
            next.set(id, channelNotices(kind, replies.find((item) => item.targetId === id)));
          }
        }
        notices = next;
        publish(next);
      }
    } finally {
      running = false;
    }
  }

  function apply(clients: Map<string, string>, retry = false) {
    if (!clients.size) return;
    const next = new Map(notices);
    if (!retry) {
      for (const [id, rows] of next) {
        if (!rows.some((row) => row.state === 'pending' || row.state === 'failed')) next.delete(id);
      }
    }
    for (const [id, platform] of clients) {
      if (platform === 'codex') {
        next.set(id, [{ state: 'pending' }]);
        waiting.add(id);
      } else {
        // Native file watchers apply changes according to each client's settings.
        // They do not acknowledge reloads to Cockpit.
        const automatic = kind === 'skills'
          ? ['claude_code', 'antigravity'].includes(platform)
          : ['kiro', 'vscode'].includes(platform);
        next.set(id, [{ state: automatic ? 'automatic' : 'manual' }]);
      }
    }
    notices = next;
    publish(next);
    void drain();
  }

  return {
    apply,
    retry() {
      const failed = new Map<string, string>();
      for (const [id, rows] of notices) {
        if (rows.some((row) => row.state === 'failed')) failed.set(id, 'codex');
      }
      apply(failed, true);
    },
    dismiss() {
      notices = new Map();
      publish(notices);
    },
  };
}
