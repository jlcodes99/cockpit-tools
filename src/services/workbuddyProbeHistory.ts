import type { WorkbuddyModelProbeResult, WorkbuddyModelProbeStatus } from './workbuddyService';
import { parseProbeResetAt, type WorkbuddyProbePlatform } from '../utils/workbuddyProbeStatus';

type SavedCell = {
  accountId: string;
  model: string;
  status: WorkbuddyModelProbeStatus | 'failed';
  httpStatus?: number;
  diagnostic?: string;
  resetAt?: number;
};
interface Run {
  id: string;
  accountIds: string[];
  models: string[];
  started: number;
}
export interface ProbeHistory extends Run {
  checkedAt: number;
  cells: SavedCell[];
}

export function probeCell(accountId: string, model: string, result?: WorkbuddyModelProbeResult, error?: unknown): SavedCell {
  const status = result?.status ?? 'failed';
  const cell: SavedCell = { accountId, model, status };
  if (result?.httpStatus && Number.isInteger(result.httpStatus)) cell.httpStatus = result.httpStatus;
  const message = result?.message ?? (error instanceof Error ? error.message : String(error ?? ''));
  // Never store the actual reply, conversation ID, free-form error text or a credential.
  const diagnostic = message.startsWith('WORKBUDDY_PROBE_RATE_LIMITED ') && parseProbeResetAt(message)
    ? 'WORKBUDDY_PROBE_RATE_LIMITED' : message;
  if (/^WORKBUDDY_PROBE_(?:BUSY|INVALID_RESPONSE|INVALID_SESSION|MODEL_MISMATCH|MODEL_REQUIRED|NO_REPLY|RATE_LIMITED|REJECTED|TIMEOUT)$/.test(diagnostic)) {
    cell.diagnostic = diagnostic;
  }
  const reset = status === 'rate_limited' && parseProbeResetAt(message);
  if (reset) cell.resetAt = reset;
  return cell;
}

function openHistory(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open('cockpit-probe-history', 1);
    let expired = false;
    const fail = () => { expired = true; clearTimeout(timer); reject(new Error('probe_storage')); };
    const timer = setTimeout(fail, 5000);
    request.onupgradeneeded = () => {
      for (const platform of ['workbuddy', 'codebuddy_cn']) request.result.createObjectStore(platform);
    };
    request.onblocked = fail;
    request.onerror = fail;
    request.onsuccess = () => {
      clearTimeout(timer);
      if (expired) request.result.close();
      else resolve(request.result);
    };
  });
}

async function transaction(platform: WorkbuddyProbePlatform, mode: IDBTransactionMode, work: (store: IDBObjectStore) => void) {
  const db = await openHistory();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(platform, mode);
      const timer = setTimeout(() => tx.abort(), 5000);
      tx.oncomplete = () => { clearTimeout(timer); resolve(); };
      tx.onabort = () => { clearTimeout(timer); reject(tx.error ?? new Error('probe_storage')); };
      try { work(tx.objectStore(platform)); }
      catch { tx.abort(); }
    });
  } finally { db.close(); }
}

// Order starts and deltas per platform. Any writes from a superseded run must
// also pass an in-transaction ID check, including after an earlier modal closes.
const writes = new Map<WorkbuddyProbePlatform, Promise<void>>();
const finished = new EventTarget();
export function onProbeHistoryComplete(platform: WorkbuddyProbePlatform, update: () => void) {
  finished.addEventListener(platform, update);
  return () => finished.removeEventListener(platform, update);
}

export function recordProbeRun(platform: WorkbuddyProbePlatform, accountIds: string[], models: string[],
  onError: () => void, write = transaction) {
  const id = crypto.getRandomValues(new Uint32Array(4)).join('-');
  const run: Run = { id, accountIds, models, started: Date.now() };
  const enqueue = (work: (store: IDBObjectStore) => void) => {
    const next = (writes.get(platform) ?? Promise.resolve()).then(() => write(platform, 'readwrite', work)).catch(onError);
    writes.set(platform, next);
    return next;
  };
  enqueue(store => {
    store.clear();
    store.put(run, 'run');
    store.put(run.id, 'id');
  });
  let batch: SavedCell[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    clearTimeout(timer);
    timer = undefined;
    if (!batch.length) return;
    const rows = batch;
    const checkedAt = Date.now();
    batch = [];
    enqueue(store => {
      const current = store.get('id');
      current.onsuccess = () => {
        if (current.result !== run.id) return;
        for (const row of rows) store.put(row, [row.accountId, row.model]);
        store.put(checkedAt, 'checkedAt');
      };
    });
  };
  return {
    add(cell: SavedCell) {
      batch.push(cell);
      if (batch.length >= 16) flush();
      else timer ??= setTimeout(flush, 1000);
    },
    async finish() {
      flush();
      await writes.get(platform);
      finished.dispatchEvent(new Event(platform));
    },
  };
}

export async function readProbeHistory(platform: WorkbuddyProbePlatform): Promise<ProbeHistory | null> {
  await writes.get(platform);
  let snapshot: ProbeHistory | null = null;
  await transaction(platform, 'readonly', store => {
    const header = store.get('run');
    header.onsuccess = () => {
      const run = header.result as Run | undefined;
      if (!run || !Array.isArray(run.accountIds) || !Array.isArray(run.models) || !Number.isFinite(run.started)) return;
      const data: ProbeHistory = { ...run, cells: [], checkedAt: run.started };
      snapshot = data;
      const time = store.get('checkedAt');
      time.onsuccess = () => { if (Number.isFinite(time.result)) data.checkedAt = time.result; };
      const next = (from: IDBKeyRange) => {
        const request = store.getAll(from, 128);
        request.onsuccess = () => {
          const page = request.result as SavedCell[];
          data.cells.push(...page);
          const last = page[page.length - 1];
          if (page.length === 128) next(IDBKeyRange.lowerBound([last.accountId, last.model], true));
        };
      };
      next(IDBKeyRange.lowerBound([]));
    };
  });
  return snapshot;
}
