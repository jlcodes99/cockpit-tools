import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import * as service from '../services/codexService';
import type { CodexBatchDeleteJobStatus } from '../types/codex';
import { refreshAfterAntigravityDeletion } from '../stores/useAccountStore';

type Job = CodexBatchDeleteJobStatus;

// The overview unmounts on navigation while the backend job keeps running.
let latestJob: Job | null = null;

export function useAntigravityRecycleJob(
  reloadGroups: () => Promise<void>,
  onError: (error: unknown) => void,
) {
  const [job, setJobState] = useState<Job | null>(() => latestJob);
  const setJob = (next: Job | null) => {
    latestJob = next;
    setJobState(next);
  };
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const refreshed = useRef(0);

  const start = async (accountIds: string[]) => {
    if (busyRef.current) return false;
    busyRef.current = true;
    setBusy(true);
    try {
      const next = await invoke<Job>('start_antigravity_batch_delete', { accountIds });
      refreshed.current = 0;
      setJob(next);
      return true;
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  const jobId = job?.jobId;
  const status = job?.status;
  useEffect(() => {
    if (!jobId || status !== 'running' || busy) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const next = await service.getCodexBatchDelete(jobId);
        if (!active) return;
        if (next.completed > refreshed.current) {
          await refreshAfterAntigravityDeletion();
          if (!active) return;
          refreshed.current = next.completed;
        }
        setJob(next);
        if (next.status !== 'running') return;
      } catch (error) {
        if (active) console.warn('[Antigravity Recycle Bin] Failed to read move progress', error);
      }
      if (active) timer = setTimeout(poll, 250);
    };
    timer = setTimeout(poll, 100);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [jobId, status, busy]);

  useEffect(() => {
    if (!jobId || status === 'running') return;
    let active = true;
    void (async () => {
      await refreshAfterAntigravityDeletion();
      await reloadGroups();
      if (active && status === 'completed') {
        await service.clearCodexBatchDelete(jobId);
        if (active) setJob(null);
      }
    })().catch(onError);
    return () => { active = false; };
  }, [jobId, status, reloadGroups, onError]);

  const update = async (action: (id: string) => Promise<Job | null>, retry = false) => {
    if (!jobId || busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    try {
      const next = await action(jobId);
      if (retry) refreshed.current = 0;
      setJob(next);
    } catch (error) {
      onError(error);
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  return {
    job,
    busy,
    start,
    pause: () => void update(service.pauseCodexBatchDelete),
    resume: () => void update(service.resumeCodexBatchDelete),
    retry: () => void update(service.retryFailedCodexBatchDelete, true),
    clear: () => void update(async (id) => {
      await service.clearCodexBatchDelete(id);
      return null;
    }),
  };
}
