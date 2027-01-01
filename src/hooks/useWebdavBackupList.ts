import { useCallback, useRef, useState } from 'react';
import { listWebdavBackupFiles, type WebdavBackupFileEntry, type WebdavSyncSettings } from '../services/webdavSyncService';

function sourceKey(settings: WebdavSyncSettings) {
  return JSON.stringify([settings.url, settings.username, settings.remote_dir, settings.has_password]);
}

/** Keep the last successful list only for the saved server, user and directory. */
export function useWebdavBackupList() {
  const [files, setFiles] = useState<WebdavBackupFileEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const source = useRef('');
  const pending = useRef<Promise<void> | null>(null);

  const selectSource = useCallback((settings: WebdavSyncSettings) => {
    const key = sourceKey(settings);
    if (source.current === key) return;
    source.current = key;
    pending.current = null;
    setFiles([]);
    setLoading(false);
    setError(null);
  }, []);

  const refresh = useCallback(() => {
    if (pending.current) return pending.current;
    setLoading(true);
    setError(null);
    const task = listWebdavBackupFiles()
      .then(next => {
        if (pending.current === task) setFiles(next);
      })
      .catch(reason => {
        if (pending.current === task) setError(reason);
      })
      .finally(() => {
        if (pending.current !== task) return;
        pending.current = null;
        setLoading(false);
      });
    pending.current = task;
    return task;
  }, []);

  // A successful delete or direct sync has newer information than a list
  // requested before that action. Invalidate only this directory's read.
  const update = useCallback((
    settings: WebdavSyncSettings | null,
    change: (current: WebdavBackupFileEntry[]) => WebdavBackupFileEntry[],
  ) => {
    if (settings && sourceKey(settings) !== source.current) return;
    pending.current = null;
    setLoading(false);
    setError(null);
    setFiles(change);
  }, []);

  return { files, loading, error, selectSource, refresh, update };
}
