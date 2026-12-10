import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

type ControlProps = {
  children?: ReactNode;
  disabled?: boolean;
  title?: string;
  type?: string;
  onChange?: (event: { currentTarget: { checked: boolean } }) => void;
  onClick?: () => void;
};

function findControls(node: ReactNode, tag: string): ControlProps[] {
  if (!isValidElement<ControlProps>(node)) return [];
  return [
    ...(node.type === tag ? [node.props] : []),
    ...Children.toArray(node.props.children).flatMap((child) => findControls(child, tag)),
  ];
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
});

test('desktop sign-in guidance requires a known missing permission and the desktop launch target', (t) => {
  const fixture = loadLaunchDialog();
  t.after(fixture.unmount);
  const noop = () => {};
  const warningKey = 'antigravityLaunch.desktopSignInHint';
  const render = (grantedScopes?: string | null) => fixture.render(() => fixture.exports.AntigravityLaunchDialog({
    initialClient: 'antigravity',
    account: { label: 'account@example.test', badge: null, grantedScopes },
    onLaunch: async () => {},
    onClose: noop,
  }));
  const hasNotice = (node: ReactNode) => findControls(node, 'p').some(({ children }) => children === warningKey);

  assert.equal(hasNotice(render()), false);
  assert.equal(hasNotice(render(null)), false);
  assert.equal(hasNotice(render('  ')), false);
  assert.equal(hasNotice(render('openid\tHTTPS://WWW.GOOGLEAPIS.COM/AUTH/AICODE')), false);

  assert.equal(hasNotice(render('https://www.googleapis.com/auth/aicode.extra')), true);
  const desktop = render('openid');
  assert.equal(hasNotice(desktop), true);
  const launch = findControls(desktop, 'button').find(({ children }) =>
    Children.toArray(children).includes('instances.actions.start'),
  );
  assert.ok(launch);
  assert.equal(launch.disabled, false);
  const cliOption = findControls(desktop, 'button').find(({ title }) => title === 'Antigravity CLI (agy)');
  assert.ok(cliOption?.onClick);
  cliOption.onClick();
  const cli = fixture.flush();
  assert.equal(hasNotice(cli), false);
  const ideOption = findControls(cli, 'button').find(({ title }) => title === 'Antigravity IDE');
  assert.ok(ideOption?.onClick);
  ideOption.onClick();
  assert.equal(hasNotice(fixture.flush()), false);
});
