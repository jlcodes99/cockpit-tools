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

function loadLaunchDialog() {
  const noop = () => {};
  return loadHookModule(new URL('./AntigravityLaunchDialog.tsx', import.meta.url), {
    'react-dom': { createPortal: (node: ReactNode) => node },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../hooks/useDurableUiSetting': { useDurableUiSetting: () => undefined },
    '../hooks/useLaunchTerminalOptions': { useLaunchTerminalOptions: () => ({ terminalOptions: [] }) },
    '../utils/durableUiSettings': { previewDurableUiSetting: noop },
    './AntigravityClientIcon': { AntigravityClientIcon: () => null },
    './ClientInitializationStatus': { ClientInitializationStatus: () => null },
    './CliLaunchFields': { CliLaunchFields: () => null },
    './ModalErrorMessage': { ModalErrorMessage: () => null, useModalErrorState: () => ({ clear: noop }) },
    './PlatformLaunchPathField': { PlatformLaunchPathField: () => null },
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

  assert.equal(hasDesktopSignInNotice(render('https://www.googleapis.com/auth/aicode.extra')), true);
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
