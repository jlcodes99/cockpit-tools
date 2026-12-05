import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

type ControlProps = {
  children?: ReactNode;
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

test('desktop account switching uses the shared dialog and can still sync standalone ACP', async (t) => {
  const calls: string[] = [];
  const noop = () => {};
  const fixture = loadHookModule(new URL('./AntigravityLaunchDialog.tsx', import.meta.url), {
    'react-dom': { createPortal: (node: ReactNode) => node },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../hooks/useDurableUiSetting': { useDurableUiSetting: () => undefined },
    '../hooks/useLaunchTerminalOptions': { useLaunchTerminalOptions: () => ({ terminalOptions: [] }) },
    './AntigravityClientIcon': { AntigravityClientIcon: () => null },
    './ClientInitializationStatus': { ClientInitializationStatus: () => null },
    './CliLaunchFields': { CliLaunchFields: () => null },
    './ModalErrorMessage': { ModalErrorMessage: () => null, useModalErrorState: () => ({ clear: noop }) },
    './PlatformLaunchPathField': { PlatformLaunchPathField: () => null },
  }, { document: { body: {} } });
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
