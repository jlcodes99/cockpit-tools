import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function nodes(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  if (!tree?.props) return [];
  return [tree, ...nodes(tree.props.children)];
}
const i18n = { useTranslation: () => ({ t: (key: string) => key }) };

function entry() {
  const actions: string[] = [];
  const hook = loadHookModule(new URL('./CodexServiceBar.tsx', import.meta.url), {
    'react-i18next': i18n,
    '../../presentation/platformPlanBadge': {},
    '../../utils/codexAccountDisplayName': {},
    '../../utils/chatgptPlanOverview': {},
    '../../utils/codexAccountProxy': { requestCodexAccountProxy: (id: string) => actions.push(id) },
    '../../services/codexProxyTargetService': { apiServiceProxyAccount: () => ({ id: 'api-only' }) },
    '../ResponsiveDisclosure': { ResponsiveDisclosure: 'menu' },
    './CodexAccountPlanBadge': { CodexAccountPlanBadge: 'badge' },
    './CodexServiceGuide': { CodexServiceGuide: 'aside' },
  });
  const props = {
    active: true, guided: true, current: false, busy: false, expanded: false, imported: null,
    state: { collection: { enabled: false }, running: false } as { collection: { enabled: boolean } | null; running: boolean } | null,
    failed: false, gateways: { total: 0, issues: 0 },
    summary: { total: 3, available: 1, abnormal: 1, cooldown: 1, unconfirmed: 0, quotaLimited: 0 },
    members: [], mask: (s: string) => s,
    ...Object.fromEntries(['launch', 'cli', 'toggle', 'manage', 'openGateways', 'hide', 'refresh', 'panel', 'retry', 'add']
      .map(action => [action, () => actions.push(action)])),
    expand: (value: boolean) => { props.expanded = value; },
  };
  const render = () => nodes(hook.render(() => hook.exports.CodexServiceBar(props)));
  const button = (name: string) => render().find(item => item.type === 'button' && item.props.title === name)?.props;
  const status = () => render().find(item => item.props.role === 'status')?.props['data-state'];
  return { props, actions, render, button, status, unmount: hook.unmount };
}

test('service bar keeps launch, background enable, CLI and hide on separate actions while collapsed', t => {
  const { props, actions, button, render, status, unmount } = entry();
  t.after(unmount);
  assert.equal(status(), 'disabled');
  assert.equal(render().find(item => item.type === 'aside').props.action, 'instances.actions.start');
  assert.deepEqual(render().filter(item => item.props['data-state'] && item.type === 'button')
    .map(item => item.props['data-state']), ['all', 'available', 'abnormal', 'cooldown']);
  button('codex.localAccess.activateAction').onClick();
  button('workspaceUi.serviceOnly').onClick();
  button('common.cliQuickLaunch').onClick();
  button('codex.apiService.openPage').onClick();
  button('codex.proxy.management').onClick();
  button('workspaceUi.serviceHide').onClick();
  assert.deepEqual(actions, ['launch', 'toggle', 'cli', 'manage', 'api-only', 'hide']);
  assert.equal(props.expanded, false);
  button('codex.localAccess.expandDetails').onClick();
  assert.equal(props.expanded, true);
  button('codex.localAccess.collapseDetails').onClick();
  assert.equal(actions.length, 6);
});

test('add account is beside launch and the overflow menu starts with Manage', t => {
  const { props, actions, render, unmount } = entry();
  t.after(unmount);
  props.state = { collection: { enabled: true }, running: true };
  const controls = () => render().find(node => node.props.className === 'codex-shelf-actions').props.children.filter(Boolean);
  const [split, add, more] = controls();
  assert.equal(split.props.className, 'codex-shelf-split');
  assert.equal(add.type, 'button');
  assert.equal(add.props.title, 'common.shared.addAccount');
  assert.equal(more.type, 'menu');
  const choices = nodes(more).filter(node => node.type === 'button');
  assert.equal(choices[0].props.title, 'codex.apiService.openPage');
  assert.ok(!choices.some(choice => choice.props.title === 'common.shared.addAccount'));
  add.props.onClick();
  choices[0].props.onClick();
  assert.deepEqual(actions, ['add', 'manage']);
  props.busy = true;
  assert.equal(controls()[1].props.disabled, true);
  props.state = { collection: null, running: false };
  assert.equal(render().filter(node => node.props.title === 'common.shared.addAccount').length, 1);
});

test('a service running in the background is distinct from the instance using it, and failed reads allow retry', t => {
  const { props, actions, button, status, render, unmount } = entry();
  t.after(unmount);
  props.state = { collection: { enabled: true }, running: true };
  assert.equal(status(), 'running');
  assert.equal(render().find(item => item.type === 'aside').props.action, 'codex.switch');
  assert.equal(button('codex.apiService.useInCodex').disabled, false);
  props.current = true;
  assert.equal(button('codex.localAccess.activateAction').disabled, false);
  props.busy = true;
  assert.equal(button('codex.localAccess.disableService').disabled, true);
  assert.equal(button('codex.localAccess.activateAction').disabled, true);
  props.busy = false;
  props.state.running = false;
  assert.equal(status(), 'stopped');
  props.state = null;
  props.current = false;
  props.summary.total = 0;
  assert.equal(status(), 'loading');
  assert.equal(render().some(node => node.props['data-state'] === 'all'), false);
  props.failed = true;
  assert.equal(status(), 'failed');
  button('common.retry').onClick();
  props.failed = false;
  props.state = { collection: null, running: false };
  assert.equal(status(), 'unconfigured');
  button('common.shared.addAccount').onClick();
  assert.deepEqual(actions, ['retry', 'add']);
});

function guide() {
  const loaded = deferred<void>();
  const write = deferred<void>();
  let seen = false;
  const events: string[] = [];
  const hook = loadHookModule(new URL('./CodexServiceGuide.tsx', import.meta.url), {
    'react-i18next': i18n,
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => seen ? '1' : null },
    '../../utils/durableUiSettings': {
      CODEX_API_ENTRY_GUIDE_KEY: 'api-entry',
      areDurableUiSettingsHydrated: () => false,
      hydrateDurableUiSettings: () => loaded.promise,
      saveDurableUiSetting: (key: string, value: string) => {
        events.push(key + '=' + value);
        return write.promise;
      },
    },
  }, { console: { warn() {} } });
  const props = {
    active: false, expanded: false, imported: null as number | null, action: 'instances.actions.start',
    expand: () => events.push('expand'), dismissImport: () => events.push('import'),
  };
  const show = () => hook.render(() => hook.exports.CodexServiceGuide(props));
  const buttons = () => nodes(show()).filter(item => item.type === 'button').map(item => item.props);
  return { loaded, write, props, events, buttons, show, unmount: hook.unmount, done: () => { seen = true; } };
}

test('discovery only appears on an active overview after hydration, defers to import and saves once', async t => {
  const app = guide();
  t.after(app.unmount);
  assert.equal(app.show(), null);
  app.props.active = true;
  assert.equal(app.show(), null);
  app.loaded.resolve();
  await settlePromises();
  app.props.imported = 4;
  assert.equal(app.show().props.role, 'status');
  app.props.imported = null;
  assert.equal(app.show().props.role, 'region');
  const [expand, dismiss] = app.buttons();
  expand.onClick();
  dismiss.onClick();
  assert.deepEqual(app.events, ['expand', 'api-entry=1']);
  app.write.resolve();
  await settlePromises();
  assert.equal(app.show(), null);
});

test('returning users never see a stale first visit and saving failure keeps the cue dismissible', async () => {
  for (const finished of [true, false]) {
    const app = guide();
    app.props.active = true;
    assert.equal(app.show(), null);
    if (finished) app.done();
    app.loaded.resolve();
    await settlePromises();
    app.props.expanded = true;
    if (finished) {
      assert.equal(app.show(), null);
      assert.deepEqual(app.events, []);
    } else {
      app.buttons()[0].onClick();
      app.write.reject(new Error('disk is busy'));
      await settlePromises();
      assert.ok(nodes(app.show()).some(item => item.props.role === 'alert'));
      app.buttons()[1].onClick();
      assert.equal(app.show(), null);
      assert.deepEqual(app.events, ['api-entry=1']);
    }
    app.unmount();
  }
});
