import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness.ts';
import { parseCodexSwitchAuthFailure } from '../utils/codexSwitchAuthFailure.ts';

function collectText(node: any): string[] {
  if (node == null || typeof node === 'boolean') return [];
  if (typeof node === 'string' || typeof node === 'number') return [String(node)];
  if (Array.isArray(node)) return node.flatMap(collectText);
  if (typeof node === 'object') return collectText(node.props?.children);
  return [];
}

function collectElements(node: any): any[] {
  if (!node || typeof node !== 'object') return [];
  if (Array.isArray(node)) return node.flatMap(collectElements);
  return [node, ...collectElements(node.props?.children)];
}

function mountModal() {
  const events = new EventTarget();
  const switches: unknown[][] = [];
  const addAccountRequests: unknown[] = [];
  let nativeHandler: ((event: { payload: unknown }) => void) | null = null;
  const Icon = () => null;
  const imports: Record<string, unknown> = {
    './DialogFrame': { DialogSurface: 'div' },
    './useCodexCountryProgress': { useCodexCountryProgress: () => {} },
    '../utils/codexCountryProgress': { countryProgressLines: () => [] },
    '../utils/codexProxyCountry': { codexCountryErrorKey: () => null, codexCountryErrorValues: () => ({}) },
    '../utils/codexAccountDisplayName': { resolveCodexAccountDisplayName: (a: any) => a?.id || 'acc' },
    'lucide-react': { AlertTriangle: Icon, Check: Icon, Circle: Icon, Minus: Icon, RefreshCw: Icon, X: Icon },
    '@tauri-apps/api/event': {
      listen: async (_name: string, handler: (event: { payload: unknown }) => void) => {
        nativeHandler = handler;
        return () => { nativeHandler = null; };
      },
    },
    '@tauri-apps/api/core': { invoke: async () => false },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en', resolvedLanguage: 'en' } }) },
    '../stores/useCodexAccountStore': {
      useCodexAccountStore: Object.assign(
        (selector: (store: any) => unknown) => selector({ accounts: [{ id: 'acc-2' }] }),
        {
          getState: () => ({
            switchAccount: async (accountId: string, options: unknown) => {
              switches.push([accountId, options]);
            },
          }),
        },
      ),
    },
    '../services/codexLocalAccessService': { appendCodexLocalAccessAccounts: async () => ({ syncedAccountIds: [], skippedAccounts: [] }) },
    '../utils/codexAddAccountRequest': {
      requestCodexOpenAddAccount: (request: unknown) => { addAccountRequests.push(request); },
    },
    '../utils/codexCredentialProgress': { conciseCodexCredentialFailure: (msg: string) => msg },
    '../utils/codexProxyEnginePrerequisite': {
      presentProxyEnginePrerequisite: () => {},
      proxyEnginePrerequisiteKey: () => null,
    },
    './codex/CodexProxyCountryReset': { CodexProxyCountryReset: () => null },
    '../utils/proxyManagementNavigation': { openProxyManagement: () => {} },
    '../utils/codexLaunchProgress': { codexLaunchCanEditProxy: () => false, codexLaunchErrorKey: () => null },
    '../utils/codexSwitchAuthFailure': { parseCodexSwitchAuthFailure },
    '../utils/windowsOperationError': { parseWindowsOperationError: () => null },
    './CodexSwitchProgressModal.css': {},
  };
  const h = loadHookModule(new URL('./CodexSwitchProgressModal.tsx', import.meta.url), imports, {
    window: Object.assign(events, { setTimeout: () => 1, clearTimeout: () => {} }),
    document: { body: {} },
    CustomEvent,
    console,
    Intl,
  });
  const render = () => h.render(() => h.exports.CodexSwitchProgressModal());
  render();
  const emitNative = async (payload: unknown) => {
    await settlePromises();
    assert.ok(nativeHandler, 'expected codex:switch-progress listener');
    nativeHandler({ payload });
    await settlePromises();
    return render();
  };
  return { render, emitNative, switches, addAccountRequests };
}

test('CodexSwitchProgressModal distinguishes closed-desktop skip from launch-disabled skip', async () => {
  const closed = mountModal();
  await closed.emitNative({ accountId: 'acc-2', step: 'credentials', stepStatus: 'running', progress: 4 });
  const closedTree = await closed.emitNative({
    accountId: 'acc-2',
    step: 'startClient',
    stepStatus: 'skipped',
    progress: 96,
    details: { desktopWasClosed: true },
  });
  const closedTexts = collectText(closedTree);
  assert.ok(closedTexts.includes('codex.switchProgress.detail.desktopWasClosed'));
  assert.ok(!closedTexts.includes('codex.switchProgress.detail.launchDisabled'));

  const disabled = mountModal();
  await disabled.emitNative({ accountId: 'acc-2', step: 'credentials', stepStatus: 'running', progress: 4 });
  const disabledTree = await disabled.emitNative({
    accountId: 'acc-2',
    step: 'startClient',
    stepStatus: 'skipped',
    progress: 96,
    details: { launchDisabled: true },
  });
  const disabledTexts = collectText(disabledTree);
  assert.ok(disabledTexts.includes('codex.switchProgress.detail.launchDisabled'));
  assert.ok(!disabledTexts.includes('codex.switchProgress.detail.desktopWasClosed'));
});

for (const retryLaunchAfterSwitch of [false, true]) {
  test(`CodexSwitchProgressModal preserves retryLaunchAfterSwitch=${retryLaunchAfterSwitch} on native failure retry`, async () => {
    const modal = mountModal();
    await modal.emitNative({ accountId: 'acc-2', step: 'credentials', stepStatus: 'running', progress: 4 });
    const errorTree = await modal.emitNative({
      accountId: 'acc-2',
      type: 'error',
      error: 'network timeout',
      canRetry: true,
      retryLaunchAfterSwitch,
    });
    const retryBtn = collectElements(errorTree).find(
      (el) => el.type === 'button' && collectText(el).includes('common.retry'),
    );
    assert.ok(retryBtn, 'expected retry button');
    await retryBtn.props.onClick();
    assert.equal(modal.switches.length, 1);
    const [accountId, options] = modal.switches[0] as [string, Record<string, unknown>];
    assert.equal(accountId, 'acc-2');
    assert.equal(options.launchAfterSwitch, retryLaunchAfterSwitch);
    assert.equal(options.launchMode, undefined);
    assert.equal(options.modelRouting, undefined);
  });

  test(`CodexSwitchProgressModal parses native CODEX_SWITCH_AUTH_REQUIRED and preserves retryLaunchAfterSwitch=${retryLaunchAfterSwitch}`, async () => {
    const modal = mountModal();
    const nativeError =
      'CODEX_SWITCH_AUTH_REQUIRED:' +
      JSON.stringify({
        accountId: 'acc-2',
        reasonCode: 'refresh_token_expired',
        apiOnlyAvailable: false,
        accessTokenExpiresAt: null,
        message: 'Token expired',
      });
    await modal.emitNative({ accountId: 'acc-2', step: 'credentials', stepStatus: 'running', progress: 4 });
    const authTree = await modal.emitNative({
      accountId: 'acc-2',
      type: 'error',
      error: nativeError,
      canRetry: false,
      retryLaunchAfterSwitch,
    });
    const reauthBtn = collectElements(authTree).find(
      (el) => el.type === 'button' && collectText(el).includes('common.reauthorize'),
    );
    assert.ok(reauthBtn, 'expected reauthorize button for native CODEX_SWITCH_AUTH_REQUIRED');
    reauthBtn.props.onClick();
    assert.equal(modal.addAccountRequests.length, 1);
    assert.equal((modal.addAccountRequests[0] as any).retrySwitchLaunchAfterSwitch, retryLaunchAfterSwitch);
  });
}

test('CodexSwitchProgressModal yields ownership when automatic restart hands off to instance launch', async () => {
  const modal = mountModal();
  const runningTree = await modal.emitNative({
    accountId: 'acc-2',
    step: 'credentials',
    stepStatus: 'running',
    progress: 4,
  });
  assert.notEqual(runningTree, null);

  const handedOff = await modal.emitNative({
    accountId: 'acc-2',
    step: 'startClient',
    stepStatus: 'running',
    progress: 86,
    details: { handoffToInstanceLaunch: true },
  });
  assert.equal(handedOff, null);

  const afterLaunchError = await modal.emitNative({
    accountId: 'acc-2',
    type: 'error',
    error: 'launch unconfirmed',
    canRetry: true,
    retryLaunchAfterSwitch: true,
  });
  assert.equal(afterLaunchError, null);
});
