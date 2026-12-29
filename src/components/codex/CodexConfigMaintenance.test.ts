import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function find(tree: any, type: string): any {
  if (Array.isArray(tree)) return tree.map(child => find(child, type)).find(Boolean);
  if (!tree?.props) return;
  return tree.type === type ? tree.props : find(tree.props.children, type);
}

for (const enabled of [true, false]) {
  test(`transport ${enabled} saves without launch and only reports success after writing`, async t => {
    const instanceId = enabled ? 'work' : '__default__';
    const status = { provider: 'custom', websocket: !enabled, exists: true };
    const writes: unknown[] = [];
    const notices: string[] = [];
    let launches = 0;
    let fail = true;
    const harness = loadHookModule(new URL('./CodexConfigMaintenance.tsx', import.meta.url), {
      '../../hooks/useGlobalModal': { useGlobalModal: () => ({}) },
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '@tauri-apps/api/core': {
        async invoke(command: string, args: Record<string, unknown>) {
          if (command === 'codex_config_maintenance_status') return { ...status };
          writes.push({ command, ...args });
          if (fail) throw new Error('CODEX_CONFIG_CHANGED');
          status.websocket = enabled;
        },
      },
      '@tauri-apps/plugin-dialog': { message: (text: string) => notices.push(text) },
      '../../services/codexInstanceService': { startInstance: () => launches++ },
    }, { window: new EventTarget(), CustomEvent });
    t.after(harness.unmount);
    harness.render(() => {
      const root = harness.exports.CodexConfigMaintenance(enabled ? { instanceId, preview: true } : { generalSettings: true });
      return root.type(root.props);
    });
    await settlePromises();
    const input = () => find(harness.flush(), 'input');
    const toggle = () => input().onChange({ target: { checked: enabled } });
    toggle();
    await settlePromises();
    assert.equal(input().checked, !enabled);
    assert.equal(harness.flush().props.children.at(-1).props.role, 'alert');
    assert.equal(notices.length, 0);
    fail = false;
    toggle();
    toggle();
    assert.equal(input().disabled, true);
    await settlePromises();
    const expected = { command: 'codex_save_websocket_transport', instanceId, provider: 'custom', enabled };
    assert.deepEqual(writes, [expected, expected]);
    assert.equal(input().checked, enabled);
    assert.equal(harness.flush().props.children.at(-1), false);
    assert.deepEqual(notices, ['codexRepair.restartNotice']);
    assert.equal(launches, 0);
  });
}

for (const instanceId of ['__default__', 'work']) {
  test(`delete, open folder and undo stay on ${instanceId} without starting Codex`, async t => {
    let exists = true;
    let accept = false;
    let fail = false;
    let refreshes = 0;
    const commands: string[] = [];
    const confirmations: string[] = [];
    const notices: string[] = [];
    let dialog: any;
    const useGlobalModal = () => ({
      showModal: (options: any) => { dialog = options; },
      closeModal: () => { dialog = undefined; },
    });
    const harness = loadHookModule(new URL('./CodexConfigMaintenance.tsx', import.meta.url), {
      '../../hooks/useGlobalModal': { useGlobalModal },
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '@tauri-apps/api/core': {
        async invoke(command: string, args: { instanceId: string; action?: string }) {
          assert.equal(args.instanceId, instanceId);
          if (command === 'codex_config_maintenance_status') {
            return { name: 'Test', exists, backupTime: exists ? null : 123, provider: null, websocket: null };
          }
          commands.push(command + (args.action ? '/' + args.action : ''));
          if (fail) throw new Error('CODEX_CONFIG_CHANGED');
          if (command === 'codex_apply_config_maintenance') exists = args.action === 'undo';
        },
      },
      '@tauri-apps/plugin-dialog': {
        confirm: async (body: string) => { confirmations.push(body); return accept; },
        message: async (body: string) => { notices.push(body); },
      },
    }, { window: new EventTarget(), CustomEvent });
    t.after(harness.unmount);
    harness.render(() => {
      const props = instanceId === 'work' ? { instanceId, preview: true } : { generalSettings: true };
      const root = harness.exports.CodexConfigMaintenance({ ...props, onChanged: () => refreshes++ });
      return root.type(root.props);
    });
    await settlePromises();
    const button = (key: string) => {
      const actions = harness.flush().props.children[1].props.children.at(-1);
      return actions.props.children.find((child: any) => child?.props?.children === key)?.props;
    };
    for (const action of ['delete', 'undo']) {
      const key = 'codexRepair.' + action;
      const before = commands.length;
      const previous = refreshes;
      assert.equal(button(key).disabled, false);
      const submit = () => {
        button(key).onClick();
        if (action === 'delete') {
          assert.equal(dialog.actions[1].variant, 'danger');
          confirmations.push(dialog.description);
          if (accept) dialog.actions[1].onClick();
          else dialog = undefined;
        }
      };
      accept = false;
      submit();
      await settlePromises();
      assert.ok(confirmations[confirmations.length - 1]?.includes(key + 'Confirm'));
      assert.equal(commands.length, before);
      assert.equal(refreshes, previous);
      accept = true;
      fail = true;
      submit();
      await settlePromises();
      assert.equal(harness.flush().props.children.at(-1).props.role, 'alert');
      assert.equal(notices.length, previous);
      fail = false;
      submit();
      if (action === 'undo') button(key).onClick();
      await settlePromises();
      assert.deepEqual(commands.slice(before), Array(2).fill('codex_apply_config_maintenance/' + action));
      assert.equal(notices[notices.length - 1], action === 'delete' ? 'codexRepair.deletedNotice' : 'codexRepair.configNotice');
      assert.equal(button('codexRepair.delete').disabled, action === 'delete');
      assert.equal(Boolean(button('codexRepair.undo')), action === 'delete');
      const folder = button('instances.actions.openFolder');
      assert.ok(!folder.disabled);
      folder.onClick();
      await settlePromises();
      assert.equal(commands[commands.length - 1], 'codex_open_instance_config_dir');
      assert.equal(refreshes, previous + 1);
    }
    assert.equal(notices.length, 2);
    assert.equal(confirmations.length, 6);
  });
}
