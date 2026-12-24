import assert from 'node:assert/strict';
import test from 'node:test';
import {
  applyDurableUiSnapshot,
  readDurableUiSetting,
  saveDurableUiSetting,
} from './durableUiSettings';

const VIEW_MODE_KEY = 'agtools.claude.accounts_view_mode';
const LAYOUT_KEY = 'agtools.codex.accounts.overview_layout_mode';
const QUOTA_KEY = 'agtools.claude.quota_display_remaining.v1';

type InvokeHandler = (
  command: string,
  args: Record<string, string | number>,
) => unknown;

function installInvoke(handler: InvokeHandler) {
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window');
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    value: {
      __TAURI_INTERNALS__: {
        invoke(command: string, args: Record<string, string | number>) {
          return handler(command, args);
        },
      },
      dispatchEvent: () => true,
      addEventListener: () => {},
      removeEventListener: () => {},
    },
  });
  return () => {
    if (previous) Object.defineProperty(globalThis, 'window', previous);
    else Reflect.deleteProperty(globalThis, 'window');
  };
}

test('a queued save still runs after an earlier save for the same key fails', async (t) => {
  applyDurableUiSnapshot({ values: {}, revisions: {} }, true);
  let revision = 0;
  let calls = 0;
  const restore = installInvoke((command, args) => {
    assert.equal(command, 'update_ui_preference');
    calls += 1;
    if (calls === 1) throw new Error('save failed');
    assert.equal(args.expectedRevision, revision);
    return {
      values: { [args.key as string]: args.value },
      revisions: { [args.key as string]: ++revision },
    };
  });
  t.after(restore);

  const first = saveDurableUiSetting(VIEW_MODE_KEY, 'list', true);
  const second = saveDurableUiSetting(VIEW_MODE_KEY, 'grid', true);
  await assert.rejects(first, /save failed/);
  await second;
  assert.equal(calls, 2);
  assert.equal(readDurableUiSetting(VIEW_MODE_KEY), 'grid');
});

test('a queued save does not rebase over another window after a conflict', async (t) => {
  applyDurableUiSnapshot({ values: {}, revisions: {} }, true);
  const attempts: Array<[string, number]> = [];
  const restore = installInvoke((command, args) => {
    if (command === 'load_ui_preferences') {
      // Another window saved 'list' at revision 5.
      return {
        values: { [LAYOUT_KEY]: 'list' },
        revisions: { [LAYOUT_KEY]: 5 },
      };
    }
    assert.equal(command, 'update_ui_preference');
    attempts.push([args.value as string, args.expectedRevision as number]);
    throw new Error('ui_preference_revision_conflict');
  });
  t.after(restore);

  const first = saveDurableUiSetting(LAYOUT_KEY, 'compact', true);
  const second = saveDurableUiSetting(LAYOUT_KEY, 'grid', true);
  await assert.rejects(first, /ui_preference_revision_conflict/);
  await assert.rejects(second, /ui_preference_revision_conflict/);
  // Both saves keep the revision visible at edit time; neither rebases
  // onto the other window's revision 5 and overwrites its value.
  assert.deepEqual(attempts, [['compact', 0], ['grid', 0]]);
  assert.equal(readDurableUiSetting(LAYOUT_KEY), 'list');
});

test('a save queued behind a slow write is not dropped as timed out', async (t) => {
  applyDurableUiSnapshot({ values: {}, revisions: {} }, true);
  const revisions = new Map<string, number>();
  const invoked: string[] = [];
  let releaseSlowWrite!: () => void;
  const slowWrite = new Promise<void>((resolve) => {
    releaseSlowWrite = resolve;
  });
  const restore = installInvoke(async (command, args) => {
    assert.equal(command, 'update_ui_preference');
    const key = args.key as string;
    invoked.push(key);
    if (key === LAYOUT_KEY) await slowWrite;
    const revision = (revisions.get(key) ?? 0) + 1;
    revisions.set(key, revision);
    return { values: { [key]: args.value }, revisions: { [key]: revision } };
  });
  t.after(restore);

  const slow = saveDurableUiSetting(LAYOUT_KEY, 'compact', true);
  const queued = saveDurableUiSetting(QUOTA_KEY, '1', true);
  // Wait until the slow write is actually in flight, then simulate the
  // queue taking longer than the caller-side IPC deadline before the
  // queued save gets to run.
  while (invoked.length === 0) {
    await new Promise((resolve) => setImmediate(resolve));
  }
  const realNow = Date.now;
  Date.now = () => realNow() + 10_000;
  try {
    releaseSlowWrite();
    await slow;
    await queued;
  } finally {
    Date.now = realNow;
  }
  assert.deepEqual(invoked, [LAYOUT_KEY, QUOTA_KEY]);
  assert.equal(readDurableUiSetting(QUOTA_KEY), '1');
});
