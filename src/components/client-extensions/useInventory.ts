import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { getMcpSnapshot, getSkillsSnapshot } from '../../services/clientExtensionsService';
import { changedClients } from './reload';
import { reloadQueues } from './reloadStore';
import { errorLines, type Kind, type Snapshot } from './matrix';

// One scan per resource across window focus, explicit refresh and strict-mode mounts.
// Only keep the last in-memory view. MCP secrets never go into web storage.
const views = new Map<Kind, Snapshot>();
const scans = new Map<Kind, Promise<Snapshot>>();
const mutations = new Map<Kind, Promise<Snapshot>>();
const revision = { mcp: 0, skills: 0 };

function scan(kind: Kind) {
  const pending = mutations.get(kind) ?? scans.get(kind);
  if (pending) return pending;
  const version = revision[kind];
  const task = (kind === 'mcp' ? getMcpSnapshot() : getSkillsSnapshot())
    .then((next) => {
      if (revision[kind] === version) views.set(kind, next);
      return next;
    })
    .finally(() => {
      if (scans.get(kind) === task) scans.delete(kind);
    });
  scans.set(kind, task);
  return task;
}

export type Save = (run: () => Promise<Snapshot>, inDialog?: boolean) => Promise<boolean>;

export function useInventory(kind: Kind) {
  const { t } = useTranslation();
  const [data, setData] = useState(() => views.get(kind) ?? null);
  const [busy, setBusy] = useState(false);
  const [reading, setReading] = useState(true);
  const [error, setError] = useState('');
  const [dialogError, setDialogError] = useState('');
  const sequence = useRef(0);
  const refresh = useCallback(async () => {
    const id = ++sequence.current;
    const version = revision[kind];
    setReading(true);
    setError('');
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const next = await Promise.race([
        scan(kind),
        new Promise<never>((_, reject) => {
          timer = setTimeout(() => reject(t('common.automation.responseTimeout')), 20_000);
        }),
      ]);
      if (sequence.current === id && revision[kind] === version) {
        setData(next);
        setError(errorLines(next));
      }
    } catch (err) {
      if (sequence.current === id) setError(String(err));
    } finally {
      clearTimeout(timer);
      if (sequence.current === id) setReading(false);
    }
  }, [kind, t]);

  useEffect(() => {
    void refresh();
    const onFocus = () => {
      if (!mutations.has(kind) && !document.hidden) void refresh();
    };
    window.addEventListener('focus', onFocus);
    return () => {
      ++sequence.current;
      window.removeEventListener('focus', onFocus);
    };
  }, [kind, refresh]);

  const save: Save = async (run, inDialog = false) => {
    if (mutations.has(kind)) {
      (inDialog ? setDialogError : setError)(t('common.processing'));
      return false;
    }
    const id = ++sequence.current;
    revision[kind]++;
    scans.delete(kind);
    setReading(false);
    setBusy(true);
    setError('');
    setDialogError('');
    const task = Promise.resolve().then(run);
    mutations.set(kind, task);
    try {
      const next = await task;
      views.set(kind, { ...next, syncErrors: [], changedTargetIds: [] });
      reloadQueues[kind].apply(changedClients(kind, next));
      if (id === sequence.current) setData(next);
      const errors = errorLines(next);
      if (errors) throw new Error(errors);
      return true;
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      (inDialog ? setDialogError : setError)(message);
      return false;
    } finally {
      mutations.delete(kind);
      setBusy(false);
    }
  };
  return {
    data,
    reading,
    busy,
    error,
    dialogError,
    refresh,
    save,
    clearDialogError: () => setDialogError(''),
    clearError: () => setError(''),
  };
}
