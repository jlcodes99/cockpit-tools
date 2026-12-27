import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function elements(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(elements);
  if (!tree?.props) return [];
  return [tree, ...elements(tree.props.children)];
}

function setup({ ready = true, seen = false, remote = false } = {}) {
  const events: string[] = [];
  const hydration = deferred<void>();
  const result = deferred<void>();
  let resolved = true;
  let showChoice = false;
  let replay = false;
  let open = false;
  let writes = 0;
  const hook = loadHookModule(new URL('./WorkspaceWelcome.tsx', import.meta.url), {
    '../layout/InterfaceLayout': { useInterfaceLayout: () => ({ resolved, showChoice }) },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => seen ? '1' : null },
    '../../utils/durableUiSettings': {
      WORKSPACE_GUIDE_KEY: 'seen',
      areDurableUiSettingsHydrated: () => ready,
      hydrateDurableUiSettings: () => hydration.promise,
      saveDurableUiSetting: (key: string, value: string) => {
        assert.deepEqual([key, value], ['seen', '1']);
        writes++;
        return result.promise;
      },
    },
    '../../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    './workspaceShortcuts': { jumpShortcut: 'Ctrl K' },
    './WorkspaceMark': { WorkspaceMark: 'img' },
    './WorkspaceProvider': {
      useWorkspace: () => ({
        guideRequested: replay, requestGuide: (show: boolean) => { replay = show; },
        setView: (view: string) => events.push(view),
        openPageLink: (page: string, key: string) => events.push(page + '/' + key),
      }),
    },
  });
  const props = {
    remote, onNavigate: (page: string) => events.push(page),
    onClose: () => events.push('close'),
  };
  const dialog = { showModal() { open = true; }, close() { open = false; } };
  const nodes = () => elements(hook.flush());
  const button = (name: string) => nodes().find(item => item.props.className?.split(' ').includes(name))?.props;
  return {
    events, hydration, result, unmount: hook.unmount, flush: hook.flush, nodes, button,
    resolveLayout: (value: boolean, choosing = false) => { resolved = value; showChoice = choosing; },
    status: () => ({ open, writes }),
    seen: () => { seen = true; }, replay: () => { replay = true; },
    visit: () => hook.render(() => hook.exports.WorkspaceWelcome(props)),
    start: () => hook.render(() => {
      const tree = hook.exports.WorkspaceTour({ ...props, seen });
      tree.props.ref.current = dialog;
      return tree;
    }),
    next: () => button('btn-primary').onClick(),
  };
}

test('the workspace tour waits for the interface decision without blocking a manual replay', t => {
  const app = setup();
  t.after(app.unmount);
  app.resolveLayout(false);
  assert.equal(app.visit(), null);
  app.resolveLayout(true, true);
  assert.equal(app.flush(), null);
  app.resolveLayout(true);
  assert.equal(app.flush().props.seen, false);
  app.resolveLayout(false);
  app.replay();
  assert.equal(app.flush().props.seen, false);
});

test('a cold launch waits for real guide history, and a returning user can replay it', async t => {
  const app = setup({ ready: false });
  t.after(app.unmount);
  assert.equal(app.visit(), null);
  app.seen();
  app.hydration.resolve();
  await settlePromises();
  assert.equal(app.flush(), null);
  app.replay();
  assert.equal(app.flush().props.seen, true);
  app.flush().props.onClose();
  assert.equal(app.flush(), null);
});

test('the first visit opens on both cold and hydrated launches and closes only on request', async t => {
  for (const ready of [true, false]) {
    const app = setup({ ready });
    t.after(app.unmount);
    app.visit();
    app.hydration.resolve();
    await settlePromises();
    assert.equal(app.flush().props.seen, false);
    app.seen();
    // A preference notification can precede the completion callback.
    assert.ok(app.flush());
    app.flush().props.onClose();
    assert.equal(app.flush(), null);
  }
});

test('replay covers the three workspace steps and returns to the open page without writing', t => {
  const app = setup({ seen: true });
  t.after(app.unmount);
  app.start();
  for (let step = 0; step < 3; step++) {
    assert.equal(app.nodes().filter(item => item.props['aria-current'] === 'step').length, 1);
    assert.equal(app.button('workspace-tour-return'), undefined);
    app.next();
  }
  assert.deepEqual(app.events, ['close']);
  assert.equal(app.status().writes, 0);
});

test('finish goes to the workspace once after one acknowledged save, and skip preserves the open page', async () => {
  for (const skip of [false, true]) {
    const app = setup();
    app.start();
    assert.equal(app.status().open, true);
    if (skip) app.button('workspace-tour-skip').onClick();
    else { app.next(); app.next(); app.next(); app.next(); }
    assert.deepEqual(app.events, []);
    assert.equal(app.status().writes, 1);
    app.result.resolve();
    await settlePromises();
    assert.deepEqual(app.events, skip ? ['close'] : ['close', 'home', 'dashboard']);
    app.unmount();
    assert.equal(app.status().open, false);
  }
});

test('a failed write keeps the error visible without trapping the user', async t => {
  const app = setup();
  t.after(app.unmount);
  app.start();
  app.button('workspace-tour-skip').onClick();
  app.result.reject(new Error('disk unavailable'));
  await settlePromises();
  assert.ok(app.nodes().some(node => node.props.role === 'alert'));
  assert.deepEqual(app.events, []);
  app.button('workspace-tour-skip').onClick();
  assert.deepEqual(app.events, ['close']);
});

test('remote tour offers only supported navigation', async t => {
  const app = setup({ remote: true });
  t.after(app.unmount);
  app.start();
  assert.equal(app.button('workspace-tour-step'), undefined);
  assert.equal(app.button('workspace-tour-return'), undefined);
  app.next();
  app.result.resolve();
  await settlePromises();
  assert.deepEqual(app.events, ['close']);
});
