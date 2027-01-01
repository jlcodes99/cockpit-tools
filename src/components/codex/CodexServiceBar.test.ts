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
    '../../utils/codexAccountDisplayName': { resolveCodexHealthIssueDisplayName: (_name: string, email: string) => email },
    '../../utils/chatgptPlanOverview': { getCodexServiceAccountDisplay: (account: unknown) => account },
    '../../utils/codexAccountProxy': { requestCodexAccountProxy: (id: string) => actions.push(id) },
    '../../services/codexProxyTargetService': { apiServiceProxyAccount: () => ({ id: 'api-only' }) },
    '../ResponsiveDisclosure': { ResponsiveDisclosure: 'menu' },
    '../quick-actions/QuickActions': { QuickActions: 'shortcuts' },
    './CodexAccountPlanBadge': { CodexAccountPlanBadge: 'badge' },
    './CodexServiceGuide': { CodexServiceGuide: 'aside' },
  });
  const props = {
    active: true, guided: true, current: false, busy: false, expanded: false, imported: null,
    card: false, classic: false, children: { type: 'connection', props: {} },
    state: { collection: { enabled: false }, running: false } as { collection: { enabled: boolean } | null; running: boolean } | null,
    failed: false, gateways: { total: 0, issues: 0 },
    summary: { total: 3, available: 1, abnormal: 1, cooldown: 1, unconfirmed: 0, quotaLimited: 0 },
    members: ['available', 'abnormal', 'cooldown'].map(state => ({
      state, sourceId: state, account: { email: state + '@example.test' },
    })), mask: (s: string) => s,
    ...Object.fromEntries(['diagnostics', 'launch', 'cli', 'toggle', 'manage', 'openGateways', 'hide', 'refresh', 'panel', 'retry', 'add']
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

test('the service bar prioritizes adding accounts and keeps Manage in More unless pinned', t => {
  const { props, actions, render, button, unmount } = entry();
  t.after(unmount);
  props.state = { collection: { enabled: true }, running: true };
  const controls = () => render().find(node => node.props.className === 'codex-shelf-actions').props.children.filter(Boolean);
  const [split, shortcuts] = controls();
  assert.equal(split.props.className, 'codex-shelf-split');
  assert.equal(shortcuts.type, 'shortcuts');
  assert.equal(shortcuts.props.scope, 'codex.service.bar');
  assert.equal(shortcuts.props.priority[0], 'add');
  const [add, manage] = nodes(shortcuts).filter(node => node.type === 'button');
  assert.equal(add.props.title, 'common.shared.addAccount');
  assert.equal(manage.props.title, 'codex.apiService.openPage');
  assert.equal(manage.props['data-quick-menu'], true);
  add.props.onClick();
  manage.props.onClick();
  assert.deepEqual(actions, ['add', 'manage']);
  props.busy = true;
  assert.equal(button('common.shared.addAccount').disabled, true);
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

test('the grid card exposes the connection without expanding and uses the shared launch and member actions', t => {
  const { props, render, status, button, actions, unmount } = entry();
  t.after(unmount);
  props.card = true;
  props.state = { collection: { enabled: true }, running: true };
  const has = (type: string) => render().some(node => node.type === type);
  assert.ok(has('connection'));
  assert.equal(button('codex.localAccess.expandDetails'), undefined);
  assert.equal(render().find(node => node.type === 'shortcuts').props.priority[0], 'add');
  assert.equal(button('codex.apiService.openPage')['data-quick-menu'], true);
  button('common.shared.addAccount').onClick();
  button('codex.apiService.useInCodex').onClick();
  button('codex.apiService.openPage').onClick();
  assert.deepEqual(actions, ['add', 'launch', 'manage']);
  const pool = () => render().find(n => n.props['data-state'] === 'all').props;
  pool().onClick();
  assert.equal(pool()['aria-pressed'], true);
  assert.equal(has('connection'), false);
  pool().onClick();
  assert.equal(has('connection'), true);
  props.state = null;
  props.summary.total = 0;
  assert.equal(status(), 'loading');
  assert.equal(has('connection'), false);
  props.failed = true;
  button('common.retry').onClick();
  props.failed = false;
  props.state = { collection: null, running: false };
  assert.equal(has('connection'), false);
  assert.equal(render().filter(node => node.props.title === 'common.shared.addAccount').length, 1);
  const setup = render().find(node => node.props.className === 'codex-service-card-setup');
  assert.ok(nodes(setup).some(node => node.props.title === 'common.shared.addAccount'));
  button('common.shared.addAccount').onClick();
  assert.deepEqual(actions.slice(-2), ['retry', 'add']);
});

test('grid members reuse header filters and footer add while the list retains its own tabs', t => {
  const { props, render, actions, unmount } = entry();
  t.after(unmount);
  const metric = (key: string) => render().find(node => node.props['data-state'] === key).props;
  const panel = () => {
    const members = render().find(node => node.props.members === props.members);
    return nodes(members.type(members.props));
  };
  props.card = true;
  metric('all').onClick();
  assert.equal(panel().filter(node => node.type === 'button').length, 2);
  assert.equal(panel().filter(node => node.type === 'badge').length, 3);
  metric('abnormal').onClick();
  assert.deepEqual(panel().filter(node => node.type === 'badge').map(node => node.props.account.email), ['abnormal@example.test']);
  const [diagnose, collapse] = panel().filter(node => node.type === 'button');
  diagnose.props.onClick();
  assert.deepEqual(actions, ['diagnostics']);
  props.summary.abnormal = 0;
  assert.equal(metric('abnormal')['aria-pressed'], true);
  collapse.props.onClick();
  assert.ok(render().some(node => node.type === 'connection'));
  props.card = false;
  metric('all').onClick();
  assert.equal(panel().filter(node => node.props['aria-pressed'] != null).length, 4);
  assert.ok(panel().some(node => node.props['aria-label'] === 'common.close'));
});

test('the service card uses one proxy entry for each display mode and keeps the service target', t => {
  const account = { id: '__api_service__', auth_mode: 'apikey' };
  const opened: string[] = [];
  let display = 'compact';
  const hook = loadHookModule(new URL('./CodexAccountProxyCard.tsx', import.meta.url), {
    'react-i18next': i18n,
    '../../hooks/useCodexProxyDisplay': { useCodexProxyDisplay: () => display },
    '../../services/codexProxyTargetService': {},
    '../../utils/codexAccountProxy': {
      canUseCodexAccountProxy: () => true,
      requestCodexAccountProxy: (id: string) => opened.push(id),
    },
    '../../utils/codexProxyDisplay': { codexProxyCardPresentation: () => ({ modeKey: 'mode', nodes: [], rows: [] }) },
    '../../utils/codexProxyPresentation': {},
    '../../utils/codexProxyPreview': {},
    './CodexAccountProxyButton': { CodexAccountProxyButton: 'compact-proxy' },
    './useCodexProxyTargets': { useCodexProxyTargets: (targets: unknown[]) => targets },
    './useCodexProxyCardData': { useCodexProxyCardData: () => ({ status: {} }) },
  });
  t.after(hook.unmount);
  const view = (placement: string) => hook.render(() => hook.exports.CodexAccountProxyCard({ account, placement }));
  const compact = view('service');
  assert.equal(compact.type, 'compact-proxy');
  assert.equal(compact.props.account, account);
  assert.equal(view('summary'), null);
  assert.equal(view('detailed'), null);
  for (const mode of ['summary', 'detailed']) {
    display = mode;
    const card = view('service');
    const tree = card.type(card.props);
    assert.equal(tree.props.className, 'codex-account-proxy-card is-' + display);
    const buttons = nodes(tree).filter(node => node.type === 'button');
    assert.equal(buttons.length, 1);
    buttons[0].props.onClick({ stopPropagation() {} });
    assert.equal(view(display === 'summary' ? 'detailed' : 'summary'), null);
  }
  assert.deepEqual(opened, [account.id, account.id]);
});

test('classic grid controls are direct actions with the same busy and current-service rules', t => {
  const { props, actions, render, button, status, unmount } = entry();
  t.after(unmount);
  props.card = props.classic = props.current = true;
  props.state = { collection: { enabled: true }, running: true };
  assert.equal(status(), 'running');
  assert.equal(render().some(n => n.type === 'shortcuts'), false);
  assert.equal(render().filter(n => n.props.className === 'card-action-btn').length, 7);
  for (const key of ['codex.localAccess.activateAction', 'common.cliQuickLaunch', 'common.shared.addAccount',
    'codex.apiService.openPage', 'codex.localAccess.disableService', 'codex.localAccess.hideEntryAction']) {
    button(key).onClick();
  }
  assert.deepEqual(actions, ['launch', 'cli', 'add', 'manage', 'toggle', 'hide']);
  props.busy = true;
  assert.equal(button('codex.localAccess.activateAction').disabled, true);
  assert.equal(button('common.shared.addAccount').disabled, true);
  assert.equal(button('codex.apiService.openPage').disabled, false);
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
