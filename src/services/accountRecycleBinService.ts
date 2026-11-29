import { invoke } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';

export interface RecycledAccount {
  id: string;
  account_id: string;
  email: string;
  account_name?: string | null;
  plan_type?: string | null;
  deleted_at: number;
}

export type RecycleBinPlatform = 'codex' | 'antigravity';

export async function listRecycledAccounts(platform: RecycleBinPlatform): Promise<RecycledAccount[]> {
  let timeout: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      invoke<RecycledAccount[]>(`list_${platform}_recycled_accounts`),
      new Promise<never>((_, reject) => {
        timeout = setTimeout(() => reject(new Error('RECYCLE_BIN_READ_TIMEOUT')), 15_000);
      }),
    ]);
  } finally {
    clearTimeout(timeout);
  }
}
export const restoreRecycledAccount = (platform: RecycleBinPlatform, recycleId: string) =>
  invoke<void>(`restore_${platform}_recycled_account`, { recycleId });

// Clearing takes the confirmed entry IDs so later arrivals stay in the bin.
export function deleteRecycledAccounts(platform: RecycleBinPlatform, recycleIds: string[], empty: boolean) {
  if (platform === 'antigravity') {
    return invoke<void>('delete_antigravity_recycled_accounts', { recycleIds });
  }
  return empty
    ? invoke<void>('empty_codex_recycle_bin', { recycleIds })
    : invoke<void>('delete_codex_recycled_account', { recycleId: recycleIds[0] });
}

// Resolve only after the complete snapshot has been saved. Cancellation must
// never advance an export-and-delete operation to its destructive step.
export async function saveRecycledAccounts(platform: RecycleBinPlatform, recycleIds: string[]): Promise<boolean> {
  if (recycleIds.length === 0) return false;
  const ids = [...recycleIds];
  const path = await save({
    defaultPath: `${platform}-recycle-bin-${new Date().toISOString().replace(/[:.]/g, '-')}.json`,
    filters: [{ name: 'JSON', extensions: ['json'] }],
  });
  if (!path) return false;
  await invoke<void>(`export_${platform}_recycled_accounts`, { recycleIds: ids, path });
  return true;
}
