import { invoke, isTauri } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';

export async function saveExportFile(content: string, filename: string, extension: string, mime: string) {
  if (isTauri()) {
    const path = await save({ filters: [{ name: extension.toUpperCase(), extensions: [extension] }], defaultPath: filename });
    if (path) await invoke('save_text_file', { path, content });
    return;
  }
  const url = URL.createObjectURL(new Blob([content], { type: mime }));
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
