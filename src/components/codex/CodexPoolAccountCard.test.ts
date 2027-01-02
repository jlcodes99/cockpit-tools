import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { createElement, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import zh from '../../locales/zh-CN.json';
import type { CodexAccount } from '../../types/codex';
import { projectCodexServiceAccountDisplays } from '../../utils/chatgptPlanOverview';
import { maskSensitiveValue } from '../../utils/privacy';

function nodes(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  return tree?.props ? [tree, ...nodes(tree.props.children)] : [];
}

function card() {
  const view = loadHookModule(new URL('./CodexPoolAccountCard.tsx', import.meta.url), {});
  const i18n = createInstance();
  void i18n.init({ lng: 'zh-CN', initAsync: false, resources: { 'zh-CN': { translation: zh } } });
  const account = {
    id: 'endpoint-a', account_name: 'Pool User', email: 'private@example.test', auth_mode: 'apikey',
    api_credential_kind: 'antigravity_oauth', service_source_plan_badge: { label: 'ULTRA', className: 'ultra' },
    egress_proxy: { name: 'private-proxy' }, account_note: 'private-note', tags: ['group-a'],
    api_model_mappings: [{ model: 'test' }],
  };
  const removed: string[] = [];
  const overload: string[][] = [];
  const page = {
    t: i18n.t, busy: false, selectedStatsWindow: {} as object | null, statsRangeError: '',
    maskAccountText: (text: string) => text, healthByAccountId: new Map(),
    collection: { pausedAccountIds: [] as string[], officialAccountBindings: {} as Record<string, string> },
    formatCompactNumber: (value: number) => value < 1000 ? String(value) : (value / 1000).toFixed(1) + 'K',
    formatUsdCost: (value: number) => '$' + value.toFixed(2),
    formatRequestResultDetail: () => 'request breakdown',
    handleRemoveMember: (id: string) => removed.push(id),
  };
  const props = {
    account, page, overloadCount: 0 as number | undefined, onOverload: (...args: string[]) => overload.push(args),
    usage: { requestCount: 7, successCount: 6, failureCount: 1, totalTokens: 235600, estimatedCostUsd: 2.51 } as object | undefined,
    inputText: 'input coverage' as ReactNode, disabledModelCount: 2,
    children: createElement('input', { defaultValue: 'draft' }) as ReactNode,
  };
  const tree = () => view.render(() => view.exports.CodexPoolAccountCard(props));
  const find = (name: string, value: string) => nodes(tree()).find(el => el.props[name] === value)?.props;
  const button = (section: string) => nodes(tree()).find(el => el.props['aria-controls']?.endsWith('-' + section))?.props;
  const panel = (section: string) => find('id', button(section)['aria-controls']);
  const html = () => renderToStaticMarkup(tree());
  return { props, page, html, find, button, panel, overload, removed, unmount: view.unmount };
}

test('pool cards distinguish pending stats from a quiet account and keep exact totals in titles', t => {
  const c = card();
  t.after(c.unmount);
  assert.ok(c.html().includes(`title="${(235600).toLocaleString()}"`));
  assert.match(c.html(), />235\.6K</);
  assert.match(c.html(), />\$2\.51</);
  assert.match(c.html(), /未成功 <b>1</);
  assert.match(c.html(), /codex-account-plan-badge ultra[^>]*>ULTRA</);
  assert.doesNotMatch(c.html(), /input coverage|request breakdown/);
  c.props.usage = undefined;
  c.props.inputText = null;
  assert.match(c.html(), />\$0\.00</);
  assert.doesNotMatch(c.html(), /0 Tokens/);
  c.page.selectedStatsWindow = null;
  assert.ok(c.html().includes(zh.common.loading));
  assert.doesNotMatch(c.html(), /\$0\.00|未成功/);
  c.page.statsRangeError = 'offline';
  assert.ok(c.html().includes(zh.common.unknown));
  assert.doesNotMatch(c.html(), /\$0\.00|未成功/);
});

test('an OAuth email used as the account name appears once alongside its own quota', t => {
  const c = card();
  t.after(c.unmount);
  Object.assign(c.props.account, {
    auth_mode: 'oauth', api_credential_kind: undefined, plan_type: 'TEAM', service_source_plan_badge: undefined,
    tokens: { access_token: 'test-only' },
    quota: { hourly_percentage: 99, weekly_percentage: 100 },
  });
  const text = c.html().replace(/<[^>]+>/g, '');
  assert.equal(text.split(c.props.account.email).length - 1, 1);
  assert.match(text, /TEAM.*5h 99% · 周 100%/);
});

test('pool member details show the Skydive percentage, trial and reset for the account', t => {
  const c = card();
  t.after(c.unmount);
  t.mock.method(Date, 'now', () => new Date(2026, 11, 22, 18, 23).getTime());
  Object.assign(c.props.account, {
    auth_mode: 'oauth', api_credential_kind: undefined,
    tokens: { access_token: 'test-only' },
    quota: { hourly_percentage: 99, weekly_percentage: 100, raw_data: {
      cockpit_skydive: { usage: {
        remaining_percent: 75, is_trial: true,
        reset_at: new Date(2026, 11, 22, 23, 21).getTime() / 1000,
      } },
    } },
  });
  assert.doesNotMatch(c.html(), /Skydive/);
  c.button('details').onClick();
  const html = c.html();
  assert.match(html, /<section aria-label="ChatGPT Skydive">/);
  assert.match(html, />75%<\/span>/);
  assert.ok(html.includes(zh.codex.skydive.trial));
  assert.ok(html.includes('45 / 60'));
  assert.ok(html.includes('4h 58m (12/22 23:21)'));
  assert.doesNotMatch(html, /test-only/);
  Object.assign(c.props.account, { quota: { hourly_percentage: 99, weekly_percentage: 100 } });
  assert.doesNotMatch(c.html(), /Skydive/);
});

test('pool details and settings share a slot without unmounting unsaved settings or removing a member', t => {
  const c = card();
  t.after(c.unmount);
  c.page.healthByAccountId.set(c.props.account.id, { available: true, cooldowns: [], imageGenerationStatus: 'disabled' });
  assert.equal(c.panel('settings').hidden, true);
  c.button('settings').onClick();
  assert.equal(c.panel('settings').hidden, false);
  const settings = c.panel('settings').children;
  c.button('details').onClick();
  assert.equal(c.panel('settings').hidden, true);
  assert.equal(c.panel('settings').children, settings);
  assert.equal(c.panel('details').hidden, false);
  const html = c.html();
  for (const text of ['input coverage', 'request breakdown', '图片 已禁用', '映射 1', '禁用 2', 'group-a']) {
    assert.ok(html.includes(text), text);
  }
  c.button('details').onClick();
  assert.equal(c.panel('details').hidden, true);
  c.button('settings').onClick();
  assert.equal(c.panel('settings').children, settings);
  assert.deepEqual(c.removed, []);
  c.props.children = null;
  assert.equal(c.button('settings'), undefined);
});

test('pool health prioritizes pause and cooldown while actions still target the same endpoint', t => {
  const c = card();
  t.after(c.unmount);
  const { id, account_name } = c.props.account;
  const health = { available: false, cooldowns: [{}], schedulerReason: 'unauthorized' };
  c.page.healthByAccountId.set(id, health);
  c.page.collection.pausedAccountIds = [id];
  assert.ok(c.html().includes(zh.codex.localAccess.accountPoolHealth.paused));
  c.page.collection.pausedAccountIds = [];
  assert.match(c.html(), /冷却 1/);
  health.cooldowns = [];
  assert.ok(c.html().includes(zh.codex.apiService.accountHealth.authError));
  c.find('title', zh.codex.overload.countHint).onClick();
  assert.deepEqual(c.overload, [[id, account_name]]);
  c.props.overloadCount = undefined;
  assert.equal(c.find('title', zh.codex.overload.countHint), undefined);
  const remove = () => c.find('aria-label', zh.codex.localAccess.removeMember);
  c.page.busy = true;
  assert.equal(remove().disabled, true);
  c.page.busy = false;
  remove().onClick();
  assert.deepEqual(c.removed, [id]);
});

test('masked source details and quota stay distinct from the official endpoint and locked image policy', t => {
  const c = card();
  t.after(c.unmount);
  c.page.maskAccountText = text => maskSensitiveValue(text, true);
  Object.assign(c.props.account, {
    id: 'chatgpt_plan_test', api_provider_id: 'cockpit_chatgpt_plan',
    service_source_display: { sourceId: 'source', account: {
      email: 'original@example.test', account_name: 'Original User',
      quota: { hourly_percentage: 95, weekly_percentage: 62 },
    } },
  });
  c.button('details').onClick();
  const html = c.html();
  assert.doesNotMatch(html, /original@example|Original User|private@|private-proxy|private-note|Pool User/);
  assert.ok(html.includes(zh.chatgptPlan.imagePolicyLocked));
  assert.ok(html.includes(zh.chatgptPlan.officialFlow.sourceQuota));
  assert.match(html, /95%.*62%/);
  c.find('aria-label', zh.codex.localAccess.removeMember).onClick();
  assert.deepEqual(c.removed, ['chatgpt_plan_test']);
});

test('revoked and deactivated OAuth cards display red skipped-routing badges and reauthorize quick action', t => {
  const c = card();
  t.after(c.unmount);
  const reauthorized: string[] = [];
  Object.assign(c.props.account, {
    id: 'oauth-revoked',
    auth_mode: 'oauth',
    api_credential_kind: undefined,
    requires_reauth: true,
    reauth_reason: 'refresh_token_invalidated',
  });
  Object.assign(c.props, { onReauthorize: (id: string) => reauthorized.push(id) });
  c.page.healthByAccountId.set('oauth-revoked', { available: true, cooldowns: [] });
  const html = c.html();
  assert.ok(html.includes(zh.codex.apiService.accountHealth.reauthSkipped));
  assert.ok(html.includes('data-tone="error"'));
  assert.ok(html.includes('data-revoked="true"'));
  assert.ok(html.includes(zh.common.reauthorize));
  const reauthBtn = c.find('title', zh.codex.localAccess.accountPoolHealth.dialog.reauthorizeHint);
  assert.ok(reauthBtn);
  reauthBtn.onClick();
  assert.deepEqual(reauthorized, ['oauth-revoked']);

  Object.assign(c.props.account, {
    requires_reauth: false,
    reauth_reason: undefined,
    quota_error: {
      code: 'account_deactivated',
      message: 'API 返回错误 401 [error_code:account_deactivated]',
      timestamp: 100,
    },
  });
  assert.ok(c.html().includes(zh.codex.apiService.accountHealth.deactivatedSkipped));
});

test('a linked endpoint displays Skydive from its source account and keeps its own identity for actions', t => {
  const c = card();
  t.after(c.unmount);
  const source: CodexAccount = {
    id: 'source-a', email: 'source@example.test', auth_mode: 'oauth',
    tokens: { access_token: 'test-only', id_token: 'test-only' }, created_at: 0, last_used: 0,
    quota: { hourly_percentage: 76, weekly_percentage: 72,
      raw_data: { cockpit_skydive: { usage: { remaining_percent: 44 } } },
    },
  };
  Object.assign(c.props.account, {
    id: 'chatgpt_plan_test', api_provider_id: 'cockpit_chatgpt_plan',
    api_service_source_account_id: source.id, api_credential_kind: undefined,
    quota: { raw_data: { cockpit_skydive: { usage: { remaining_percent: 12 } } } },
  });
  c.button('details').onClick();
  assert.doesNotMatch(c.html(), /Skydive/);

  const endpoint = c.props.account as unknown as CodexAccount;
  const [projected] = projectCodexServiceAccountDisplays([endpoint, source], []);
  Object.assign(c.props.account, projected);
  assert.match(c.html(), /Skydive.*>44%<\/span>/);
  assert.doesNotMatch(c.html(), />12%<\/span>/);
  c.find('aria-label', zh.codex.localAccess.removeMember).onClick();
  assert.deepEqual(c.removed, [endpoint.id]);
});
