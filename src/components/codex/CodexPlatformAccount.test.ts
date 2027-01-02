import test from 'node:test';
import { createElement } from 'react';
import assert from 'node:assert/strict';
import * as codebuddyPlanBadge from '../../presentation/codebuddyPlanBadge';
import { getCodexPlanBadgePresentation } from '../../types/codex';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

function nodes(item: any): any[] {
  if (Array.isArray(item)) return item.flatMap(nodes);
  return item?.props ? [item, ...nodes(item.props.children)] : [];
}

function platformView(classic = false, cli?: { id: string; name: string; credits: { remaining: number } }) {
  const cliQueries: string[] = [];
  const antigravity = { id: 'ag', email: 'ag@example.invalid', quota: { subscription_tier: 'ULTRA' } };
  const credits = () => null;
  const quota = () => null;
  function store(account: typeof antigravity) {
    const state = { accounts: [account], fetchAccounts: async () => {} };
    return Object.assign((pick: any) => pick(state), { getState: () => state });
  }
  const view = loadHookModule(new URL('./CodexPlatformAccount.tsx', import.meta.url), {
    '../layout/InterfaceLayout': { useInterfaceLayout: () => ({ classic }) },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../../stores/useAccountStore': { useAccountStore: store(antigravity) },
    '../../stores/useCodebuddyCliLoginStore': {
      useCodebuddyCliLoginStore: Object.assign((pick: any) => pick({ accounts: cli ? [cli] : [] }), { getState: () => ({ load() {} }) }),
      cliMemberId: (id: string) => 'workbuddy-oauth:' + id,
    },
    '../../hooks/useWorkbuddyCliCredits': { useWorkbuddyCliCredits: () => ({
      lookup: () => undefined, refresh: async (id: string) => { cliQueries.push(id); },
    }) },
    '../workbuddy/WorkbuddyCliCreditSummary': { WorkbuddyCliCreditSummary: credits },
    '../../presentation/codebuddyPlanBadge': codebuddyPlanBadge,
    '../../utils/account': { getAntigravityTierBadge: (q: any) => ({ label: q.subscription_tier, className: 'ultra' }) },
    '../../presentation/platformAccountPresentation': {
      getAntigravityQuotaDisplayItems: () => [{ key: 'gemini:5h', percentage: 77 }],
      formatAntigravityAvailableCredits: () => '0', antigravityAuthAction: () => null,
    },
    '../../utils/platformMeta': { getPlatformLabel: (p: string) => p, renderPlatformIcon: (p: string) => 'icon-' + p },
    '../AntigravityQuotaSection': { AntigravityQuotaSection: quota },
    '../../services/acpCodexService': { acpSource: (a: any) => a.source },
    './AcpCodexLaunch.css': {},
  });
  return { view, credits, quota, cliQueries };
}

const signedIn = { id: 'wb', name: 'WB source', planType: 'UNKNOWN', credits: { remaining: 42, planType: 'PRO' } };
for (const platform of ['workbuddy', 'antigravity']) {
  for (const classic of [false, true]) test(platform + ' keeps identity, quota and pin actions in each Codex view, classic=' + classic, () => {
    const { view, credits, quota } = platformView(classic, signedIn);
    const wb = platform === 'workbuddy';
    const source = { platform, sourceId: wb ? 'wb' : 'ag' };
    for (const [mode, buttonClass] of [['grid', 'card-action-btn'], ['table', 'action-btn'], ['compact', 'codex-compact-switch-btn']]) {
      const actions: string[] = [];
      const tree = view.render(() => view.exports.CodexPlatformAccount({
        view: mode, account: { source, email: 'outdated', plan_type: 'old', pinned: true },
        pinAction: createElement('button', {
          className: buttonClass, 'data-quick': 'pin-account', 'data-quick-menu': true,
          onClick: () => actions.push('pin'),
        }),
        mask: (label: string) => 'masked ' + label, selected: true, current: false,
        onLaunch: () => actions.push('launch'), onDelete: () => actions.push('delete'),
      }));
      const all = nodes(tree);
      assert.ok(all.some(n => n.props.children === 'icon-' + (wb ? 'codebuddy_cli' : platform)));
      assert.ok(all.some(n => n.props.title === (wb ? 'masked WB source' : 'masked ag@example.invalid')));
      assert.ok(all.some(n => n.props.children === (wb ? 'PRO' : 'ULTRA')));
      const usage = all.find(n => n.type === (wb ? credits : quota)).props;
      assert.equal(wb ? usage.credits.remaining : usage.items[0].percentage, wb ? 42 : 77);
      if (!wb) {
        const label = all.find(n => n.props.className === 'quota-credits-label');
        assert.equal(label?.props.children, 'common.shared.credits.availableAiCredits · 0');
        assert.equal(label?.props.title, label?.props.children);
      }
      assert.deepEqual(all.filter(n => n.type === 'input').map(n => n.props.type), ['checkbox']);
      const buttons = all.filter(n => n.type === 'button');
      for (const button of buttons) {
        assert.ok(button.props.className.split(' ').includes(buttonClass));
        button.props.onClick();
      }
      assert.deepEqual(actions, ['launch', 'pin', 'delete']);
      assert.ok(buttons[1].props['data-quick-menu']);
      if (mode === 'table') assert.equal(all.filter(n => n.type === 'td').length, 6);
    }
    view.unmount();
  });
}

test('instance options derive the same platform plans as the cards even with an old UNKNOWN snapshot', () => {
  const { view } = platformView(false, signedIn);
  const accounts = [
    { id: 'first', api_credential_kind: 'workbuddy_acp', plan_type: 'UNKNOWN', source: { platform: 'workbuddy', sourceId: 'wb' } },
    { id: 'second', source: { platform: 'antigravity', sourceId: 'ag' } },
    { id: 'third', plan_type: 'TEAM' },
  ];
  const displayed = view.render(() => view.exports.useCodexInstanceAccountPlans(accounts));
  assert.equal(getCodexPlanBadgePresentation(displayed[0]).label, 'PRO');
  assert.match(displayed[0].service_source_plan_badge.className, /\bpro\b/);
  assert.equal(displayed[1].service_source_plan_badge.label, 'ULTRA');
  assert.equal(displayed[2], accounts[2]);
  assert.equal(accounts[0].plan_type, 'UNKNOWN');
  view.unmount();
});

test('Codex displays and refreshes the independent login when the desktop account is stale or missing', async () => {
  for (const id of ['wb', 'codebuddy_cli_personal']) {
    const { view, cliQueries } = platformView(false, { id, name: 'CLI identity', credits: { remaining: 123 } });
    const data = view.render(() => view.exports.usePlatformSummary({ platform: 'workbuddy', sourceId: id }));
    assert.equal(data.name, 'CodeBuddy CLI');
    assert.equal(data.label, 'CLI identity');
    assert.equal(data.quota.props.credits.remaining, 123);
    await data.refresh();
    assert.deepEqual(cliQueries, ['workbuddy-oauth:' + id]);
    view.unmount();
  }
});

test('an old desktop reference without a CLI login can only refresh its saved login list', async () => {
  const { view, cliQueries } = platformView();
  const data = view.render(() => view.exports.usePlatformSummary({ platform: 'workbuddy', sourceId: 'wb' }));
  assert.equal(data.needsLogin, true);
  assert.equal(data.updated, '');
  assert.ok(data.quota.props.children.includes('nav.codebuddyCli'));
  await data.refresh();
  assert.deepEqual(cliQueries, []);
  view.unmount();
});
