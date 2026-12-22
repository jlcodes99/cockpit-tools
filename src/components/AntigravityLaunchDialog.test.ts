import * as recovery from '../services/antigravityRecovery';
import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

type ControlProps = {
  children?: ReactNode;
  disabled?: boolean;
  title?: string;
  type?: string;
  'aria-label'?: string;
  onChange?: (event: { currentTarget: { checked: boolean } }) => void;
  onClick?: () => void;
};

function findControls<Props extends { children?: ReactNode } = ControlProps>(node: ReactNode, tag: string): Props[] {
  if (!isValidElement<Props>(node)) return [];
  return [
    ...(node.type === tag ? [node.props] : []),
    ...Children.toArray(node.props.children).flatMap((child) => findControls<Props>(child, tag)),
  ];
}

function hasDesktopSignInNotice(node: ReactNode): boolean {
  return findControls(node, 'p').some(({ children }) => children === 'antigravityLaunch.desktopSignInHint');
}

function loadLaunchDialog(invoke = async (_command: string, _args: Record<string, unknown>) => {}) {
  const noop = () => {};
  return loadHookModule(new URL('./AntigravityLaunchDialog.tsx', import.meta.url), {
    '../services/antigravityRecovery': recovery,
    '@tauri-apps/api/core': { invoke },
    'react-dom': { createPortal: (node: ReactNode) => node },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../hooks/useDurableUiSetting': { useDurableUiSetting: () => undefined },
    '../hooks/useLaunchTerminalOptions': { useLaunchTerminalOptions: () => ({ terminalOptions: [] }) },
    '../utils/durableUiSettings': { previewDurableUiSetting: noop },
    './antigravity/AntigravityCliInstallGuide': { AntigravityCliUpgradeAction: 'upgrade-action' },
    './AntigravityClientIcon': { AntigravityClientIcon: () => null },
    './ClientInitializationStatus': { ClientInitializationStatus: () => null },
    './CliLaunchFields': { CliLaunchFields: 'cli-fields' },
    './antigravity/AntigravityErrorDialog': { AntigravityErrorDialog: () => null },
    './ModalErrorMessage': { useModalErrorState: () => ({ clear: noop, report: noop }) },
    './PlatformLaunchPathField': { PlatformLaunchPathField: 'path-field' },
    '../utils/platformMeta': { renderPlatformIcon: () => null },
  }, { document: { body: {} } });
}

test('desktop account switching uses the shared dialog and can still sync standalone ACP', async (t) => {
  const calls: string[] = [];
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);

  const props = {
    initialClient: 'antigravity',
    account: { label: 'account@example.test', badge: null },
    onLaunch: async () => { calls.push('launch'); },
    onSwitchOnly: async (client: string) => { calls.push(`switch:${client}`); },
    onClose: () => { calls.push('close'); },
  };
  const render = (onSyncStandaloneAcp?: () => Promise<void>) => fixture.render(
    () => fixture.exports.AntigravityLaunchDialog({ ...props, onSyncStandaloneAcp }),
  );
  assert.equal(findControls(render(), 'input').length, 0);

  const withAcp = render(async () => { calls.push('sync-acp'); });
  assert.ok(findControls(withAcp, 'p').some(({ children }) => children === 'antigravityLaunch.desktopSwitchHint'));
  const inputs = findControls(withAcp, 'input');
  assert.deepEqual(inputs.map(({ type }) => type), ['checkbox']);
  inputs[0].onChange?.({ currentTarget: { checked: true } });

  const switchOnly = findControls(fixture.flush(), 'button').find(({ children }) =>
    Children.toArray(children).includes('antigravityLaunch.switchOnly'),
  );
  assert.ok(switchOnly?.onClick);
  switchOnly.onClick();
  await settlePromises();
  assert.deepEqual(calls, ['switch:antigravity', 'sync-acp', 'close']);
  const withCodex = fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    ...props,
    onOpenCodexLaunch: () => { calls.push('open-codex'); },
  }));
  const codex = findControls(withCodex, 'button').find((control) => control['aria-label'] === 'Codex');
  assert.ok(codex?.onClick);
  codex.onClick();
  assert.deepEqual(calls, ['switch:antigravity', 'sync-acp', 'close', 'open-codex']);
});

test('desktop sign-in guidance requires a known missing permission and the desktop launch target', (t) => {
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);
  const noop = () => {};
  const render = (grantedScopes?: string | null) => fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'antigravity',
    account: { label: 'account@example.test', badge: null },
    desktopGrantedScopes: grantedScopes,
    onLaunch: async () => {},
    onClose: noop,
  }));
  assert.equal(hasDesktopSignInNotice(render()), false);
  assert.equal(hasDesktopSignInNotice(render(null)), false);
  assert.equal(hasDesktopSignInNotice(render('  ')), false);
  assert.equal(hasDesktopSignInNotice(render('openid\tHTTPS://WWW.GOOGLEAPIS.COM/AUTH/AICODE')), false);
  assert.equal(hasDesktopSignInNotice(render('https://www.googleapis.com/auth/flexible-api')), false);

  assert.equal(hasDesktopSignInNotice(render('https://www.googleapis.com/auth/aicode.extra')), true);
  assert.equal(hasDesktopSignInNotice(render('https://www.googleapis.com/auth/flexible-api')), false);
  assert.equal(hasDesktopSignInNotice(render('https://www.googleapis.com/auth/flexible-api.extra')), true);
  const desktop = render('openid');
  assert.equal(hasDesktopSignInNotice(desktop), true);
  const launch = findControls(desktop, 'button').find(({ children }) =>
    Children.toArray(children).includes('instances.actions.start'),
  );
  assert.ok(launch);
  assert.equal(launch.disabled, false);
  const cliOption = findControls(desktop, 'button').find(({ title }) => title === 'Antigravity CLI (agy)');
  assert.ok(cliOption?.onClick);
  cliOption.onClick();
  const cli = fixture.flush();
  assert.equal(hasDesktopSignInNotice(cli), false);
  const ideOption = findControls(cli, 'button').find(({ title }) => title === 'Antigravity IDE');
  assert.ok(ideOption?.onClick);
  ideOption.onClick();
  assert.equal(hasDesktopSignInNotice(fixture.flush()), false);
});

test('desktop sign-in guidance follows the selected instance and launch target', (t) => {
  const launchDialog = loadLaunchDialog();
  t.after(launchDialog.unmount);

  const accounts = [
    { id: 'limited', email: 'limited@example.test', token: { granted_scopes: 'openid' } },
    { id: 'authorized', email: 'authorized@example.test', token: { granted_scopes: 'https://www.googleapis.com/auth/aicode' } },
    { id: 'unknown', email: 'unknown@example.test', token: {} },
  ];
  const desktop = {
    instances: [
      { id: 'desktop-limited', bindAccountId: 'limited' },
      { id: 'desktop-authorized', bindAccountId: 'authorized' },
      { id: 'desktop-unknown', bindAccountId: 'unknown' },
      { id: 'desktop-unbound', bindAccountId: null },
    ],
  };
  const ide = {
    instances: [{ id: 'ide', isDefault: true, bindAccountId: 'limited' }],
    fetchInstances: async () => {},
  };
  const instances = loadHookModule(new URL('./AntigravityInstanceLaunchDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../stores/useAccountStore': { useAccountStore: (select: (state: { accounts: typeof accounts }) => unknown) => select({ accounts }) },
    '../stores/useAntigravityLegacyInstanceStore': { useAntigravityLegacyInstanceStore: () => desktop },
    '../stores/useInstanceStore': { useInstanceStore: Object.assign(() => ide, { getState: () => ide }) },
    '../services/accountService': {},
    '../utils/account': { getAntigravityTierBadge: () => ({}) },
    '../utils/privacy': { isPrivacyModeEnabledByDefault: () => false, maskSensitiveValue: (value: string) => value },
    './AntigravityLaunchDialog': launchDialog.exports,
    './SingleSelectDropdown': { SingleSelectDropdown: 'select' },
  });
  t.after(instances.unmount);

  instances.render(() => instances.exports.AntigravityInstanceLaunchDialog({
    source: { target: 'antigravity', instanceId: 'desktop-limited' },
    onClose: () => {},
  }));
  const render = () => {
    const { props } = instances.flush();
    return launchDialog.render(() => launchDialog.exports.AntigravityLaunchDialog(props));
  };

  let node = render();
  assert.equal(hasDesktopSignInNotice(node), true);
  for (const [id, expectedNotice] of [
    ['desktop-authorized', false],
    ['desktop-unknown', false],
    ['desktop-unbound', false],
    ['desktop-limited', true],
  ] as const) {
    const [picker] = findControls<{ children?: ReactNode; onChange: (id: string) => void }>(node, 'select');
    assert.ok(picker);
    picker.onChange(id);
    node = render();
    assert.equal(hasDesktopSignInNotice(node), expectedNotice, id);
  }

  for (const [title, expectedNotice] of [
    ['Antigravity CLI (agy)', false],
    ['Antigravity IDE', false],
    ['Antigravity', true],
  ] as const) {
    const option = findControls(node, 'button').find((button) => button.title === title);
    assert.ok(option?.onClick);
    option.onClick();
    node = launchDialog.flush();
    assert.equal(hasDesktopSignInNotice(node), expectedNotice, title);
  }
});

function actionButton(node: ReactNode, label: string) {
  return findControls(node, 'button').find(({ children }) => Children.toArray(children).includes(label));
}

test('isolated launch bypasses shared operations and retries with the latest directory', async (t) => {
  const calls: string[] = [];
  const fixture = loadLaunchDialog(async (command, args) => {
    calls.push(command);
    assert.deepEqual(Object.keys(args).sort(), ['accountId', 'terminal', 'workingDir']);
    assert.equal(args.accountId, 'other');
    if (calls.length === 1) throw 'ANTIGRAVITY_CLI_NOT_FOUND';
    assert.equal(args.workingDir, '/project');
  });
  t.after(fixture.unmount);
  const node = fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'cli',
    accountId: 'other',
    onLaunch: async () => { calls.push('shared'); },
    onSwitchOnly: async () => { calls.push('switch'); },
    onPrepareCopy: async () => { calls.push('copy'); },
    onSyncStandaloneAcp: async () => { calls.push('acp'); },
    onClose: () => { calls.push('close'); },
  }));
  assert.ok(!findControls(node, 'p').some(({ children }) => children === 'antigravityLaunch.desktopSwitchHint'));
  const [isolate, acp] = findControls(node, 'input');
  assert.ok(actionButton(node, 'antigravityLaunch.switchOnly'));
  acp.onChange?.({ currentTarget: { checked: true } });
  isolate.onChange?.({ currentTarget: { checked: true } });
  const isolated = fixture.flush();
  assert.equal(findControls(isolated, 'input').length, 1);
  assert.equal(actionButton(isolated, 'antigravityLaunch.switchOnly'), undefined);
  assert.equal(actionButton(isolated, 'antigravityLaunch.switchAndCopy'), undefined);
  type Fields = { children?: ReactNode; workingDir: { onChange: (value: string) => void }; onCustomCommandChange?: unknown };
  const [fields] = findControls<Fields>(isolated, 'cli-fields');
  assert.equal(fields.onCustomCommandChange, undefined);
  const launch = actionButton(isolated, 'antigravityLaunch.launchIsolated');
  assert.ok(launch?.onClick);
  launch.onClick();
  launch.onClick();
  await settlePromises();
  assert.deepEqual(calls, ['launch_isolated_antigravity_cli']);
  fields.workingDir.onChange('/project');
  const [path] = findControls<{ children?: ReactNode; recovery: boolean; onSaved: () => void }>(fixture.flush(), 'path-field');
  assert.equal(path.recovery, true);
  path.onSaved();
  await settlePromises();
  assert.deepEqual(calls, ['launch_isolated_antigravity_cli', 'launch_isolated_antigravity_cli', 'close']);
});

test('shared CLI remains the default and an unbound instance cannot silently fall back', async (t) => {
  const calls: string[] = [];
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);
  const render = (accountId?: string) => fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'cli',
    accountId,
    onLaunch: async () => { calls.push('shared'); },
    onClose: () => { calls.push('close'); },
  }));
  assert.equal(findControls(render(), 'input').length, 0);
  const shared = render('other');
  assert.ok(actionButton(shared, 'instances.launchDialog.runInTerminal'));
  findControls(shared, 'input')[0].onChange?.({ currentTarget: { checked: true } });
  const unbound = render();
  const launch = actionButton(unbound, 'antigravityLaunch.launchIsolated');
  assert.equal(launch?.disabled, true);
  launch?.onClick?.();
  await settlePromises();
  assert.deepEqual(calls, []);
  findControls(unbound, 'input')[0].onChange?.({ currentTarget: { checked: false } });
  actionButton(fixture.flush(), 'instances.launchDialog.runInTerminal')?.onClick?.();
  await settlePromises();
  assert.deepEqual(calls, ['shared', 'close']);
});

test('upgrading agy retries only the requested switch without launching the desktop', async (t) => {
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);
  const calls: string[] = [];
  fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'antigravity',
    accountId: 'a',
    onLaunch: async () => assert.fail('unexpected launch'),
    onSwitchOnly: async (client: string) => {
      calls.push(client);
      if (calls.length === 1) throw new Error('Token: ANTIGRAVITY_UNIFIED_CLI_OUTDATED');
    },
    onClose: () => calls.push('close'),
  }));
  findControls(fixture.flush(), 'button').find(({ children }) =>
    Children.toArray(children).includes('antigravityLaunch.switchOnly'))!.onClick!();
  await settlePromises();
  const [action] = findControls<{ children?: ReactNode; onReady: () => void }>(fixture.flush(), 'upgrade-action');
  assert.ok(action);
  action.onReady();
  await settlePromises();
  assert.deepEqual(calls, ['antigravity', 'antigravity', 'close']);
});

test('outdated desktop offers the official download and keeps the switch dialog open', async (t) => {
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);
  fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'antigravity',
    accountId: 'a',
    onLaunch: async () => assert.fail('unexpected launch'),
    onSwitchOnly: async () => { throw new Error('ANTIGRAVITY_DESKTOP_OUTDATED'); },
    onClose: () => assert.fail('unexpected close'),
  }));
  findControls(fixture.flush(), 'button').find(({ children }) =>
    Children.toArray(children).includes('antigravityLaunch.switchOnly'))!.onClick!();
  await settlePromises();
  assert.ok(findControls(fixture.flush(), 'button').some(({ children }) =>
    Children.toArray(children).includes('settings.about.download')));
});

test('resume only the operation for the selected desktop instance after authorization', async (t) => {
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);
  const calls: string[] = [];
  const render = () => fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'antigravity_ide',
    accountId: 'cli',
    resolveAccountId: (client: string) => client === 'antigravity_ide' ? 'ide' : 'cli',
    onClose: () => calls.push('closed'),
    onLaunch: async (client: string) => {
      calls.push(client);
      if (calls.length === 1) throw Error('ANTIGRAVITY_UNIFIED_LOGIN_REQUIRED');
    },
  }));
  findControls(render(), 'button').find(({ children }) =>
    Children.toArray(children).includes('instances.actions.start'))!.onClick!();
  await settlePromises();
  const request = recovery.useAntigravityRecovery.getState()[0];
  assert.equal(request.accountId, 'ide');
  assert.deepEqual(calls, ['antigravity_ide']);
  request.finish(true);
  await settlePromises();
  assert.deepEqual(calls, ['antigravity_ide', 'antigravity_ide', 'closed']);
});

test('syncT3Code checkbox syncs T3 Code after switch and retries only T3 sync on failure', async (t) => {
  const calls: string[] = [];
  let failOnce = true;
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);
  const node = fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'antigravity',
    account: { label: 'team@example.test', badge: null },
    onLaunch: async () => { calls.push('launch'); },
    onSwitchOnly: async (client: string) => { calls.push(`switch:${client}`); },
    onSyncT3Code: async () => {
      calls.push('t3');
      if (failOnce) {
        failOnce = false;
        throw new Error('ANTIGRAVITY_T3CODE_NOT_FOUND');
      }
    },
    onClose: () => { calls.push('close'); },
  }));
  const [checkbox] = findControls(node, 'input');
  assert.ok(checkbox);
  checkbox.onChange?.({ currentTarget: { checked: true } });
  const switchOnly = actionButton(fixture.flush(), 'antigravityLaunch.switchOnly');
  assert.ok(switchOnly?.onClick);
  switchOnly.onClick();
  await settlePromises();
  assert.deepEqual(calls, ['switch:antigravity', 't3']);

  actionButton(fixture.flush(), 'antigravityLaunch.switchOnly')?.onClick?.();
  await settlePromises();
  assert.deepEqual(calls, ['switch:antigravity', 't3', 't3', 'close']);

  const isolated = fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'cli',
    accountId: 'other',
    onLaunch: async () => {},
    onSyncT3Code: async () => { calls.push('t3-isolated'); },
    onClose: () => {},
  }));
  const [isolate] = findControls(isolated, 'input');
  isolate.onChange?.({ currentTarget: { checked: true } });
  assert.equal(findControls(fixture.flush(), 'input').length, 1);
});
