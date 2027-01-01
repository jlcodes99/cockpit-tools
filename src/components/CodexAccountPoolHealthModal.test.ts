import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import zh from '../locales/zh-CN.json';
import type { Account } from '../types/account';
import type { CodexLocalAccessCollection } from '../types/codexLocalAccess';
import { buildCodexApiServiceAccountView } from '../utils/codexApiServiceAccountView';
import { formatAccountPoolHealthDetail, summarizeAccountPoolHealth } from './codex/codexLocalAccessModalModel';

test('stale ACP quota explains the availability gap without offering recovery or hiding real failures', async context => {
  const i18n = createInstance();
  await i18n.init({ lng: 'zh-CN', resources: { 'zh-CN': { translation: zh } } });
  const t = i18n.t.bind(i18n);
  const hook = loadHookModule(new URL('./CodexAccountPoolHealthModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t, i18n }) },
    '@tauri-apps/api/event': { listen: async () => () => {} },
    '../presentation/platformAccountPresentation': { buildCodexAccountPresentation: () => ({}) },
    '../services/codexLocalAccessService': {},
    './ModalErrorMessage': {
      useModalErrorState: () => ({ set() {} }),
      ModalErrorMessage: () => null,
    },
  });
  context.after(hook.unmount);
  const accountIds = ['a', 'b', 'c', 'd'].map(id => 'antigravity-oauth:' + id);
  const render = (stale: boolean, auth = false, paused = false, maskAccountText?: (name: string) => string) => {
    const collection = {
      accountIds, gatewayMode: 'native', pausedAccountIds: paused ? [accountIds[0]] : [],
    } as CodexLocalAccessCollection;
    const view = buildCodexApiServiceAccountView([], collection, {
      antigravityChecked: true, workbuddyChecked: true, workbuddyAccounts: [],
      antigravityAccounts: ['a', 'b', 'c', 'd'].map((id): Account => ({
        id, email: id + '@example.invalid', pending_oauth: auth && id === 'b',
        token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: '' },
        created_at: 1, last_used: 1,
        quota: { models: [], last_updated: 1, quota_data_stale: stale && id === 'a' },
      })),
    });
    const state = { accountHealth: [], accountPoolHealth: [], collection };
    const summary = summarizeAccountPoolHealth(view.healthAccounts, accountIds, state, view.unconfirmedAccountIds);
    const markup = renderToStaticMarkup(hook.render(() => hook.exports.CodexAccountPoolHealthModal({
      isOpen: true, accountIds, accounts: view.healthAccounts, unconfirmedCount: summary.unconfirmed,
      unconfirmedAccountIds: view.unconfirmedAccountIds, pausedAccountIds: collection.pausedAccountIds,
      accountHealth: [], accountPoolHealth: [], actionBusy: false, maskAccountText,
    })));
    return { markup, summary, hint: formatAccountPoolHealthDetail(t, summary) };
  };

  const pending = render(true);
  assert.match(pending.hint, /可用 3\/4.*异常 0.*待确认 1/);
  assert.match(pending.markup, /待确认 1/);
  assert.match(pending.markup, /尚未取得最新账号或额度信息/);
  assert.doesNotMatch(pending.markup, /当前没有待展示的异常|恢复|重新授权/);
  const mixed = render(true, true);
  assert.equal(mixed.summary.authError, 1);
  assert.match(mixed.markup, /尚未取得最新账号或额度信息/);
  assert.match(mixed.markup, /b@example\.invalid/);
  assert.doesNotMatch(mixed.markup, /a@example\.invalid/);
  const masked = render(true, true, false, name => name.slice(0, 1) + '***');
  assert.match(masked.markup, /b\*\*\*/);
  assert.doesNotMatch(masked.markup, /@example\.invalid/);
  const paused = render(true, false, true);
  assert.equal(paused.summary.unconfirmed, 0);
  assert.equal(paused.summary.abnormal, 0);
  const ready = render(false);
  assert.match(ready.hint, /可用 4\/4/);
  assert.doesNotMatch(ready.hint, /待确认/);
  assert.match(ready.markup, /当前没有待展示的异常/);

  const cliIds = ['linked', 'unbound', 'desktop-expired'].map(id => 'workbuddy-oauth:' + id);
  const cli = buildCodexApiServiceAccountView([], {
    accountIds: cliIds, gatewayMode: 'native',
  } as CodexLocalAccessCollection, {
    workbuddyChecked: true, antigravityChecked: true, antigravityAccounts: [],
    workbuddyAccounts: ['linked','unbound','desktop-expired'].map(id => ({
      id, email: id + '@example.invalid', status: 'reauth_required', access_token: '', created_at: 1, last_used: 1,
    })),
    workbuddyCli: new Map([0, 2].map(index => [cliIds[index], {
      memberId: cliIds[index], inPool: true, setupError: index === 0 ? 'auth_required' : null,
    }])),
  });
  const cliMarkup = renderToStaticMarkup(hook.render(() => hook.exports.CodexAccountPoolHealthModal({
    isOpen: true, accountIds: cliIds, accounts: cli.healthAccounts, unconfirmedCount: 0,
    accountHealth: [], accountPoolHealth: [], actionBusy: false, maskAccountText: () => '***',
  })));
  assert.match(cliMarkup, /WorkBuddy CLI · 需要重新登录/);
  assert.match(cliMarkup, /未绑定独立 CLI 账号/);
  assert.doesNotMatch(cliMarkup, /OAuth 授权可能已失效|@example\.invalid|workbuddy-oauth:/);
});
