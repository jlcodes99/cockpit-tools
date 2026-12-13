import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import type { ProxyAccountPlatform } from '../../utils/proxyManagementNavigation';

function elements(node: any): any[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  return node?.props ? [node, ...elements(node.props.children)] : [];
}

function workspace(platform?: ProxyAccountPlatform, accountId?: string) {
  const shared = {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../utils/proxyManagementNavigation': { PROXY_ACCOUNT_PLATFORMS: ['codex', 'antigravity', 'cursor'] },
    './useCodexProxyExitEditor': { useCodexProxyAccountName: () => String },
    '../SingleSelectDropdown': { SingleSelectDropdown: 'platform-select' },
  };
  const panel = loadHookModule(new URL('./ProxyManagementSections.tsx', import.meta.url), {
    ...shared,
    '../PlatformProxySettings': {},
    '../antigravity/AntigravityProxyAccountDialog': {},
    './CodexProxyAccountsPage': { CodexProxyAccountsPage: 'codex-accounts' },
    './ProviderProxyAccounts': { ProviderProxyAccounts: 'provider-accounts' },
    './CodexProxyWorkspaceContext': {},
    './CodexProxyDirectHosts': {},
    '../../stores/useAccountStore': {},
    '../../stores/useAntigravityProxyStore': {},
    '../../utils/account': {},
    '../../utils/platformMeta': { getPlatformLabel: String, renderPlatformIcon: () => null },
    '../../utils/codexProxyPresentation': {},
  });
  let section = platform ? 'accounts' : 'resources';
  const h = loadHookModule(new URL('./CodexProxyWorkspace.tsx', import.meta.url), {
    ...shared,
    './ProxyManagementSections': panel.exports,
    './CodexProxyWorkspaceContext': { useCodexProxyWorkspace: () => ({
      section, accounts: [], traffic: { ready: false }, goSection: (id: string) => { section = id; },
    }) },
    './codexProxySections': {
      PROXY_SECTION_IDS: ['resources', 'accounts'],
      PROXY_SECTION_ICONS: { resources: 'i', accounts: 'i' },
      PROXY_SECTION_COMPONENTS: { resources: 'resources', settings: 'settings', logs: 'logs' },
      PROXY_DIAGNOSTIC_IDS: ['settings', 'logs'],
      PROXY_SECTION_LABEL_KEYS: { resources: 'resources', accounts: 'accounts', settings: 'settings', logs: 'logs' },
    },
    './CodexAccountPlanBadge': {},
    '../../utils/codexAccountProxy': { canUseCodexAccountProxy: () => true },
    '../../utils/codexProxyTraffic': {},
  });
  h.render(() => h.exports.CodexProxyWorkspace({ platform, accountId }));
  return {
    click(label: string) {
      const buttons = elements(h.flush()).filter((node) => node.type === 'button').reverse();
      const target = buttons.find(({ props }) =>
        props.children === label || (Array.isArray(props.children) && props.children.includes(label))
        || elements(props.children).some((child) => child.props.children === label));
      assert.ok(target, `missing button: ${label}`);
      target.props.onClick();
      h.flush();
    },
    accounts() {
      const entry = elements(h.flush()).find((node) => node.type === panel.exports.ProxyPlatformAccounts);
      assert.ok(entry);
      const items = elements(panel.render(() => entry.type(entry.props)));
      return {
        select: items.find((node) => node.type === 'platform-select').props,
        provider: items.find((node) => node.type === 'provider-accounts')?.props,
      };
    },
  };
}

test('proxy account platform survives diagnostics, its return button, and primary tab navigation', () => {
  const page = workspace();
  page.click('accounts');
  assert.equal(page.accounts().select.value, 'codex');
  page.accounts().select.onChange('cursor');
  page.click('codex.proxy.manager.tools');
  page.click('logs');
  page.click('accounts');
  assert.equal(page.accounts().provider.platform, 'cursor');
  page.click('resources');
  page.click('accounts');
  assert.equal(page.accounts().select.value, 'cursor');
});

test('a new shortcut targets only its own platform and account, independently of previous visits', () => {
  const page = workspace('cursor', 'deep-link');
  assert.equal(page.accounts().provider.accountId, 'deep-link');
  page.accounts().select.onChange('antigravity');
  page.click('codex.proxy.manager.tools');
  page.click('codex.proxy.manager.tools');
  assert.equal(page.accounts().select.value, 'antigravity');
  page.accounts().select.onChange('cursor');
  assert.equal(page.accounts().provider.accountId, 'deep-link');
  const other = workspace('antigravity', 'another-account');
  other.accounts().select.onChange('cursor');
  assert.equal(other.accounts().provider.accountId, undefined);
});
