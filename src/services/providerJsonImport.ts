import { Channel, invoke } from '@tauri-apps/api/core';

export type ProviderImportProgress = (current: number, total: number) => void;

export async function invokeProviderJsonImport<Account>(
  command: string,
  jsonContent: string,
  onProgress?: ProviderImportProgress,
): Promise<Account[]> {
  if (!onProgress) return invoke(command, { jsonContent });
  const progress = new Channel<{ current: number; total: number }>();
  let active = true;
  progress.onmessage = ({ current, total }) => {
    if (active && current >= 0 && total > 1) onProgress(current, total);
  };
  try {
    return await invoke(command, { jsonContent, progress });
  } finally {
    active = false;
  }
}
