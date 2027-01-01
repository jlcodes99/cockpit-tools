export type AccountRead = () => Promise<unknown>;
export type AccountReadState = 'ready' | 'failed' | 'timeout' | 'waiting';
type Report = (read: AccountRead, state: AccountReadState) => void;
type Options = { timeoutMs?: number; signal?: AbortSignal };
type Ticket = {
  read: AccountRead;
  listeners: Set<Report>;
  firstResult: Promise<void>;
  resolve: () => void;
  state?: AccountReadState;
  timeoutMs: number;
};

export function storeAccountRead(store: {
  getState(): { fetchAccounts(): Promise<unknown>; error?: string | null };
}): AccountRead {
  return async () => {
    await store.getState().fetchAccounts();
    // Most provider stores publish errors instead of rejecting the promise.
    const error = store.getState().error;
    if (error) throw new Error(error);
  };
}

const pending = new Map<AccountRead, Ticket>();
const queued: Ticket[] = [];
const NORMAL_SLOTS = 3;
// One reserve slot lets the remaining platforms make progress when all three
// reads stall. A timed-out IPC still counts until it actually settles.
const MAX_IN_FLIGHT = NORMAL_SLOTS + 1;
let running = 0;
let stalled = 0;

function publish(ticket: Ticket, state: AccountReadState) {
  if (ticket.state === state) return;
  ticket.state = state;
  ticket.resolve();
  for (const notify of ticket.listeners) notify(ticket.read, state);
}

function pump() {
  while (queued.length && running - stalled < NORMAL_SLOTS && running < MAX_IN_FLIGHT) {
    const ticket = queued.shift()!;
    running++;
    const timer = setTimeout(() => {
      stalled++;
      publish(ticket, 'timeout');
      pump();
    }, ticket.timeoutMs);
    const finish = (state: 'ready' | 'failed') => {
      clearTimeout(timer);
      if (ticket.state === 'timeout') stalled--;
      running--;
      pending.delete(ticket.read);
      publish(ticket, state);
      ticket.listeners.clear();
      pump();
    };
    void Promise.resolve().then(ticket.read).then(() => finish('ready'), () => finish('failed'));
  }
  if (running === MAX_IN_FLIGHT && stalled === running) {
    // Waiting reads have not failed. Keep them scheduled for the first real
    // free slot, but stop holding the dashboard's initial loading indicator.
    queued.forEach(ticket => publish(ticket, 'waiting'));
  }
}

export function prefetchDashboardAccounts(
  tasks: readonly AccountRead[],
  onSettled?: Report,
  { signal, timeoutMs = 5000 }: Options = {},
) {
  const tickets = tasks.map(read => {
    let ticket = pending.get(read);
    if (!ticket) {
      let resolve!: () => void;
      const firstResult = new Promise<void>(done => { resolve = done; });
      ticket = { read, firstResult, resolve, timeoutMs, listeners: new Set() };
      pending.set(read, ticket);
      queued.push(ticket);
    }
    if (onSettled && !signal?.aborted) {
      ticket.listeners.add(onSettled);
      if (ticket.state) onSettled(read, ticket.state);
    }
    return ticket;
  });
  if (signal && onSettled && !signal.aborted) {
    signal.addEventListener('abort', () => {
      tickets.forEach(ticket => ticket.listeners.delete(onSettled));
    }, { once: true });
  }
  pump();
  return Promise.all(tickets.map(ticket => ticket.firstResult));
}
