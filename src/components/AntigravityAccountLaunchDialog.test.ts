import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

function findAll(node: ReactNode, type: string): any[] {
  if (!isValidElement<{ children?: ReactNode }>(node)) return [];
  return [...(node.type === type ? [node.props] : []), ...Children.toArray(node.props.children).flatMap((child) => findAll(child, type))];
}
function setup(windows = true, list = async (): Promise<any[]> => [
  { id: 'one', name: 'Worker One', running: true },
  { id: 'two', name: 'Worker Two', running: false },
  { id: '__default__', isDefault: true, running: true },
]) {
  let calls = 0;
  const dialog = () => null;
  const mock = loadHookModule(new URL('./AntigravityAccountLaunchDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    './AntigravityLaunchDialog': { AntigravityLaunchDialog: dialog },
    '../services/antigravityLegacyInstanceService': { listInstances: () => { calls++; return list(); } },
    '../utils/windowsOperationError': { isWindowsRuntime: () => windows },
  });
  const launched: any[] = [];
  const switched: any[] = [];
  mock.render(() => mock.exports.AntigravityAccountLaunchDialog({ initialClient: 'antigravity',
    onClose() {}, onLaunch: async (...args: any[]) => { launched.push(args); },
    onSwitchOnly: async (...args: any[]) => { switched.push(args); },
  }));
  return { mock, launched, switched, calls: () => calls, props: () => mock.flush().props };
}

test('account picker lists every Desktop profile below client choices and explicitly targets named launch/switch', async () => {
  const state = setup();
  assert.equal(state.props().canSubmit('antigravity'), true);
  assert.equal(state.props().canSubmit('cli'), true);
  await settlePromises();
  const props = state.props();
  assert.equal(props.canSubmit('antigravity'), true);
  const details = props.renderClientDetails('antigravity', false);
  const inputs = findAll(details, 'input');
  assert.deepEqual(inputs.map((input) => input.value), ['__default__', 'one', 'two']);
  assert.equal(inputs[0].checked, true);
  const statuses = findAll(details, 'span').filter((span) => span.className?.includes('instance-status'));
  assert.deepEqual(statuses.map((span) => span.children), ['instances.status.running', 'instances.status.running', 'instances.status.stopped']);
  const previousKey = state.mock.flush().key;
  inputs[2].onChange();
  assert.notEqual(state.mock.flush().key, previousKey, 'changing targets clears old path and ACP retry closures');
  const selectedDetails = state.props().renderClientDetails('antigravity', false);
  assert.ok(findAll(selectedDetails, 'p').some((item) => item.children === 'antigravityLaunch.namedSwitchOnlyHint'));
  await state.props().onLaunch('antigravity', { workingDir: '/ignored' });
  await state.props().onSwitchOnly('antigravity');
  assert.deepEqual(state.launched, [['antigravity', { workingDir: '/ignored' }, 'two']]);
  assert.deepEqual(state.switched, [['antigravity', 'two']]);
  await state.props().onLaunch('cli', { terminal: 'system' });
  await state.props().onLaunch('antigravity_ide', {});
  assert.equal(state.launched[1][2], undefined);
  assert.equal(state.launched[2][2], undefined);
  assert.equal(findAll(state.props().renderClientDetails('cli', false), 'input').length, 0);
});

test('failed instance enumeration leaves the default launch available and retry loads named targets', async () => {
  let tries = 0;
  const state = setup(true, async () => {
    if (!tries++) throw 'storage unavailable';
    return [{ id: '__default__', isDefault: true }, { id: 'worker', name: 'Worker' }];
  });
  await settlePromises();
  assert.equal(state.props().canSubmit('antigravity'), true);
  assert.equal(state.props().canSubmit('antigravity_ide'), true);
  const details = state.props().renderClientDetails('antigravity', false);
  assert.ok(findAll(details, 'div').some((div) => div.role === 'alert'));
  findAll(details, 'button')[0].onClick();
  state.props();
  await settlePromises();
  assert.equal(state.props().canSubmit('antigravity'), true);
  assert.ok(findAll(state.props().renderClientDetails('antigravity', false), 'input')
    .some((input) => input.value === 'worker'));
  assert.equal(state.calls(), 2);
});

test('non-Windows account launches preserve their existing target contract without listing Windows profiles', async () => {
  const state = setup(false);
  assert.equal(state.calls(), 0);
  assert.equal(state.props().canSubmit('antigravity'), true);
  await state.props().onLaunch('antigravity', {});
  assert.equal(state.launched[0][2], undefined);
  assert.equal(findAll(state.props().renderClientDetails('antigravity', false), 'fieldset').length, 0);
});

test('closing an in-flight picker discards its enumeration result', async () => {
  const pending = deferred<any[]>();
  const state = setup(true, () => pending.promise);
  state.mock.unmount();
  pending.resolve([{ id: '__default__' }]);
  await settlePromises();
  assert.equal(findAll(state.props().renderClientDetails('antigravity', false), 'input').length, 0);
});
