import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { LogSnapshot, ManagedLogFile } from '../services/logService';
import { filterLogContent, type LogContentFilterRequest } from '../utils/logContentFilter';
import type { LogViewerMode } from './LogViewerModal';

type LogViewport = { scrollTop: number; scrollHeight: number; clientHeight: number };

type TreeNode = {
  type?: unknown;
  props?: {
    children?: unknown;
    follow?: unknown;
    onBlur?: () => void;
    className?: string;
    onClick?: () => void;
    onChange?: (value: string | { target: { value: string } }) => void;
    onScroll?: (event: { currentTarget: LogViewport }) => void;
    ref?: { current: LogViewport | null };
    value?: string;
    ariaLabel?: string;
    'aria-label'?: string;
    'aria-pressed'?: boolean;
    disabled?: boolean;
    options?: Array<{ value: string }>;
    role?: string;
  };
};

function treeNodes(tree: unknown): TreeNode[] {
  if (Array.isArray(tree)) return tree.flatMap(treeNodes);
  if (tree == null || typeof tree !== 'object') return [];
  const node = tree as TreeNode;
  return [node, ...treeNodes(node.props?.follow), ...treeNodes(node.props?.children)];
}

function textContent(value: unknown): string {
  if (Array.isArray(value)) return value.map(textContent).join('');
  if (typeof value === 'string' || typeof value === 'number') return String(value);
  if (value == null || typeof value !== 'object') return '';
  return textContent((value as TreeNode).props?.children);
}

function makeSnapshot(overrides: Partial<LogSnapshot> = {}): LogSnapshot {
  return {
    log_dir_path: '/tmp/cockpit-logs',
    log_file_path: '/tmp/cockpit-logs/app.log',
    log_file_name: 'app.log',
    file_identity: 'file-a',
    content: 'old line\n',
    content_revision: 'revision-1',
    preview_truncated: false,
    line_limit: 200,
    file_size: 40,
    modified_at_ms: 1,
    available_files: [],
    ...overrides,
  };
}

function createPanel(
  reads: Array<ReturnType<typeof deferred<LogSnapshot>>>,
  initialVisibility: DocumentVisibilityState = 'visible',
) {
  const calls: unknown[][] = [];
  const clipboard: string[] = [];
  let clipboardAllowed = true;
  let opened = 0;
  let resize: (() => void) | undefined;
  const searchInput = {
    parentElement: { contains: () => false },
    focusCount: 0,
    focus() { this.focusCount++; },
    select() {},
    scrollIntoView() {},
  };
  let previousFilterResult: { fileIdentity: string; content: string; loading: boolean } | undefined;
  const document = Object.assign(new EventTarget(), { visibilityState: initialVisibility });
  const timers = new Map<number, () => void>();
  let nextTimer = 0;
  const readSnapshot = async (...args: unknown[]) => {
    calls.push(args);
    const next = reads.shift();
    assert.ok(next, `unexpected log snapshot read ${calls.length}`);
    return next.promise;
  };
  const harness = loadHookModule(new URL('./LogViewerModal.tsx', import.meta.url), {
    './LogViewerWindow': { LogViewerWindow: () => null },
    '../hooks/useClipboardFeedback': {
      useClipboardFeedback: () => ({
        copy: async (_item: string, text: string) => {
          if (clipboardAllowed) clipboard.push(text);
          return clipboardAllowed;
        },
      }),
    },
    './SingleSelectDropdown': { SingleSelectDropdown: () => null },
    '../hooks/useLogContentFilter': {
      useLogContentFilter: (open: boolean, options: LogContentFilterRequest, fileIdentity?: string) => previousFilterResult ?? ({
        ...(open ? filterLogContent(options) : { content: '' }),
        fileIdentity,
        loading: false,
      }),
    },
    '../utils/mainWindowContentVisibility': {
      isMainWindowContentVisible: () => document.visibilityState === 'visible',
      subscribeMainWindowContentVisibility: (listener: () => void) => {
        document.addEventListener('visibilitychange', listener);
        return () => document.removeEventListener('visibilitychange', listener);
      },
    },
    'react-i18next': {
      useTranslation: () => ({
        t: (_key: string, fallback?: string) => fallback ?? _key,
      }),
    },
    '../services/logService': {
      getLogSnapshot: readSnapshot,
      openLogDirectory: async () => { opened++; },
    },
  }, {
    document,
    window: {
      setInterval: (callback: () => void) => {
        const id = ++nextTimer;
        timers.set(id, callback);
        return id;
      },
      clearInterval: (id: number) => { timers.delete(id); },
      setTimeout: () => 0,
    },
    ResizeObserver: class {
      constructor(private callback: () => void) {}
      observe() { resize = this.callback; }
      disconnect() { resize = undefined; }
    },
  });

  let mode: LogViewerMode = 'expanded';
  let viewport: LogViewport | null = null;
  const render = () => {
    const tree = harness.exports.LogViewerModal({ mode, onModeChange: (next: LogViewerMode) => { mode = next; } });
    const search = treeNodes(tree).find(node => node.props?.['aria-label'] === 'logViewer.search.placeholder');
    if (search?.props?.ref) Object.assign(search.props.ref, { current: searchInput });
    const reader = treeNodes(tree).find((node) => node.props?.className === 'log-viewer-content');
    if (reader?.props?.ref) {
      viewport ??= { scrollTop: 0, scrollHeight: 900, clientHeight: 300 };
      reader.props.ref.current = viewport;
    } else {
      viewport = null;
    }
    return tree;
  };
  harness.render(render);

  const latest = () => harness.flush();
  const button = (label: string) => treeNodes(latest()).find((node) =>
    node.type === 'button' && node.props?.['aria-label'] === label,
  );
  const visibleText = () => {
    const pre = treeNodes(latest()).find((node) => node.type === 'pre');
    return textContent(pre);
  };

  return {
    calls,
    clipboard,
    searchInput,
    setClipboardAllowed(allowed: boolean) { clipboardAllowed = allowed; },
    get opened() { return opened; },
    get resize() { return resize; },
    setMode(next: LogViewerMode) { latest().props.onModeChange(next); harness.flush(); },
    get poll() { return timers.values().next().value; },
    get timerCount() { return timers.size; },
    setVisibility(visibilityState: DocumentVisibilityState) {
      document.visibilityState = visibilityState;
      document.dispatchEvent(new Event('visibilitychange'));
    },
    close() { mode = 'closed'; harness.flush(); },
    reopen() { mode = 'expanded'; harness.flush(); },
    get viewport() { return viewport; },
    harness,
    latest,
    button,
    visibleText,
    visibleError: () => textContent(treeNodes(latest()).find((node) => node.props?.role === 'alert')),
    filePicker: () => treeNodes(latest()).find((node) => node.props?.ariaLabel === 'logViewer.fileLabel')?.props,
    setPreviousFilterResult(result: typeof previousFilterResult) { previousFilterResult = result; },
  };
}

async function settle(harness: ReturnType<typeof createPanel>['harness']) {
  await settlePromises();
  harness.flush();
}

test('compact logs keep a single live reader, selected file, regex and level across size changes', async () => {
  const first = deferred<LogSnapshot>();
  const otherFile = deferred<LogSnapshot>();
  const next = deferred<LogSnapshot>();
  const panel = createPanel([first, otherFile, next]);
  first.resolve(makeSnapshot({ available_files: LOG_FILES }));
  await settle(panel.harness);

  const nodes = () => treeNodes(panel.latest());
  const levelPicker = () => nodes().find(node => node.props?.ariaLabel === 'logViewer.levelLabel');
  const search = () => nodes().find(node => node.props?.['aria-label'] === 'logViewer.search.placeholder');
  panel.filePicker()!.onChange!('archive.log');
  levelPicker()!.props!.onChange!('WARN');
  search()!.props!.onChange!({ target: { value: 'timed.out' } });
  panel.button('logViewer.search.regex')!.props!.onClick!();
  otherFile.resolve(makeArchiveSnapshot({ content: 't INFO timed out\nt WARN timed out\n  context\nt WARN ok' }));
  await settle(panel.harness);
  const viewport = panel.viewport!;
  const timer = panel.poll;
  assert.equal(panel.visibleText(), 't WARN timed out\n  context');
  panel.setMode('minimized');
  assert.equal(panel.viewport, viewport);
  assert.equal(panel.timerCount, 1);
  assert.equal(panel.poll, timer);
  assert.equal(panel.visibleText(), 't WARN timed out\n  context');
  assert.equal(panel.filePicker(), undefined);
  assert.equal(panel.button('logViewer.clearOutput'), undefined);

  panel.poll?.();
  panel.setMode('maximized');
  panel.setMode('minimized');
  panel.poll?.();
  assert.equal(panel.calls.length, 3);
  assert.deepEqual(panel.calls[2].slice(0, 3), ['archive.log', 200, 'archive-revision']);
  next.resolve(makeArchiveSnapshot({ content: 't INFO timed out\nt WARN timed-out again' }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 't WARN timed-out again');
  viewport.scrollHeight = 1220;
  panel.resize!();
  assert.equal(viewport.scrollTop, 1220);

  panel.latest().props.onFind();
  assert.equal(panel.filePicker()!.value, 'archive.log');
  assert.equal(levelPicker()!.props!.value, 'WARN');
  assert.equal(search()!.props!.value, 'timed.out');
  assert.equal(panel.searchInput.focusCount, 1);
  assert.equal(panel.button('logViewer.search.regex')!.props!['aria-pressed'], true);
  panel.button('logViewer.copyLogs')!.props!.onClick!();
  assert.deepEqual(panel.clipboard, ['t WARN timed-out again']);
  assert.equal(panel.calls.length, 3);
  panel.setMode('minimized');
  panel.close();
  assert.equal(panel.latest(), null);
  assert.equal(panel.timerCount, 0);
  assert.equal(panel.resize, undefined);
  timer?.();
  assert.equal(panel.calls.length, 3);
});

test('reading earlier entries freezes the rolling preview until returning to the latest snapshot', async () => {
  const first = deferred<LogSnapshot>();
  const next = deferred<LogSnapshot>();
  const panel = createPanel([first, next]);
  first.resolve(makeSnapshot());
  await settle(panel.harness);
  const viewport = panel.viewport!;
  const reader = () => treeNodes(panel.latest()).find(node => node.props?.className === 'log-viewer-content')!;
  viewport.scrollTop = 210;
  reader().props!.onScroll!({ currentTarget: viewport });
  panel.setMode('minimized');
  assert.equal(panel.resize, undefined);
  panel.poll?.();
  next.resolve(makeSnapshot({ content: 'newer tail\n', file_size: 75 }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'old line\n');
  panel.setMode('expanded');
  assert.equal(panel.viewport!.scrollTop, 210);
  panel.button('logViewer.copyLogs')!.props!.onClick!();
  assert.deepEqual(panel.clipboard, ['old line\n']);
  panel.button('logViewer.latest')!.props!.onClick!();
  assert.equal(panel.visibleText(), 'newer tail\n');
  assert.equal(viewport.scrollTop, viewport.scrollHeight);
  assert.equal(panel.calls.length, 2);

  panel.button('logViewer.follow')!.props!.onClick!();
  panel.setMode('maximized');
  viewport.clientHeight = 550;
  viewport.scrollTop = 350;
  reader().props!.onScroll!({ currentTarget: viewport });
  assert.equal(panel.button('logViewer.latest')?.props?.['aria-pressed'], false);
  viewport.scrollTop = 160;
  reader().props!.onScroll!({ currentTarget: viewport });
  viewport.scrollTop = 350;
  reader().props!.onScroll!({ currentTarget: viewport });
  assert.equal(panel.button('logViewer.follow')?.props?.['aria-pressed'], true);
});

const LOG_FILES: ManagedLogFile[] = [
  { log_file_path: '/tmp/cockpit-logs/app.log', log_file_name: 'app.log', file_size: 40, modified_at_ms: 1 },
  { log_file_path: '/tmp/cockpit-logs/archive.log', log_file_name: 'archive.log', file_size: 58, modified_at_ms: 2 },
];

function makeArchiveSnapshot(overrides: Partial<LogSnapshot> = {}): LogSnapshot {
  return makeSnapshot({
    ...LOG_FILES[1],
    file_identity: 'file-b',
    content: 'archive line\n',
    content_revision: 'archive-revision',
    available_files: LOG_FILES,
    ...overrides,
  });
}

test('switching log files hides the previous file and its actions until the selected file loads', async () => {
  const first = deferred<LogSnapshot>();
  const previousFileRefresh = deferred<LogSnapshot>();
  const failed = deferred<LogSnapshot>();
  const archive = deferred<LogSnapshot>();
  const sameFileRefresh = deferred<LogSnapshot>();
  const afterClear = deferred<LogSnapshot>();
  const panel = createPanel([first, previousFileRefresh, failed, archive, sameFileRefresh, afterClear]);
  first.resolve(makeSnapshot({ available_files: LOG_FILES }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'old line\n');

  panel.poll?.();
  panel.filePicker()?.onChange?.('archive.log');
  assert.equal(panel.filePicker()?.value, 'archive.log');
  assert.deepEqual(Array.from(panel.filePicker()!.options!, (option) => option.value), ['app.log', 'archive.log']);
  assert.equal(panel.calls.length, 2);
  assert.equal(panel.visibleText(), '');
  for (const action of ['logViewer.copyLogs', 'logViewer.copyPath', 'logViewer.clearOutput']) {
    assert.equal(panel.button(action)?.props?.disabled, true);
    panel.button(action)?.props?.onClick?.();
  }
  assert.deepEqual(panel.clipboard, []);

  previousFileRefresh.resolve(makeSnapshot({ available_files: LOG_FILES, content: 'late previous file line\n' }));
  await settle(panel.harness);
  assert.equal(panel.calls[2]?.[0], 'archive.log');
  assert.equal(panel.visibleText(), '');

  failed.reject(new Error('archive read failed'));
  await settle(panel.harness);
  assert.equal(panel.filePicker()?.value, 'archive.log');
  assert.equal(panel.visibleText(), '');
  assert.equal(panel.visibleError(), 'Error: archive read failed');
  assert.equal(panel.button('logViewer.copyLogs')?.props?.disabled, true);

  panel.poll?.();
  assert.equal(panel.calls[3]?.[0], 'archive.log');
  assert.equal(panel.calls[3]?.[3], undefined);
  archive.resolve(makeArchiveSnapshot());
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'archive line\n');
  panel.button('logViewer.copyLogs')?.props?.onClick?.();
  panel.button('logViewer.copyPath')?.props?.onClick?.();
  assert.deepEqual(panel.clipboard, ['archive line\n', '/tmp/cockpit-logs/archive.log']);

  panel.poll?.();
  assert.equal(panel.calls[4]?.[2], 'archive-revision');
  assert.equal(panel.visibleText(), 'archive line\n');
  sameFileRefresh.resolve(makeArchiveSnapshot({ content: null }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'archive line\n');

  panel.button('logViewer.clearOutput')?.props?.onClick?.();
  panel.harness.flush();
  panel.poll?.();
  assert.deepEqual(structuredClone(panel.calls[5]?.[3]), { file_identity: 'file-b', offset: 58 });
  afterClear.resolve(makeArchiveSnapshot({ content: '' }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), '');
});

test('a previous file filter result stays hidden after the selected file has loaded', async () => {
  const first = deferred<LogSnapshot>();
  const archive = deferred<LogSnapshot>();
  const panel = createPanel([first, archive]);
  first.resolve(makeSnapshot({ available_files: LOG_FILES }));
  await settle(panel.harness);

  panel.setPreviousFilterResult({ fileIdentity: 'file-a', content: 'old filtered line\n', loading: false });
  panel.filePicker()?.onChange?.('archive.log');
  panel.harness.flush();
  archive.resolve(makeArchiveSnapshot());
  await settle(panel.harness);
  assert.equal(panel.visibleText(), '');
  assert.equal(panel.button('logViewer.copyLogs')?.props?.disabled, true);

  panel.setPreviousFilterResult({ fileIdentity: 'file-b', content: 'archive filtered line\n', loading: false });
  assert.equal(panel.visibleText(), 'archive filtered line\n');
  assert.equal(panel.button('logViewer.copyLogs')?.props?.disabled, false);
});

test('a hidden log viewer waits for visibility and refreshes immediately on return', async () => {
  const first = deferred<LogSnapshot>();
  const returned = deferred<LogSnapshot>();
  const panel = createPanel([first, returned], 'hidden');
  assert.equal(panel.calls.length, 0);
  assert.equal(panel.timerCount, 0);

  panel.setVisibility('visible');
  assert.equal(panel.calls.length, 1);
  assert.equal(panel.timerCount, 1);
  first.resolve(makeSnapshot());
  await settle(panel.harness);

  const previousPoll = panel.poll;
  panel.setVisibility('hidden');
  assert.equal(panel.timerCount, 0);
  previousPoll?.();
  assert.equal(panel.calls.length, 1);

  panel.setVisibility('visible');
  assert.equal(panel.calls.length, 2);
  assert.equal(panel.calls[1]?.[2], 'revision-1');
  assert.equal(panel.timerCount, 1);
  returned.resolve(makeSnapshot({ content: 'returned\n' }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'returned\n');
  panel.harness.unmount();
  assert.equal(panel.timerCount, 0);
});

test('visibility changes queue one refresh after an in-flight read and discard it on close', async () => {
  const first = deferred<LogSnapshot>();
  const returned = deferred<LogSnapshot>();
  const panel = createPanel([first, returned]);

  panel.setVisibility('hidden');
  panel.setVisibility('visible');
  panel.setVisibility('hidden');
  panel.setVisibility('visible');
  assert.equal(panel.calls.length, 1);
  assert.equal(panel.timerCount, 1);

  first.resolve(makeSnapshot());
  await settle(panel.harness);
  assert.equal(panel.calls.length, 2);

  panel.setVisibility('hidden');
  panel.setVisibility('visible');
  panel.close();
  returned.resolve(makeSnapshot());
  await settle(panel.harness);
  panel.setVisibility('hidden');
  panel.setVisibility('visible');
  assert.equal(panel.calls.length, 2);
  assert.equal(panel.timerCount, 0);
});

test('clearing a log forwards the file boundary and keeps it across appends', async () => {
  const first = deferred<LogSnapshot>();
  const appended = deferred<LogSnapshot>();
  const appendedAgain = deferred<LogSnapshot>();
  const panel = createPanel([first, appended, appendedAgain]);

  first.resolve(makeSnapshot());
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'old line\n');

  panel.button('logViewer.clearOutput')?.props?.onClick?.();
  panel.harness.flush();
  assert.equal(panel.visibleText(), '');

  panel.poll?.();
  panel.harness.flush();
  assert.equal(panel.calls.length, 2);
  assert.deepEqual(structuredClone(panel.calls[1]?.[3]), { file_identity: 'file-a', offset: 40 });

  appended.resolve(makeSnapshot({ content: 'new line\n', content_revision: 'revision-2', file_size: 49 }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'new line\n');

  panel.setVisibility('hidden');
  panel.setVisibility('visible');
  panel.harness.flush();
  assert.deepEqual(structuredClone(panel.calls[2]?.[3]), { file_identity: 'file-a', offset: 40 });
  appendedAgain.resolve(makeSnapshot({ content: 'new line\nnewer line\n', content_revision: 'revision-3', file_size: 60 }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'new line\nnewer line\n');
});

test('a snapshot already in flight when clear is clicked cannot restore old content', async () => {
  const first = deferred<LogSnapshot>();
  const stale = deferred<LogSnapshot>();
  const fresh = deferred<LogSnapshot>();
  const panel = createPanel([first, stale, fresh]);

  first.resolve(makeSnapshot());
  await settle(panel.harness);
  panel.poll?.();
  panel.harness.flush();
  assert.equal(panel.calls.length, 2);

  panel.button('logViewer.clearOutput')?.props?.onClick?.();
  panel.harness.flush();
  stale.resolve(makeSnapshot({ content: 'old line\nin flight\n', content_revision: 'revision-stale' }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), '');

  panel.poll?.();
  panel.harness.flush();
  fresh.resolve(makeSnapshot({ content: 'fresh line\n', content_revision: 'revision-fresh', file_size: 51 }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'fresh line\n');
});

test('a rotated or truncated file is read normally after a clear boundary', async () => {
  for (const next of [
    makeSnapshot({ file_identity: 'file-b', file_size: 3, content: 'replacement\n' }),
    makeSnapshot({ file_identity: 'file-a', file_size: 3, content: 'after truncate\n' }),
  ]) {
    const first = deferred<LogSnapshot>();
    const update = deferred<LogSnapshot>();
    const afterRotation = deferred<LogSnapshot>();
    const panel = createPanel([first, update, afterRotation]);
    first.resolve(makeSnapshot());
    await settle(panel.harness);
    panel.button('logViewer.clearOutput')?.props?.onClick?.();
    panel.harness.flush();
    panel.poll?.();
    panel.harness.flush();
    update.resolve(next);
    await settle(panel.harness);
    assert.equal(panel.visibleText(), next.content);
    panel.poll?.();
    assert.equal(panel.calls[2]?.[3], undefined);
    afterRotation.resolve(next);
    await settle(panel.harness);
  }
});

test('the byte limit notice persists for a content revision that has not changed', async () => {
  const first = deferred<LogSnapshot>();
  const unchanged = deferred<LogSnapshot>();
  const panel = createPanel([first, unchanged]);
  first.resolve(makeSnapshot({ preview_truncated: true }));
  await settle(panel.harness);
  const notice = () => textContent(panel.harness.flush()).includes('logViewer.previewTruncated');
  assert.ok(notice());
  panel.poll?.();
  panel.harness.flush();
  unchanged.resolve(makeSnapshot({ content: null, preview_truncated: null }));
  await settle(panel.harness);
  assert.ok(notice());
  assert.equal(panel.visibleText(), 'old line\n');
  panel.close();
});

test('invalid filters never take focus from the workbench, and clear restores matching and copying', async () => {
  const first = deferred<LogSnapshot>();
  const panel = createPanel([first]);
  first.resolve(makeSnapshot());
  await settle(panel.harness);
  const search = () => treeNodes(panel.latest()).find(node =>
    node.props?.['aria-label'] === 'logViewer.search.placeholder')!.props!;
  search().onChange!({ target: { value: 'missing' } });
  assert.match(textContent(panel.latest()), /logViewer.noMatches/);
  panel.button('logViewer.search.regex')!.props!.onClick!();
  search().onChange!({ target: { value: '[' } });
  assert.equal(panel.visibleError(), 'logViewer.search.errors.invalidRegex');
  assert.equal(panel.searchInput.focusCount, 0);
  assert.equal(panel.button('logViewer.copyLogs')!.props!.disabled, true);
  panel.setMode('minimized');
  assert.equal(panel.visibleError(), 'logViewer.search.errors.invalidRegex');
  panel.setMode('expanded');
  panel.button('common.clear')!.props!.onClick!();
  assert.equal(panel.visibleError(), '');
  assert.equal(panel.visibleText(), 'old line\n');
  assert.equal(panel.searchInput.focusCount, 1);

  panel.setClipboardAllowed(false);
  panel.button('logViewer.copyPath')!.props!.onClick!();
  await settle(panel.harness);
  assert.equal(panel.visibleError(), 'common.copyFailed');
  panel.setClipboardAllowed(true);
  panel.button('logViewer.copyPath')!.props!.onClick!();
  await settle(panel.harness);
  assert.equal(panel.visibleError(), '');
  assert.deepEqual(panel.clipboard, ['/tmp/cockpit-logs/app.log']);
  panel.button('logViewer.openDirectory')!.props!.onClick!();
  assert.equal(panel.opened, 1);
});

test('line limit and manual refresh apply to the live file after a compact view', async () => {
  const reads = Array.from({ length: 4 }, () => deferred<LogSnapshot>());
  const panel = createPanel([...reads]);
  reads[0].resolve(makeSnapshot());
  await settle(panel.harness);
  const limit = () => treeNodes(panel.latest()).find(node =>
    node.props?.['aria-label'] === 'logViewer.lineLimit')!.props!;
  assert.equal(limit().value, '200');
  for (const [index, value, expected] of [[1, '3', 20], [2, '9900', 5000]] as const) {
    limit().onChange!({ target: { value } });
    limit().onBlur!();
    assert.equal(limit().value, String(expected));
    assert.equal(panel.calls[index][1], expected);
    assert.equal(panel.calls[index][2], undefined);
    reads[index].resolve(makeSnapshot({ line_limit: expected }));
    await settle(panel.harness);
  }
  limit().onChange!({ target: { value: '' } });
  limit().onBlur!();
  panel.setMode('minimized');
  panel.setMode('expanded');
  assert.equal(limit().value, '5000');
  panel.button('common.refresh')!.props!.onClick!();
  assert.equal(panel.calls.length, 4);
  assert.equal(panel.calls[3][1], 5000);
  assert.equal(panel.calls[3][2], undefined);
  reads[3].reject(new Error('could not refresh'));
  await settle(panel.harness);
  assert.equal(panel.visibleError(), 'Error: could not refresh');
  assert.equal(panel.visibleText(), 'old line\n');
  assert.equal(panel.button('common.refresh')!.props!.disabled, false);
});

test('a held preview never survives a file change or gets copied as a different file', async () => {
  const first = deferred<LogSnapshot>();
  const next = deferred<LogSnapshot>();
  const archive = deferred<LogSnapshot>();
  const panel = createPanel([first, next, archive]);
  first.resolve(makeSnapshot({ available_files: LOG_FILES }));
  await settle(panel.harness);
  panel.button('logViewer.follow')!.props!.onClick!();
  panel.harness.flush();
  panel.poll?.();
  next.resolve(makeSnapshot({ content: 'live tail', available_files: LOG_FILES }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'old line\n');
  panel.filePicker()!.onChange!('archive.log');
  assert.equal(panel.visibleText(), '');
  assert.equal(panel.button('logViewer.copyLogs')?.props?.disabled, true);
  archive.resolve(makeArchiveSnapshot());
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'archive line\n');
  assert.equal(panel.button('logViewer.follow')?.props?.['aria-pressed'], true);
  panel.button('logViewer.copyLogs')!.props!.onClick!();
  assert.deepEqual(panel.clipboard, ['archive line\n']);
});

test('reopening retains file choices if the selected archive is no longer readable', async () => {
  const first = deferred<LogSnapshot>();
  const archive = deferred<LogSnapshot>();
  const missing = deferred<LogSnapshot>();
  const recovered = deferred<LogSnapshot>();
  const panel = createPanel([first, archive, missing, recovered]);
  first.resolve(makeSnapshot({ available_files: LOG_FILES }));
  await settle(panel.harness);
  panel.filePicker()!.onChange!('archive.log');
  panel.harness.flush();
  archive.resolve(makeArchiveSnapshot());
  await settle(panel.harness);
  panel.close();
  panel.reopen();
  assert.equal(panel.calls[2][0], 'archive.log');
  missing.reject(new Error('archive not found'));
  await settle(panel.harness);
  assert.match(panel.visibleError(), /archive not found/);
  assert.equal(panel.filePicker()!.disabled, false);
  assert.ok(panel.filePicker()!.options!.some(option => option.value === 'app.log'));
  panel.filePicker()!.onChange!('app.log');
  assert.equal(panel.visibleText(), '');
  recovered.resolve(makeSnapshot({ content: 'current log' }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'current log');
  assert.equal(panel.visibleError(), '');
});
