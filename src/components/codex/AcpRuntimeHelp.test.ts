import test from 'node:test';
import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { acpRuntimeIssue, acpRuntimeMembers } from '../../utils/acpRuntime';
import type { CodexLocalAccessState, WorkbuddyCliCredits } from '../../types/codexLocalAccess';

const creditImports = {
  '../../hooks/useWorkbuddyCliCredits': {
    useWorkbuddyCliCredits: () => ({ lookup: (_: string, seed?: WorkbuddyCliCredits) => seed }),
  },
  '../workbuddy/WorkbuddyCliCreditSummary': {
    WorkbuddyCliCreditSummary: ({ credits }: { credits: WorkbuddyCliCredits }) => 'CLI credits: ' + credits.remaining,
  },
};

test('runtime advice is scoped to the affected platforms and active members', () => {
  assert.deepEqual(acpRuntimeMembers(['antigravity-oauth:a','workbuddy-oauth:b','workbuddy-oauth:c','other'],['antigravity-oauth:a']),['workbuddy']);
  assert.equal(acpRuntimeIssue(new Error('workbuddy_delegate_unsupported')), 'workbuddy');
  assert.equal(acpRuntimeIssue('antigravity_acp_http_required'), 'antigravity');
  for (const code of ['acp_member_rejected','acp_model_unavailable','ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE','WORKBUDDY_DELEGATE_CATALOG_UNAVAILABLE']) {
    assert.equal(acpRuntimeIssue(code), undefined);
  }
});

test('standalone WorkBuddy shows the bound nickname or a setup warning, not a desktop install prompt', (t) => {
  type Source = NonNullable<CodexLocalAccessState['workbuddyCli']>;
  const source: Source = { memberId: 'workbuddy-oauth:bound', version: '2.192.0', inPool: true, setupError: null };
  const members = ['workbuddy-oauth:bound', 'antigravity-oauth:other'];
  assert.deepEqual(acpRuntimeMembers(members, [], null), ['workbuddy', 'antigravity']);
  assert.deepEqual(acpRuntimeMembers(members, [], source), ['antigravity']);
  assert.deepEqual(acpRuntimeMembers(members, [], { ...source, setupError: 'cli_unavailable' }), ['antigravity']);

  const accounts = [{ id: 'other', nickname: 'Other' }, { id: 'bound', nickname: 'Example' }];
  const ui = loadHookModule(new URL('./WorkbuddyCliBadge.tsx', import.meta.url), {
    ...creditImports,
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../stores/useWorkbuddyAccountStore': {
      useWorkbuddyAccountStore: (select: (store: { accounts: typeof accounts }) => unknown) => select({ accounts }),
    },
  });
  t.after(ui.unmount);
  const render = (change: Partial<Source> = {}, paused: string[] = []) =>
    renderToStaticMarkup(ui.render(() => ui.exports.WorkbuddyCliBadge({
      source: { ...source, ...change }, paused, mask: (name: string) => name.slice(0, 1) + '***',
    })));
  const badge = render();
  assert.match(badge, /workbuddyCli\.preview/);
  assert.match(badge, /2\.192\.0/);
  assert.match(badge, /E\*\*\*/);
  assert.doesNotMatch(badge, /workbuddy-oauth|Example|Other|stopped/);
  assert.doesNotMatch(render({ memberId: 'workbuddy-oauth:missing' }), /missing|E\*\*\*/);
  assert.match(render({}, members), /accountPoolHealth\.paused/);
  assert.match(render({ inPool: false }), /workbuddyCli\.notInPool/);
  for (const [setupError, label] of [
    ['invalid_config', 'invalidConfig'], ['cli_unavailable', 'cliUnavailable'],
    ['profile_unavailable', 'profileUnavailable'], ['account_unavailable', 'accountUnavailable'],
  ]) {
    const warning = render({ setupError, inPool: false });
    assert.ok(warning.includes('workbuddyCli.' + label) && warning.includes('stopped'));
    assert.doesNotMatch(warning, /workbuddy-oauth|E\*\*\*|notInPool/);
  }
});

test('standalone CLI reports each numbered member without exposing account IDs, paths or login details', (t) => {
  type Source = NonNullable<CodexLocalAccessState['workbuddyCli']>;
  const accounts = [
    { id: 'first-id', nickname: 'Nick' },
    { id: 'second-id', nickname: 'workbuddy-oauth:second-id' },
    { id: 'third-id', nickname: 'third-id' },
    { id: 'fourth-id', nickname: 'person@example.invalid' },
  ];
  const translate = (key: string, values?: { ready: number; total: number }) =>
    values ? `${key} ${values.ready}/${values.total}` : key;
  const ui = loadHookModule(new URL('./WorkbuddyCliBadge.tsx', import.meta.url), {
    ...creditImports,
    'react-i18next': { useTranslation: () => ({ t: translate }) },
    '../../stores/useWorkbuddyAccountStore': {
      useWorkbuddyAccountStore: (select: (store: { accounts: typeof accounts }) => unknown) => select({ accounts }),
    },
  });
  t.after(ui.unmount);
  const member = (id: string, inPool = true, setupError: string | null = null) =>
    ({ memberId: 'workbuddy-oauth:' + id, inPool, setupError });
  const source: Source = { memberId: null, version: '2.192.0', inPool: true, setupError: null };
  const render = (members: Source['members'], paused: string[] = [], error: string | null = null) =>
    renderToStaticMarkup(ui.render(() => ui.exports.WorkbuddyCliBadge({
      source: { ...source, members, setupError: error }, paused, mask: (name: string) => name[0] + '***',
    })));
  const rows = [
    member('first-id'), member('second-id', true, 'identity_mismatch'),
    member('third-id', false), member('fourth-id', false, 'auth_required'),
  ];
  const mixed = render(rows, [rows[2].memberId]);
  assert.match(mixed, /<summary[^>]*>.*workbuddyCli\.ready 1\/4.*<\/summary>/);
  assert.match(mixed, /#1.*N\*\*\*.*workbuddyCli\.inPool.*#2.*identityMismatch.*#3.*accountPoolHealth\.paused.*#4.*notInPool.*authRequired/);
  assert.match(mixed, /workbuddyCli\.loginHint/);
  assert.doesNotMatch(mixed, /workbuddy-oauth|Nick|first-id|second-id|third-id|fourth-id|person@|example\.invalid/);
  const pending = render([member('first-id', true, 'identity_unverified'), member('second-id', true, 'cooldown')]);
  assert.match(pending, /ready 0\/2.*identityUnverified.*cooldown/);
  const healthy = [member('first-id'), member('second-id')];
  assert.match(render(healthy), /is-ready.*ready 2\/2/);
  const invalid = render(healthy, [], 'unexpected: X:/private/login');
  assert.match(invalid, /ready 0\/2.*invalidConfig/);
  assert.doesNotMatch(invalid, /unexpected|private|X:/);
  const single = render([rows[0]]);
  assert.match(single, /N\*\*\*/);
  assert.match(single, /workbuddyCli\.loginHint/);
  assert.doesNotMatch(single, /<details|workbuddy-oauth/);
  const credits: WorkbuddyCliCredits = {
    remaining: 10.23, expiring24h: 2, nextExpiryAt: 10, refreshing: false, stale: false, updatedAt: 1, error: null,
  };
  const current = render([{ ...rows[0], credits }]);
  assert.match(current, /<details.*CLI credits: 10.23/);
  assert.doesNotMatch(current, /workbuddy-oauth/);
  const both = render([{ ...rows[0], credits }, { ...rows[1], credits: { ...credits, remaining: 0 } }]);
  assert.match(both, /#1.*CLI credits: 10.23.*#2.*CLI credits: 0/);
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
