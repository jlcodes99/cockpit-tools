import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('a relay prefill opens one shared API key dialog without changing the selected Codex tab', t => {
  const tabs = ['overview', 'providers', 'instances', 'sessions', 'wakeup', 'quota-history', 'top-layout'];
  const noop = () => null;
  const dialog = () => null;
  const view = loadHookModule(new URL('./CodexAccountsView.tsx', import.meta.url), {
    './CodexAddAccountDialog': { CodexAddAccountDialog: dialog },
    './CodexAccountsOverviewPanel': { CodexAccountsOverviewPanel: noop },
    './CodexInstancesPage': { CodexInstancesContent: noop },
    './CodexOAuthBindingModal': { CodexOAuthBindingModal: noop },
    '../components/CodexOverviewTabsHeader': { CodexOverviewTabsHeader: noop },
    '../components/AccountFormReadDialog': {},
    '../components/account-guide/model': { hasGuideRequest: () => false },
    '../components/codex/CodexDeviceRestrictions': { CodexDeviceRestrictions: noop },
    '../components/codex/CodexExternalImportProgress': {},
    '../components/codex/CodexLaunchPreviewModal': {},
    '../components/codex/CodexCliLaunchDialog': {},
    '../components/codex/CodexSessionManager': { CodexSessionManager: noop },
    '../components/codex/CodexWakeupContent': { CodexWakeupContent: noop },
    '../components/codex/CodexModelProviderManager': { CodexModelProviderManager: noop },
    '../components/codex/CodexTopLayoutPage': { CodexTopLayoutPage: noop },
    '../components/codex/CodexQuotaHistoryPage': { CodexQuotaHistoryPage: noop },
    '../components/codex/codexPageRegistry': { codexPageRegistry: () => tabs.map(id => ({ id })) },
    '../hooks/useCodexTopLayoutPreference': { useCodexTopLayoutPreference: () => ({}) },
    '../utils/codexTopLayoutPreferences': { normalizeCodexTopLayout: () => ({ order: tabs }) },
    '../stores/useRemoteEnvironmentStore': { LOCAL_ENVIRONMENT_ID: 'local', useRemoteEnvironmentStore: () => 'local' },
    '../stores/useCodexPelicanStore': { useCodexPelicanStore: noop },
    '../utils/proxyManagementNavigation': {},
    '../utils/codexModelRoutingValue': { codexServiceModelScope: noop },
    '../utils/codexAccountDisplayName': {},
    '../presentation/platformAccountPresentation': {},
    '../types/codex': {},
  }, { window: new EventTarget() });
  t.after(view.unmount);
  for (const activeTab of tabs) {
    const result = view.render(() => view.exports.CodexAccountsView({
      active: true, activeTab, showAddModal: true, addTab: 'apikey', apiKeyInput: 'relay-fixture',
      t: (key: string) => key, accounts: [], apiKeyEditorRead: { status: 'ready' },
      externalImportProgress: { visible: false }, setActiveTab: () => assert.fail('unexpected tab change'),
      renderCockpitApiServicePanel: noop, renderApiKeyUsageDetailModal: noop, renderQuotaErrorDetailModal: noop,
    }));
    const dialogs = Children.toArray(result.props.children).filter(child =>
      isValidElement(child) && child.type === dialog);
    assert.equal(dialogs.length, 1, activeTab);
    const modal = dialogs[0];
    assert.ok(isValidElement<{ showAddModal: boolean; addTab: string; apiKeyInput: string }>(modal));
    assert.equal(modal.props.showAddModal, true);
    assert.equal(modal.props.addTab, 'apikey');
    assert.equal(modal.props.apiKeyInput, 'relay-fixture');
  }
});

test('saved and preset providers can share a name without exposing or selecting the wrong key', t => {
  const calls: string[] = [];
  const placeholder = () => null;
  const select = () => null;
  const view = loadHookModule(new URL('./CodexAccountApiKeyForm.tsx', import.meta.url), {
    '@tauri-apps/plugin-opener': {},
    '../components/ModalErrorMessage': { ModalErrorMessage: placeholder },
    '../components/SingleSelectDropdown': { SingleSelectDropdown: select },
    '../components/apiKeyFun/RelayRouteSelect': { RelayRouteSelect: placeholder },
    '../components/codex/OpenAIUsageSettingsDialog': { OpenAIUsageKeyField: placeholder },
    '../utils/codexProviderPresets': {
      CODEX_API_PROVIDER_CUSTOM_ID: 'custom',
      CODEX_API_PROVIDER_PRESETS: [{ id: 'preset', name: 'Demo', baseUrls: ['https://example.test'] }],
      resolveOllamaLocalPlaceholderKey: () => '',
    },
    '../utils/openaiOfficialUsage': { isOpenAIOfficialUsageUrl: () => false },
  });
  t.after(view.unmount);
  const saved = { id: 'preset', name: 'Demo', baseUrl: 'https://saved.example.test',
    apiKeys: [{ id: 'key', name: 'Production', apiKey: 'fixture-private-value' }] };
  const form = view.render(() => view.exports.CodexAccountApiKeyForm({
    addStatus: 'idle', apiProviderPresetId: 'custom', apiModelCatalogDraft: [], apiKeyInput: 'draft',
    apiBaseUrlInput: saved.baseUrl, managedProviders: [saved], selectedManagedProvider: saved,
    sponsorApiProviderTemplates: [], formatCodexManagedApiKeyOptionLabel: () => 'Production (masked)',
    handleSelectManagedProvider: (id: string) => calls.push('stored ' + id),
    handleSelectApiProviderPreset: (id: string) => calls.push('preset ' + id),
    t: (key: string, fallback: unknown) => typeof fallback === 'string' ? fallback : key,
  }));
  type Picker = { value: string; options: { value: string; searchText?: string }[]; onChange: (id: string) => void };
  const pickers: Picker[] = [];
  const walk = (node: ReactNode) => Children.forEach(node, child => {
    if (!isValidElement<Picker & { children?: ReactNode }>(child)) return;
    if (child.type === select) pickers.push(child.props);
    else walk(child.props.children);
  });
  walk(form);
  const { options, onChange, value } = pickers[0];
  assert.equal(value, 'saved:preset');
  assert.deepEqual(Array.from(options, entry => entry.value), ['custom', 'saved:preset', 'preset']);
  assert.match(options[1].searchText ?? '', /saved\.example\.test.*Production/);
  assert.doesNotMatch(JSON.stringify(options), /fixture-private-value/);
  onChange(options[1].value);
  onChange(options[2].value);
  assert.deepEqual(calls, ['stored preset', 'preset preset']);
});
