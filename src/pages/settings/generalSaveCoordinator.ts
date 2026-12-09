export interface GeneralSaveCoordinator {
  enqueue(run: () => Promise<void>): Promise<void>;
  waitForIdle(): Promise<void>;
  isLatest(operation: Promise<void>): boolean;
  getPersistedPayload(): Record<string, unknown> | null;
  setPersistedPayload(payload: Record<string, unknown> | null): void;
}

export function createGeneralSaveCoordinator(): GeneralSaveCoordinator {
  let queue: Promise<void> = Promise.resolve();
  let persistedPayload: Record<string, unknown> | null = null;

  return {
    enqueue(run: () => Promise<void>) {
      const next = queue.then(run, run);
      queue = next.then(
        () => undefined,
        () => undefined,
      );
      return queue;
    },
    waitForIdle() {
      return queue;
    },
    isLatest(operation: Promise<void>) {
      return queue === operation;
    },
    getPersistedPayload() {
      return persistedPayload;
    },
    setPersistedPayload(payload: Record<string, unknown> | null) {
      persistedPayload = payload;
    },
  };
}

export const defaultGeneralSaveCoordinator = createGeneralSaveCoordinator();
