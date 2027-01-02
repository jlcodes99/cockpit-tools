import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function find(node: any, type: unknown): any {
  if (Array.isArray(node)) return node.map(item => find(item, type)).find(Boolean);
  if (!node?.props) return null;
  return node.type === type ? node.props : find(node.props.children, type);
}

test('general and quick settings share the CLI interval, read back changes and retain the saved value after an error', async () => {
  const events = new EventTarget();
  const dropdown = () => null;
  const notice = () => null;
  const t = (key: string) => key;
  const config = { codebuddy_cli_auto_refresh_minutes: 17, workbuddy_auto_refresh_minutes: 5 };
  let reject = false;
  const open = (quick: boolean) => {
    const view = loadHookModule(new URL('./CodebuddyCliSettings.tsx', import.meta.url), {
      '../SingleSelectDropdown': { SingleSelectDropdown: dropdown },
      '../ModalErrorMessage': { ModalErrorMessage: notice },
      'react-i18next': { useTranslation: () => ({ t }) },
      '@tauri-apps/api/core': { invoke: async (command: string, args: any) => {
        if (command === 'get_general_config') return { ...config };
        assert.equal(command, 'patch_general_config');
        assert.deepEqual(Object.keys(args.updates), ['codebuddy_cli_auto_refresh_minutes']);
        if (reject) throw Error('offline');
        Object.assign(config, args.updates);
      } },
    }, { window: events, Event });
    view.render(() => view.exports.CodebuddyCliSettings({ quick }));
    return { view, control: () => find(view.flush(), dropdown) };
  };
  const main = open(false);
  const quick = open(true);
  await settlePromises();
  assert.equal(quick.control().value, '17');
  assert.equal(JSON.stringify(quick.control().options), JSON.stringify(main.control().options));
  main.control().onChange('-1');
  await settlePromises();
  assert.equal(quick.control().value, '-1');
  reject = true;
  quick.control().onChange('5');
  await settlePromises();
  assert.equal(quick.control().value, '-1');
  assert.equal(find(quick.view.flush(), notice).message, 'quickSettings.error.saveFailed');
  reject = false;
  quick.control().onChange('30');
  await settlePromises();
  assert.equal(main.control().value, '30');
  assert.equal(config.workbuddy_auto_refresh_minutes, 5);
  quick.view.unmount();
  main.view.unmount();
});
