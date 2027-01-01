import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

const initial = {
  enabled: true,
  policy: { subscription: 'inherit', api: 'inherit', accounts: {}, providers: {} },
};

function setup(invoke: (command: string, args?: any) => Promise<unknown>) {
  const window = new EventTarget();
  const harness = loadHookModule(new URL('./CodexAppEnhancementSettings.tsx', import.meta.url), {
    '@tauri-apps/api/core': { invoke },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../SingleSelectDropdown': {},
    '../../types/codex': {},
  }, { window, Event });
  const render = (active: boolean) => harness.render(() => harness.exports.useCodexPredictionRules(active));
  return { ...harness, window, render, renderView: harness.render };
}

test('prediction policy writes only the selected scope and honors a disabled master switch', async () => {
  const writes: any[] = [];
  let enabled = true;
  const h = setup(async (command, args) => {
    if (command === 'get_codex_prediction_settings') return { ...initial, enabled };
    assert.equal(command, 'set_codex_prediction_policy');
    writes.push(args);
    return { ...initial, policy: { ...initial.policy, providers: { cmp_demo: 'deny' } } };
  });
  h.render(true);
  await settlePromises();
  const target = { scope: 'provider', id: 'cmp_demo' };
  const pending = h.flush().save(target, 'deny');
  await h.flush().save({ scope: 'api' }, 'allow');
  await pending;
  assert.deepEqual(JSON.parse(JSON.stringify(writes)), [{ target, choice: 'deny' }]);
  assert.equal(h.flush().settings.policy.providers.cmp_demo, 'deny');
  enabled = false;
  h.window.dispatchEvent(new Event('config-updated'));
  await settlePromises();
  assert.equal(h.flush().settings.enabled, false);
  await h.flush().save(target, 'allow');
  assert.equal(writes.length, 1);
  h.unmount();
});

test('returning to the pool during a save reloads the committed settings and releases the controls', async () => {
  const save = deferred<unknown>();
  let reads = 0;
  const next = { ...initial, policy: { ...initial.policy, accounts: { a: 'deny' } } };
  const h = setup(async command => command === 'set_codex_prediction_policy'
    ? save.promise : ++reads === 1 ? initial : next);
  h.render(false);
  assert.equal(reads, 0);
  h.render(true);
  await settlePromises();
  const writing = h.flush().save({ scope: 'account', id: 'a' }, 'deny');
  h.render(false);
  h.render(true);
  assert.equal(h.flush().pending, true);
  save.resolve(next);
  await writing;
  await settlePromises();
  assert.equal(reads, 2);
  assert.equal(h.flush().pending, false);
  assert.equal(h.flush().settings.policy.accounts.a, 'deny');
  h.unmount();
});

test('failed prediction settings writes keep the saved value and allow retry', async () => {
  let fail = true;
  const h = setup(async command => {
    if (command === 'get_codex_prediction_settings') return initial;
    if (fail) throw new Error('save unavailable');
    return { ...initial, policy: { ...initial.policy, api: 'deny' } };
  });
  h.render(true);
  await settlePromises();
  await h.flush().save({ scope: 'api' }, 'deny');
  assert.match(h.flush().error, /save unavailable/);
  assert.equal(h.flush().settings.policy.api, 'inherit');
  assert.equal(h.flush().pending, false);
  fail = false;
  await h.flush().save({ scope: 'api' }, 'deny');
  assert.equal(h.flush().error, '');
  assert.equal(h.flush().settings.policy.api, 'deny');
  h.unmount();
});

test('both settings views keep channel defaults under Tab and follow its switch independently of quota compatibility', async () => {
  for (const variant of ['settings', 'quick']) {
    let enabled = false;
    const h = setup(async command => command === 'get_general_config'
      ? { codex_app_native_predictions_enabled: enabled, codex_app_api_quota_compat_enabled: false }
      : { ...initial, enabled });
    h.renderView(() => h.exports.CodexAppEnhancementSettings({ variant }));
    for (enabled of [false, true]) {
      h.window.dispatchEvent(new Event('config-updated'));
      await settlePromises();
      const [quota, tab] = h.flush().props.children[0];
      assert.equal(quota.props.children.at(-1), false);
      const group = tab.props.children.at(-1);
      assert.equal(group.props.role, 'group');
      assert.equal(group.props['aria-label'], 'settings.general.codexEnhancements.nativePredictions');
      const [defaults, ssh] = group.props.children;
      assert.equal(defaults.type, h.exports.CodexPredictionDefaults);
      assert.equal(defaults.props.disabled, !enabled);
      assert.equal(ssh.props.children[1].props.children[0].props.disabled, !enabled);
    }
    h.unmount();
  }
});

test('SSH predictions default off, persist independently and respect the API channel in both views', async () => {
  for (const variant of ['settings', 'quick']) {
    let api = 'inherit';
    const saved: Record<string, boolean> = {};
    const keys: string[][] = [];
    let reject = true;
    const h = setup(async (command, args) => {
      if (command === 'get_general_config') return { ...saved, codex_app_native_predictions_enabled: true };
      if (command === 'get_codex_prediction_settings') return { enabled: true, policy: { ...initial.policy, api } };
      assert.equal(command, 'patch_general_config');
      if (reject) throw new Error('save failed');
      keys.push(Object.keys(args.updates));
      Object.assign(saved, args.updates);
    });
    h.renderView(() => h.exports.CodexAppEnhancementSettings({ variant }));
    const read = () => h.flush().props.children[0][1].props.children.at(-1).props.children[1]
      .props.children[1].props.children[0].props;
    await settlePromises();
    assert.equal(read().checked, false);
    assert.equal(read().disabled, false);
    const enable = () => read().onChange({ target: { checked: true } });
    enable();
    await settlePromises();
    assert.equal(read().checked, false);
    reject = false;
    enable();
    await settlePromises();
    assert.deepEqual(keys, [['codex_app_ssh_predictions_enabled']]);
    assert.equal(read().checked, true);
    api = 'deny';
    h.window.dispatchEvent(new Event('config-updated'));
    await settlePromises();
    assert.equal(read().disabled, true);
    assert.equal(read().checked, false);
    api = 'inherit';
    h.window.dispatchEvent(new Event('config-updated'));
    await settlePromises();
    assert.equal(read().checked, true);
    h.unmount();
  }
});
