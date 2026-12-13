import test from 'node:test';
import assert from 'node:assert/strict';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { acpRuntimeIssue, acpRuntimeMembers } from '../../utils/acpRuntime';

test('runtime advice is scoped to the affected platforms and active members', () => {
  assert.deepEqual(acpRuntimeMembers(['antigravity-oauth:a','workbuddy-oauth:b','workbuddy-oauth:c','other'],['antigravity-oauth:a']),['workbuddy']);
  assert.equal(acpRuntimeIssue(new Error('workbuddy_delegate_unsupported')), 'workbuddy');
  assert.equal(acpRuntimeIssue('antigravity_acp_http_required'), 'antigravity');
  for (const code of ['acp_member_rejected','acp_model_unavailable','ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE','WORKBUDDY_DELEGATE_CATALOG_UNAVAILABLE']) {
    assert.equal(acpRuntimeIssue(code), undefined);
  }
});

test('API checks do not block rendering, and a late response cannot undo a successful recheck', async () => {
  const window = new EventTarget();
  const initial = deferred<boolean>();
  const checks: boolean[] = [];
  const t = (key:string) => key;
  const h = loadHookModule(new URL('./AcpRuntimeHelp.tsx', import.meta.url), {
    'react-i18next': {useTranslation:()=>({t})},
    '@tauri-apps/api/core': { invoke: (cmd:string,args:{force:boolean}) => {
      assert.equal(cmd,'codex_acp_runtime_ready');
      checks.push(args.force);
      return args.force ? Promise.resolve(true) : initial.promise;
    }},
    '@tauri-apps/plugin-opener': {},
    '../antigravity/AntigravityCliInstallGuide': {},
    '../../services/antigravityCliInstallService': {},
    '../../utils/acpRuntime': {},
  }, {window});
  let ready = 0;
  const render = () => h.exports.AcpRuntimeHelp({platform:'workbuddy', onReady:()=>ready++});
  assert.equal(h.render(render),null);
  const change = new Event('config-updated');
  window.dispatchEvent(Object.assign(change, {detail:{launchPathTarget:'antigravity_cli'}}));
  assert.deepEqual(checks,[false]);
  window.dispatchEvent(Object.assign(change, {detail:{launchPathTarget:'workbuddy'}}));
  await settlePromises();
  assert.equal(ready,1);
  initial.resolve(false);
  await settlePromises();
  assert.equal(h.flush(),null);
  h.unmount();
  window.dispatchEvent(change);
  assert.deepEqual(checks,[false,true]);
});
