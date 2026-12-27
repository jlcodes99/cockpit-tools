import { invoke } from '@tauri-apps/api/core';

export interface AccountExport {
  json: string;
  requestedIds: string[];
  exported: number;
  exportedIds?: string[];
  excludedIds: string[];
  failedIds: string[];
}

// The Antigravity backup is an array of simple records with string fields.
export function antigravityExportJson(raw: string, includeSensitiveNotes: boolean): string {
  if (includeSensitiveNotes || !raw) return raw;
  const rows = JSON.parse(raw) as Record<string, unknown>[];
  for (const row of rows) {
    delete row.two_factor_secret;
    delete row.account_password;
    delete row.phone_number;
    delete row.mail_url;
  }
  return JSON.stringify(rows, null, 2);
}

export type AccountExportLoader = (ids: string[], includeReport: true) => Promise<AccountExport | string>;

// Callers outside the export dialog keep the JSON-only IPC contract. The host
// rejects incomplete reads on that path rather than silently returning a subset.
export function accountExporter(command: string) {
  function load(accountIds: string[]): Promise<string>;
  function load(accountIds: string[], includeReport: true): Promise<AccountExport>;
  function load(accountIds: string[], includeReport?: true) {
    return invoke<string | AccountExport>(command, { accountIds, includeReport });
  }
  return load;
}

function findMatchingArrayEnd(source: string, startOfArray: number): number {
  if (source[startOfArray] !== '[') return -1;
  let depth = 0;
  let quoted = false;
  for (let i = startOfArray; i < source.length; i++) {
    const char = source[i];
    if (quoted && char === '\\') i++;
    else if (char === '"') quoted = !quoted;
    else if (!quoted) {
      if (char === '[') depth++;
      else if (char === ']') {
        depth--;
        if (depth === 0) return i + 1;
      }
    }
  }
  return -1;
}

// A JS number cannot preserve every account or billing ID. Keep the exact
// serialized records when joining successful batches. Only read the stable ID.
function exportRecords(json: string) {
  const source = json.trim();
  // Zed wraps the array in a versioned object. Preserve its original
  // version and selection instead of borrowing the retry's current account.
  const field = source.startsWith('{') ? /"accounts"\s*:\s*(?=\[)/.exec(source) : null;
  const startOfArray = field ? field.index + field[0].length : 0;
  const endOfArray = field ? findMatchingArrayEnd(source, startOfArray) : source.length;
  if (endOfArray <= startOfArray) throw new Error('EXPORT_INVALID_BATCH');
  const array = source.slice(startOfArray, endOfArray);
  if (!array.startsWith('[') || !array.endsWith(']')) throw new Error('EXPORT_INVALID_BATCH');
  const records: string[] = [];
  let start = 1;
  let depth = 0;
  let quoted = false;
  for (let i = start; i < array.length - 1; i++) {
    const char = array[i];
    if (quoted && char === '\\') i++;
    else if (char === '"') quoted = !quoted;
    else if (!quoted) {
      if (char === '{' || char === '[') depth++;
      if (char === '}' || char === ']') depth--;
      if (depth === 0 && char === ',') {
        records.push(array.slice(start, i).trim());
        start = i + 1;
      }
    }
  }
  const last = array.slice(start, -1).trim();
  if (last || records.length) records.push(last);
  return { records, prefix: source.slice(0, startOfArray), suffix: source.slice(endOfArray) };
}

export function mergeAccountExport(previous: AccountExport, retry: AccountExport): AccountExport {
  const records = new Map<string, string>();
  const excluded = new Set<string>();
  function collect(batch: AccountExport, requested: string[]) {
    const pending = new Set(requested);
    const { records: rows, prefix, suffix } = exportRecords(batch.json);
    if (rows.length !== batch.exported || (batch.exportedIds && rows.length !== batch.exportedIds.length)) {
      throw new Error('EXPORT_INVALID_BATCH');
    }
    for (const [index, row] of rows.entries()) {
      const embeddedId = JSON.parse(row).id;
      const id = batch.exportedIds?.[index] ?? embeddedId;
      if (!pending.delete(id) || (embeddedId !== undefined && embeddedId !== id)) {
        throw new Error('EXPORT_UNEXPECTED_ID');
      }
      records.set(id, row);
    }
    for (const id of batch.excludedIds) {
      if (!pending.delete(id)) throw new Error('EXPORT_UNEXPECTED_ID');
      excluded.add(id);
    }
    for (const id of batch.failedIds) {
      if (!pending.delete(id)) throw new Error('EXPORT_UNEXPECTED_ID');
    }
    if (pending.size) throw new Error('EXPORT_INCOMPLETE_REPORT');
    return { prefix, suffix };
  }
  const original = collect(previous, previous.requestedIds);
  const retried = collect(retry, previous.failedIds);
  const { prefix, suffix } = previous.exported ? original : retried;
  const exportedIds = previous.requestedIds.filter(id => records.has(id));
  const ordered = exportedIds.map(id => records.get(id));
  const array = ordered.length ? '[\n  ' + ordered.join(',\n  ') + '\n]' : '[]';
  return {
    requestedIds: previous.requestedIds,
    exported: records.size,
    excludedIds: previous.requestedIds.filter(id => excluded.has(id)),
    failedIds: retry.failedIds,
    exportedIds,
    json: prefix + array + suffix,
  };
}
