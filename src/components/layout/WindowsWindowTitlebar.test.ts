import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

type TreeNode = {
  type?: unknown;
  props?: {
    children?: unknown;
    title?: string;
    'aria-label'?: string;
    onClick?: () => void;
  };
};

function treeNodes(tree: unknown): TreeNode[] {
  if (Array.isArray(tree)) return tree.flatMap(treeNodes);
  if (tree == null || typeof tree !== 'object') return [];
  const node = tree as TreeNode;
  return [node, ...treeNodes(node.props?.children)];
}

function buttons(tree: unknown): TreeNode[] {
  return treeNodes(tree).filter((node) => node.type === 'button');
}

function createHarness(options: { failCurrentWindow?: boolean } = {}) {
  const calls: string[] = [];
  let maximized = false;
  let isMaximizedCalls = 0;
  let resizeHandler: (() => void) | undefined;
  let subscribed = 0;
  let unsubscribed = 0;
  let subscriptionOptions: unknown;

  const currentWindow = {
    label: 'main',
    isMaximized: async () => {
      isMaximizedCalls += 1;
      return maximized;
    },
    minimize: async () => { calls.push('minimize'); },
    toggleMaximize: async () => { calls.push('toggleMaximize'); },
    close: async () => { calls.push('close'); },
  };

  const harness = loadHookModule(new URL('./WindowsWindowTitlebar.tsx', import.meta.url), {
    '@tauri-apps/api/event': { TauriEvent: { WINDOW_RESIZED: 'tauri://resize' } },
    '@tauri-apps/api/window': {
      getCurrentWindow: () => {
        if (options.failCurrentWindow) throw new Error('Tauri window unavailable');
        return currentWindow;
      },
    },
    'react-i18next': {
      useTranslation: () => ({ t: (key: string) => key }),
    },
    '../../utils/tauriEventListener': {
      subscribeTauriEvent: (_eventName: string, handler: () => void, subscribeOptions: unknown) => {
        subscribed += 1;
        subscriptionOptions = subscribeOptions;
        resizeHandler = handler;
        return () => { unsubscribed += 1; };
      },
    },
  });

  return {
    harness,
    calls,
    setMaximized: (value: boolean) => { maximized = value; },
    triggerResize: () => resizeHandler?.(),
    get isMaximizedCalls() { return isMaximizedCalls; },
    get subscribed() { return subscribed; },
    get unsubscribed() { return unsubscribed; },
    get subscriptionOptions() { return subscriptionOptions; },
  };
}

test('Windows titlebar renders localized window controls and drives the current window', async () => {
  const state = createHarness();
  let tree = state.harness.render(() => state.harness.exports.WindowsWindowTitlebar());
  await settlePromises();
  tree = state.harness.flush();

  const markup = renderToStaticMarkup(tree);
  assert.match(markup, /class="windows-window-titlebar"/);
  assert.match(markup, /data-tauri-drag-region/);

  let controls = buttons(tree);
  assert.equal(controls.length, 3);
  assert.deepEqual(
    controls.map((button) => button.props?.title),
    ['common.windowMinimize', 'common.windowMaximize', 'common.close'],
  );
  assert.deepEqual(
    controls.map((button) => button.props?.['aria-label']),
    ['common.windowMinimize', 'common.windowMaximize', 'common.close'],
  );
  assert.equal(state.subscribed, 1);
  assert.equal(
    (state.subscriptionOptions as { target?: { kind?: string; label?: string } })?.target?.kind,
    'Window',
  );
  assert.equal(
    (state.subscriptionOptions as { target?: { kind?: string; label?: string } })?.target?.label,
    'main',
  );

  controls[0].props?.onClick?.();
  controls[1].props?.onClick?.();
  controls[2].props?.onClick?.();
  assert.deepEqual(state.calls, ['minimize', 'toggleMaximize', 'close']);

  assert.equal(state.isMaximizedCalls, 1);
  state.setMaximized(true);
  for (let i = 0; i < 5; i += 1) {
    state.triggerResize();
  }
  assert.equal(state.isMaximizedCalls, 1);
  await new Promise((resolve) => setTimeout(resolve, 110));
  await settlePromises();
  assert.equal(state.isMaximizedCalls, 2);
  tree = state.harness.flush();
  controls = buttons(tree);
  assert.equal(controls[1].props?.title, 'common.windowRestore');
  assert.equal(controls[1].props?.['aria-label'], 'common.windowRestore');

  state.harness.unmount();
  assert.equal(state.unsubscribed, 1);
});

test('Windows titlebar stays inert when the Tauri window handle is unavailable', () => {
  const state = createHarness({ failCurrentWindow: true });
  const tree = state.harness.render(() => state.harness.exports.WindowsWindowTitlebar());
  const controls = buttons(tree);

  assert.equal(controls.length, 3);
  assert.equal(state.subscribed, 0);
  assert.doesNotThrow(() => {
    controls.forEach((button) => button.props?.onClick?.());
  });
  assert.deepEqual(state.calls, []);
});
