import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { LogSnapshot } from '../services/logService';

type TreeNode = {
  type?: unknown;
  props?: { children?: unknown; onClick?: () => void };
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
    line_limit: 200,
    file_size: 40,
    modified_at_ms: 1,
    available_files: [],
    ...overrides,
  };
}

function createPanel(reads: Array<ReturnType<typeof deferred<LogSnapshot>>>) {
  const calls: unknown[][] = [];
  let poll: (() => void) | undefined;
  const readSnapshot = async (...args: unknown[]) => {
    calls.push(args);
    const next = reads.shift();
    assert.ok(next, `unexpected log snapshot read ${calls.length}`);
    return next.promise;
  };
  const icons = Object.fromEntries(
    ['Copy', 'FileText', 'FolderOpen', 'RefreshCw', 'X'].map((name) => [name, () => null]),
  );
  const harness = loadHookModule(new URL('./LogViewerModal.tsx', import.meta.url), {
    './SingleSelectDropdown': { SingleSelectDropdown: () => null },
    '../hooks/useLogContentFilter': {
      useLogContentFilter: (_open: boolean, options: { content: string }) => ({
        content: options.content,
        error: null,
        loading: false,
      }),
    },
    '../hooks/useEscClose': { useEscClose: () => {} },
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
    window: {
      setInterval: (callback: () => void) => {
        poll = callback;
        return 1;
      },
      clearInterval: () => {},
    },
    navigator: { clipboard: { writeText: async () => {} } },
  });

  const render = () => harness.exports.LogViewerModal({ open: true, onClose: () => {} });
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
    get poll() { return poll; },
    harness,
    button,
    visibleText,
  };
}

async function settle(harness: ReturnType<typeof createPanel>['harness']) {
  await settlePromises();
  harness.flush();
}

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

  panel.poll?.();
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
