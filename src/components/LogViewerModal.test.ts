import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { LogSnapshot, ManagedLogFile } from '../services/logService';
import type { LogViewerMode } from './LogViewerModal';

type LogViewport = { scrollTop: number; scrollHeight: number; clientHeight: number };

type TreeNode = {
  type?: unknown;
  props?: {
    children?: unknown;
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
  return [node, ...treeNodes(node.props?.children)];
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
  const icons = Object.fromEntries(
    ['Copy', 'FileText', 'FolderOpen', 'Minus', 'RefreshCw', 'X'].map((name) => [name, () => null]),
  );
  const harness = loadHookModule(new URL('./LogViewerModal.tsx', import.meta.url), {
    './SingleSelectDropdown': { SingleSelectDropdown: () => null },
    '../hooks/useLogContentFilter': {
      useLogContentFilter: (_open: boolean, options: { content: string }, fileIdentity?: string) => previousFilterResult ?? ({
        content: options.content,
        fileIdentity,
        error: null,
        loading: false,
      }),
    },
    '../hooks/useEscClose': { useEscClose: () => {} },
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
    'lucide-react': icons,
    '../services/logService': {
      getLogSnapshot: readSnapshot,
      openLogDirectory: async () => {},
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
    navigator: { clipboard: { writeText: async (value: string) => { clipboard.push(value); } } },
  });

  let mode: LogViewerMode = 'expanded';
  let viewport: LogViewport | null = null;
  const render = () => {
    const tree = harness.exports.LogViewerModal({ mode, onModeChange: (next: LogViewerMode) => { mode = next; } });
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
    node.type === 'button' && textContent(node.props?.children).includes(label),
  );
  const visibleText = () => {
    const pre = treeNodes(latest()).find((node) => node.type === 'pre');
    return textContent(pre);
  };

  return {
    calls,
    clipboard,
    get poll() { return timers.values().next().value; },
    get timerCount() { return timers.size; },
    setVisibility(visibilityState: DocumentVisibilityState) {
      document.visibilityState = visibilityState;
      document.dispatchEvent(new Event('visibilitychange'));
    },
    close() { mode = 'closed'; harness.flush(); },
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

test('minimizing logs pauses polling and restores the file, filters and scroll position', async () => {
  const first = deferred<LogSnapshot>();
  const otherFile = deferred<LogSnapshot>();
  const restored = deferred<LogSnapshot>();
  const panel = createPanel([first, otherFile, restored]);
  const file = 'previous.log';
  const files = [{ log_file_name: file, log_file_path: `/tmp/cockpit-logs/${file}`, file_size: 40, modified_at_ms: 1 }];
  first.resolve(makeSnapshot({ available_files: files }));
  await settle(panel.harness);

  const nodes = () => treeNodes(panel.latest());
  const filePicker = () => nodes().find((node) => node.props?.ariaLabel === 'logViewer.fileLabel');
  const levelPicker = () => nodes().find((node) => node.props?.ariaLabel === 'logViewer.levelLabel');
  const search = () => nodes().find((node) => node.props?.['aria-label'] === 'logViewer.search.placeholder');
  filePicker()!.props!.onChange!(file);
  levelPicker()!.props!.onChange!('WARN');
  search()!.props!.onChange!({ target: { value: 'timed.out' } });
  panel.button('logViewer.search.regex')!.props!.onClick!();
  otherFile.resolve(makeSnapshot({ log_file_name: file, available_files: files }));
  await settle(panel.harness);
  const reader = nodes().find((node) => node.props?.className === 'log-viewer-content');
  const viewport = panel.viewport!;
  viewport.scrollTop = 210;
  reader!.props!.onScroll!({ currentTarget: viewport });

  const lastPoll = panel.poll;
  nodes().find((node) => node.props?.['aria-label'] === 'common.windowMinimize')!.props!.onClick!();
  const floatingButton = panel.latest() as TreeNode;
  assert.equal(floatingButton.type, 'button');
  assert.equal(panel.viewport, null);
  assert.equal(panel.timerCount, 0);
  lastPoll?.();
  assert.equal(panel.calls.length, 2);

  floatingButton.props!.onClick!();
  assert.equal(filePicker()!.props!.value, file);
  assert.equal(levelPicker()!.props!.value, 'WARN');
  assert.equal(search()!.props!.value, 'timed.out');
  assert.equal(panel.button('logViewer.search.regex')!.props!['aria-pressed'], true);
  assert.notEqual(panel.viewport, viewport);
  assert.equal(panel.viewport!.scrollTop, 210);
  assert.equal(panel.calls.length, 3);
  assert.equal(panel.calls[2][0], file);
  restored.resolve(makeSnapshot({ log_file_name: file, available_files: files, content: 'later line\n' }));
  await settle(panel.harness);
  assert.equal(panel.viewport!.scrollTop, 210);
  panel.close();
  assert.equal(panel.latest(), null);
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
  for (const action of ['复制 日志', '复制 文件位置', '清空']) {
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
  assert.equal(panel.button('复制 日志')?.props?.disabled, true);

  panel.poll?.();
  assert.equal(panel.calls[3]?.[0], 'archive.log');
  assert.equal(panel.calls[3]?.[3], undefined);
  archive.resolve(makeArchiveSnapshot());
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'archive line\n');
  panel.button('复制 日志')?.props?.onClick?.();
  panel.button('复制 文件位置')?.props?.onClick?.();
  assert.deepEqual(panel.clipboard, ['archive line\n', '/tmp/cockpit-logs/archive.log']);

  panel.poll?.();
  assert.equal(panel.calls[4]?.[2], 'archive-revision');
  assert.equal(panel.visibleText(), 'archive line\n');
  sameFileRefresh.resolve(makeArchiveSnapshot({ content: null }));
  await settle(panel.harness);
  assert.equal(panel.visibleText(), 'archive line\n');

  panel.button('清空')?.props?.onClick?.();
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
  assert.equal(panel.button('复制 日志')?.props?.disabled, true);

  panel.setPreviousFilterResult({ fileIdentity: 'file-b', content: 'archive filtered line\n', loading: false });
  assert.equal(panel.visibleText(), 'archive filtered line\n');
  assert.equal(panel.button('复制 日志')?.props?.disabled, false);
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

  panel.button('清空')?.props?.onClick?.();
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

  panel.button('清空')?.props?.onClick?.();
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
    panel.button('清空')?.props?.onClick?.();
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
