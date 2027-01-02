import test from 'node:test';
import assert from 'node:assert/strict';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { acpRuntimeIssue } from '../../utils/acpRuntime';

const t = (key: string) => key;
const models = [
  { id: 'one', name: 'One', reasoningEfforts: ['low', 'high'], defaultReasoningEffort: 'low' },
  { id: 'two', name: 'Two', reasoningEfforts: [], defaultReasoningEffort: null },
];
function fixture(platform: string, fixed = false, cold = false, failSave = false, needsLogin = false) {
  const calls: any[] = [];
  const fresh = deferred<any[]>();
  const account = { id: platform + '-account', api_credential_kind: platform + '_acp', api_credential_ref: 'source' };
  const data = {
    accounts: [{ id: 'oauth', email: 'login', tokens: { refresh_token: 'token' } }],
    accountsLoaded: true, fetchAccounts: async () => {},
    instances: [{ id: '__default__', isDefault: true }, { id: 'second', name: 'Second' }],
    fetchInstances: async () => {},
    switchAccount: async (...args: any[]) => calls.push(['default', ...args]),
  };
  const store = Object.assign((select: any) => select(data), { getState: () => data });
  const Dropdown = () => null;
  const ModelPicker = () => null;
  const RuntimeHelp = () => null;
  const h = loadHookModule(new URL('./useCodexPlatformLaunch.tsx', import.meta.url), {
    './AcpRuntimeHelp': { AcpRuntimeHelp: RuntimeHelp },
    '../../utils/acpRuntime': { acpRuntimeIssue },
    'react-i18next': { useTranslation: () => ({ t }) },
    '@tauri-apps/plugin-dialog': { open: async () => '/workspace' },
    '../SingleSelectDropdown': { SingleSelectDropdown: Dropdown },
    '../../types/codex': { isStandardCodexOAuthAccount: () => true },
    '../../stores/useCodexAccountStore': { useCodexAccountStore: store },
    '../../stores/useCodexInstanceStore': { useCodexInstanceStore: store },
    '../../services/acpCodexService': {
      acpSource: () => ({ platform, sourceId: 'source' }),
      getAcpPreview: async (_: unknown, instance: string) => ({
        models: cold ? [] : models, settings: { modelId: 'one', reasoningEffort: instance === 'second' ? 'low' : 'high',
          oauthAccountId: instance === 'second' ? 'oauth' : null, imageAccountIds: [], imageAccountModels: {}, workingDir: '/previous-project' },
      }),
      refreshAcpModels: () => fresh.promise,
      saveAcpLaunch: async (...args: any[]) => {
        calls.push(['save', ...args]);
        if (failSave) {
          failSave = false;
          throw new Error('save failed');
        }
        return account;
      },
      formatAcpCodexError: (_: unknown, e: string) => String(e),
    },
    '../../services/codexInstanceService': {
      updateInstance: async (args: any) => calls.push(['update', args]),
      startInstance: async (...args: any[]) => calls.push(['start', ...args]),
      switchInstanceAccount: async (...args: any[]) => calls.push(['switch', ...args]),
      executeCodexInstanceLaunchCommand: async (id: string, _terminal: unknown, _custom: unknown, options: any) =>
        calls.push(['terminal', id, options?.afterSwitch]),
      getInstanceDefaults: async () => ({ rootDir: '/profiles' }),
      createInstance: async (args: any) => { calls.push(['create', args]); return { id: 'new' }; },
    },
    '../../utils/codexDeepSeekAccess': { resolveCodexProviderBindAccountId: () => 'bound' },
    '../../utils/codexLaunchPreviewInstancePreference': { persistCodexLaunchPreviewLastInstanceId: () => {} },
    '../../utils/privacy': { maskSensitiveValue: (value: string) => value, isPrivacyModeEnabledByDefault: () => false },
    './CodexPlatformAccount': { usePlatformSummary: () => ({ name: platform, needsLogin }), usePlatformAccountData() {} },
    './CodexVisibleModelPicker': { CodexVisibleModelPicker: ModelPicker },
  });
  h.render(() => h.exports.useCodexPlatformLaunch(account, '__default__', fixed, () => {}));
  async function preview() { await settlePromises(); h.flush(); await settlePromises(); return h.flush(); }
  function nodes(item: any): any[] {
    if (Array.isArray(item)) return item.flatMap(nodes);
    return item?.props ? [item, ...nodes(item.props.children)] : [];
  }
  function options() { return nodes(h.flush().fields).filter(item => item.type === Dropdown).map(i => i.props); }
  function picker() { return nodes(h.flush().fields).find(item => item.type === ModelPicker)?.props; }
  const help = () => nodes(h.flush().fields).find(item => item.type === RuntimeHelp)?.props;
  return { h, calls, fresh, preview, options, picker, help };
}

test('a cached model still reports a missing runtime and unrelated errors keep their own message', async () => {
  const ag = fixture('antigravity');
  await ag.preview();
  ag.fresh.reject(new Error('antigravity_acp_cli_missing'));
  assert.equal((await ag.preview()).canLaunch, true);
  assert.equal(ag.help().platform, 'antigravity');
  assert.equal(ag.calls.length, 0);
  const unbound = fixture('workbuddy', false, false, false, true);
  await unbound.preview();
  unbound.fresh.reject(new Error('workbuddy_cli_login_required'));
  const stale = await unbound.preview();
  assert.equal(stale.canLaunch, false);
  await assert.rejects(stale.execute(false), /workbuddy_cli_login_required/);
  assert.equal(unbound.help(), undefined);
  assert.equal(unbound.calls.length, 0);
  const f = fixture('antigravity',false,true);
  await f.preview();
  f.fresh.reject('ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE');
  assert.equal((await f.preview()).canLaunch,false);
  assert.equal(f.help(),undefined);
});

test('chosen visible models filter the default menu and are saved after an upstream refresh', async () => {
  for (const platform of ['antigravity', 'workbuddy']) {
    const f = fixture(platform);
    await f.preview();
    f.picker().onChange(['two']);
    f.h.flush();
    f.fresh.resolve([...models, { id: 'three', name: 'Three', reasoningEfforts: [] }]);
    await f.preview();
    assert.deepEqual(Array.from(f.options()[0].options, (model: { value: string }) => model.value), ['two']);
    await f.h.flush().execute(false, false, [], {});
    assert.deepEqual(Array.from(f.calls[0][3].visibleModelIds), ['two']);
    assert.equal(f.calls[0][3].modelId, 'two');
    f.h.unmount();
  }
});
test('default CLI delegates terminal dispatch once to the backend after switching', async () => {
  const f = fixture('antigravity');
  await (await f.preview()).execute(true, true, [], {});
  const [save, switched, ...terminal] = f.calls;
  assert.equal(save[2], '__default__');
  assert.equal(switched[2].launchMode, 'cli');
  assert.ok(!f.calls.some(([type]) => type === 'update'));
  assert.deepEqual(switched.slice(0, 2), ['default', 'antigravity-account']);
  assert.equal(switched[2].launchAfterSwitch, true);
  assert.deepEqual(terminal, [['terminal', '__default__', true]]);
  f.h.unmount();
});

for (const platform of ['workbuddy', 'antigravity']) {
  test(platform + ' keeps a cached model usable during a failed refresh and permits no OAuth or images', async () => {
    const f = fixture(platform);
    const preview = await f.preview();
    assert.equal(preview.canLaunch, true);
    assert.equal(f.options()[1].value, 'high');
    f.fresh.reject('metadata offline');
    await f.preview();
    await f.h.flush().execute(true, false, [], {});
    assert.equal(f.calls[0][3].reasoningEffort, 'high');
    assert.equal(f.calls[0][3].oauthAccountId, null);
    assert.equal(f.calls[f.calls.length - 1][0], 'default');
    f.h.unmount();
  });

  test(platform + ' selects an existing instance and sends its CLI model, OAuth and image settings', async () => {
    const f = fixture(platform);
    (await f.preview()).setTarget('second');
    f.h.flush();
    await f.preview();
    const [model, effort, login] = f.options();
    assert.equal(effort.value, 'low');
    assert.equal(login.value, 'oauth');
    model.onChange('two');
    f.fresh.resolve(models);
    await f.preview();
    await f.h.flush().execute(true, true, ['images'], { images: 'gpt-image-2' });
    const saved = f.calls[0];
    assert.equal(saved[2], 'second');
    assert.equal(saved[3].modelId, 'two');
    assert.equal(saved[3].reasoningEffort, null);
    assert.equal(saved[3].oauthAccountId, 'oauth');
    assert.deepEqual(saved[3].imageAccountIds, ['images']);
    assert.ok(!f.calls.some(([type]) => type === 'update'));
    assert.equal(f.calls[1][2].pendingSwitch.launchMode, 'cli');
    assert.equal(f.calls[1][2].pendingSwitch.bindAccountId, 'bound');
    assert.deepEqual(f.calls.slice(-2).map(c => c[0]), ['start', 'terminal']);
    assert.deepEqual(f.calls[f.calls.length - 1], ['terminal', 'second', true]);
    f.h.unmount();
  });
}

test('a cold preview can launch once discovery returns, with an independent new instance', async () => {
  const f = fixture('workbuddy', false, true);
  assert.equal((await f.preview()).canLaunch, false);
  f.h.flush().setTarget('__new_acp_instance__');
  f.h.flush();
  await f.preview();
  f.fresh.resolve(models);
  const preview = await f.preview();
  assert.equal(preview.canLaunch, true);
  await preview.execute(true, false, [], {});
  assert.equal(f.calls[0][0], 'create');
  assert.equal(f.calls[1][2], 'new');
  assert.equal(f.calls[f.calls.length - 1][1], 'new');
  f.h.unmount();
});

test('the instances page prepares choices once and leaves launch to its existing transaction', async () => {
  const f = fixture('antigravity', true);
  await (await f.preview()).execute(true, false, [], {});
  assert.deepEqual(f.calls.map(c => c[0]), ['save']);
  f.h.unmount();
});

test('retrying after a failed save reuses the created home and leaves the preview selection intact', async () => {
  const f = fixture('antigravity', false, false, true);
  (await f.preview()).setTarget('__new_acp_instance__');
  const preview = await f.preview();
  await assert.rejects(preview.execute(true, false, [], {}), /save failed/);
  await f.h.flush().execute(true, false, [], {});
  assert.equal(f.calls.filter(c => c[0] === 'create').length, 1);
  assert.deepEqual(f.calls.filter(c => c[0] === 'save').map(c => c[2]), ['new', 'new']);
  assert.equal(f.calls.filter(c => c[0] === 'start').length, 1);
  f.h.unmount();
});

test('desktop and switch-only keep an old CLI directory without requiring it to exist', async () => {
  for (const [fixed, start, cli, validate] of [
    [false, false, false, false], [false, true, false, false],
    [false, true, true, true], [true, false, true, true], [true, false, false, false],
  ]) {
    const f = fixture('antigravity', fixed);
    await (await f.preview()).execute(start, cli, [], {});
    assert.equal(f.calls[0][3].workingDir, '/previous-project');
    assert.equal(f.calls[0][4], validate);
    f.h.unmount();
  }
});
