import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import { workspacePageTargets } from './workspaceNavigation';
import type { JumpTarget } from './WorkspaceJump';
import * as visits from './workspaceVisits';
import type { WorkspaceLink } from './WorkspaceProvider';

test('only the current platform supplies top and More links, in its registered order', () => {
  let page = '';
  const link = (key: string) => ({ key, icon: null, active: false, label: key, open: () => { page = key; } });
  const entries = new Map<'codex' | 'claude_manager' | 'settings', WorkspaceLink[]>([
    ['codex', [link('instances'), link('overview'), link('top-layout')]],
    ['claude_manager', [link('cli')]],
    ['settings', [link('appearance')]],
  ]);
  const codex = workspacePageTargets('codex', 'Codex', entries);
  assert.deepEqual(codex.map(item => item.id), ['codex:instances', 'codex:overview', 'codex:top-layout']);
  codex[2].open();
  assert.equal(page, 'top-layout');
  assert.equal(workspacePageTargets('claude-cli', 'Claude', entries)[0].label, 'cli');
  assert.deepEqual(workspacePageTargets('dashboard', 'Workspace', entries), []);
  assert.equal(workspacePageTargets('settings', 'Settings', entries)[0].label, 'appearance');
});

test('search shortcuts leave active dialogs, composition and mounted background pages alone', () => {
  const history: string[] = [];
  let modal = false;
  let searchVisible = true;
  const shortcuts = loadHookModule(new URL('./workspaceShortcuts.ts', import.meta.url), {}, {
    document: {
      querySelectorAll: (selector: string) => selector.includes('dialog[') ? [{ getClientRects: () => modal ? [1] : [] }] : [
        { getClientRects: () => [], focus: () => assert.fail('hidden input focused') },
        { getClientRects: () => searchVisible ? [1] : [], focus: () => history.push('focus'), select: () => history.push('select') },
      ],
    },
  }).exports;
  const key = (name: string, extra: Partial<KeyboardEvent> = {}) =>
    shortcuts.handleWorkspaceShortcut({ key: name, ctrlKey: true, preventDefault: () => history.push('cancel'), ...extra },
      () => history.push('jump'));
  key('k', { isComposing: true });
  key('k', { ctrlKey: false });
  key('k', { defaultPrevented: true });
  key('k', { shiftKey: true });
  key('f', { altKey: true });
  modal = true;
  key('k');
  key('f');
  assert.deepEqual(history, []);
  modal = false;
  key('k', { metaKey: true, ctrlKey: false });
  key('f');
  searchVisible = false;
  key('f');
  assert.deepEqual(history, ['cancel', 'jump', 'cancel', 'focus', 'select']);
});

test('platform tab keys wrap and respect reading direction without activating an action', () => {
  let direction = 'ltr';
  const shortcuts = loadHookModule(new URL('./workspaceShortcuts.ts', import.meta.url), {}, {
    getComputedStyle: () => ({ direction }),
  }).exports;
  let active = 0;
  const tabs = [0, 1, 2].map(index => ({ focus: () => { active = index; } }));
  const key = (key: string, target = tabs[active]) => shortcuts.focusWorkspaceTab({
    key, nativeEvent: {}, currentTarget: { querySelectorAll: () => tabs }, target, preventDefault: () => {},
  });
  key('ArrowLeft');
  assert.equal(active, 2);
  key('ArrowRight');
  assert.equal(active, 0);
  direction = 'rtl';
  key('ArrowRight');
  assert.equal(active, 2);
  key('Home');
  assert.equal(active, 0);
  key('End');
  key('ArrowLeft', { focus: () => assert.fail('unrelated action') });
  assert.equal(active, 2);
});

function jumpFixture(allowAccountSearch: boolean, active?: string) {
  const log: string[] = [];
  const hook = loadHookModule(new URL('./WorkspaceJump.tsx', import.meta.url), {
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    '../../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    './workspaceVisits': { ...visits, recordWorkspaceVisit: (_: string, id: string) => log.push('visit:' + id) },
  }, { document: { getElementById: () => null } });
  const targets: JumpTarget[] = ['Providers', 'Sessions', 'Instances'].map(label => ({
    id: label, group: 'Codex', label, active: active === label, icon: null, open: () => log.push(label),
  }));
  const readInput = (tree: any) => tree.props.children[0].props.children[1].props;
  const dialog = { showModal: () => log.push('opened'), close: () => log.push('closed') };
  hook.render(() => {
    const tree = hook.exports.WorkspaceJump({
      targets, scope: active ? 'local' : undefined, onClose: () => log.push('dismiss'),
      onSearch: allowAccountSearch ? (query: string) => log.push('search:' + query) : undefined,
    });
    tree.props.ref.current = dialog;
    readInput(tree).ref.current = { focus: () => log.push('focus') };
    return tree;
  });
  return {
    log,
    type: (value: string) => readInput(hook.flush()).onChange({ target: { value } }),
    key: (key: string, isComposing = false) => readInput(hook.flush()).onKeyDown({
      key, nativeEvent: { isComposing }, preventDefault: () => {},
    }),
    cancel: () => hook.flush().props.onCancel({ preventDefault: () => {} }),
    unmount: hook.unmount,
  };
}

test('the jump dialog selects by keyboard, ignores IME submission, and closes before opening its target', () => {
  const menu = jumpFixture(true);
  assert.deepEqual(menu.log, ['opened', 'focus']);
  menu.key('ArrowUp');
  menu.key('Enter', true);
  assert.equal(menu.log.length, 2);
  menu.key('Enter');
  assert.deepEqual(menu.log.slice(2), ['closed', 'dismiss', 'Instances']);
  menu.unmount();
  const next = jumpFixture(true);
  next.type('  Codex sEss  ');
  next.key('Enter');
  assert.equal(next.log[next.log.length - 1], 'Sessions');
  next.unmount();
});

test('only local sessions forward an unmatched query to the account list', () => {
  const local = jumpFixture(true);
  local.type('  team @example.test   ');
  local.key('Enter');
  assert.equal(local.log[local.log.length - 1], 'search:team @example.test');
  local.unmount();
  const remote = jumpFixture(false);
  remote.type('  team @example.test   ');
  remote.key('ArrowDown');
  remote.key('Enter');
  remote.cancel();
  remote.unmount();
  assert.deepEqual(remote.log, ['opened', 'focus', 'dismiss', 'closed']);
});

test('cold tool links wait for page initialization, then use the latest registration exactly once', async t => {
  const pageLinks = { current: new Map() };
  const requestedLink: { current: { owner: string; key: string } | null } = {
    current: { owner: 'claude_manager', key: 'instances' },
  };
  const context = { pageLinks, requestedLink };
  const react: Record<string, unknown> = { createContext: () => ({}), useContext: () => context };
  const hook = loadHookModule(new URL('./WorkspaceProvider.tsx', import.meta.url), {
    react,
    '../../hooks/useDurableUiSetting': {},
    '../../utils/durableUiSettings': {},
    '../../stores/useRemoteEnvironmentStore': {},
    '../layout/useSideNavEntries': {},
  }, { queueMicrotask });
  Object.assign(react, hook.hooks);
  t.after(hook.unmount);
  const opened: string[] = [];
  const link = (key: string, label: string) => ({ key, label, active: false, icon: null, open: () => opened.push(label) });
  let links = [link('instances', 'stale')];
  hook.render(() => hook.exports.useWorkspacePageLinks('claude_manager', links));
  links = [link('instances', 'current')];
  hook.flush();
  // Page-local effects may still choose the default tab on mount.
  assert.deepEqual(opened, []);
  await Promise.resolve();
  assert.deepEqual(opened, ['current']);
  assert.equal(requestedLink.current, null);
  hook.replayEffects();
  await Promise.resolve();
  assert.deepEqual(opened, ['current']);
  requestedLink.current = { owner: 'claude_manager', key: 'instances' };
  links = [link('instances', 'abandoned')];
  hook.flush();
  requestedLink.current = { owner: 'settings', key: 'general' };
  await Promise.resolve();
  assert.deepEqual(opened, ['current']);
  assert.equal(requestedLink.current?.owner, 'settings');
});

test('selecting the current entry does not build a habit, but changing tabs counts once', () => {
  const same = jumpFixture(false, 'Providers');
  same.key('Enter');
  assert.equal(same.log.some(event => event.startsWith('visit:')), false);
  same.unmount();
  const change = jumpFixture(false, 'Providers');
  change.key('ArrowDown');
  change.key('Enter');
  assert.deepEqual(change.log.filter(event => event.startsWith('visit:')), ['visit:Sessions']);
  change.unmount();
});
