type AccountRead = () => Promise<unknown>;

const pending = new Map<AccountRead, Promise<void>>();
const queued: Array<() => void> = [];
let running = 0;

function readAccounts(read: AccountRead) {
  const current = pending.get(read);
  if (current) return current;
  const request = new Promise<void>((start) => {
    if (running < 3) {
      running++;
      start();
    } else {
      queued.push(start);
    }
  }).then(read).then(() => {}).catch((error) => {
    console.warn('[Dashboard] Account list unavailable', error);
  }).finally(() => {
    pending.delete(read);
    const next = queued.shift();
    if (next) next();
    else running--;
  });
  pending.set(read, request);
  return request;
}

export function prefetchDashboardAccounts(
  tasks: readonly AccountRead[],
  onSettled?: (task: AccountRead) => void,
) {
  return Promise.all(tasks.map((task) => readAccounts(task).then(() => onSettled?.(task))));
}
