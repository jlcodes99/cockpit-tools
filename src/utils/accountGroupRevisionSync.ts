/** Coalesce group-version reads and retry failed refreshes without acknowledging them. */
export function createAccountGroupRevisionSync(
  readRevision: () => Promise<number>,
  reload: () => Promise<void>,
  onError: (error: unknown) => void,
  canRead: () => boolean = () => true,
) {
  let disposed = false;
  let revision: number | undefined;
  let running: Promise<void> | undefined;
  let requested = false;

  const check = (): Promise<void> => {
    if (disposed || !canRead()) return Promise.resolve();
    requested = true;
    if (running) return running;
    running = (async () => {
      do {
        requested = false;
        if (disposed || !canRead()) return;
        try {
          const next = await readRevision();
          if (disposed || !canRead()) return;
          if (!Number.isSafeInteger(next) || next < 0) throw new Error('Invalid account-group revision');
          if (revision !== next) {
            await reload();
            if (disposed) return;
            revision = next;
          }
        } catch (error) {
          if (!disposed) onError(error);
        }
      } while (requested && !disposed);
    })().finally(() => {
      running = undefined;
      if (requested && !disposed) void check();
    });
    return running;
  };

  return {
    check,
    dispose() { disposed = true; requested = false; },
  };
}
