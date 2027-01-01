import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

test('WXIDE secondary OAuth uses the registered CodeBuddy CN commands and argument names', async () => {
  const calls: Array<{ command: string; args?: unknown }> = [];
  const start = {
    loginId: 'wxide-login-1',
    verificationUri: 'data:image/png;base64,cXItZml4dHVyZQ==',
    expiresIn: 120,
    intervalSeconds: 2,
  };
  const account = { id: 'wxide-account-1', email: 'wxide@example.com' };
  const { exports: service } = loadHookModule(
    new URL('./codebuddyCnService.ts', import.meta.url),
    {
      '@tauri-apps/api/core': {
        async invoke(command: string, args?: unknown) {
          calls.push({ command, args });
          if (command === 'codebuddy_cn_wxide_login_start') return start;
          if (command === 'codebuddy_cn_wxide_login_complete') return account;
          return undefined;
        },
      },
    },
  );

  assert.deepEqual(await service.startCodebuddyCnWxideOAuthLogin(), start);
  assert.deepEqual(await service.completeCodebuddyCnWxideOAuthLogin('wxide-login-1'), account);
  await service.cancelCodebuddyCnWxideOAuthLogin('wxide-login-1');

  assert.deepEqual(JSON.parse(JSON.stringify(calls)), [
    { command: 'codebuddy_cn_wxide_login_start' },
    { command: 'codebuddy_cn_wxide_login_complete', args: { loginId: 'wxide-login-1' } },
    { command: 'codebuddy_cn_wxide_login_cancel', args: { loginId: 'wxide-login-1' } },
  ]);
});

function loadAddAccountHook() {
  const noOp = () => {};
  const noOpAsync = async () => {};
  const translate = (key: string) => key;
  const timers: Array<() => void> = [];
  const browserEvents = { addEventListener: noOp, removeEventListener: noOp };
  const hook = loadHookModule(new URL('../hooks/useProviderAccountsPage.ts', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: translate, i18n: { language: 'en' } }) },
    '../components/ModalErrorMessage': { useModalErrorState: () => ({ set: noOp }) },
    './useAccountsOverviewFilterState': {
      useAccountsOverviewFilterState: (_scope: string, _field: string, fallback: () => unknown) =>
        hook.hooks.useState(fallback),
    },
    './useDurableUiSetting': {
      useDurableUiSetting: () => null,
      useDurableUiBooleanSetting: () => hook.hooks.useState(false),
    },
    './useDropdownPanelPlacement': { useDropdownPanelPlacement: () => ({}) },
    './useEnterConfirm': { useEnterConfirm: noOp },
    './useEscClose': { useEscClose: noOp },
    './useExportJsonModal': { useExportJsonModal: () => ({}) },
    '../utils/accountSyncEvents': {
      emitAccountsChanged: noOpAsync,
      normalizeProviderPagePlatformId: () => 'codebuddy_cn',
    },
  }, {
    document: browserEvents,
    window: browserEvents,
    setTimeout: (callback: () => void) => timers.push(callback),
  });

  const cancelled: string[] = [];
  const started: string[] = [];
  const completed: string[] = [];
  const scans: Array<ReturnType<typeof deferred<unknown>>> = [];
  function oauthService(method: string) {
    return {
      async startLogin() {
        const loginId = `${method}-${started.length}`;
        started.push(loginId);
        return { loginId, verificationUri: `${method}-url`, expiresIn: 600, intervalSeconds: 2 };
      },
      completeLogin(loginId: string) {
        completed.push(loginId);
        const scan = deferred<unknown>();
        scans.push(scan);
        return scan.promise;
      },
      async cancelLogin(loginId: string) {
        cancelled.push(loginId);
      },
    };
  }
  const config = {
    platformKey: 'codebuddy_cn',
    oauthLogPrefix: 'test',
    exportFilePrefix: 'test',
    store: { accounts: [], fetchAccounts: noOpAsync },
    dataService: {},
    oauthService: oauthService('browser'),
    secondaryOauth: oauthService('wechat'),
  };
  hook.render(() => hook.exports.useProviderAccountsPage(config));
  return { hook, cancelled, started, completed, scans, timers };
}

test('switching login methods and closing the modal cancel their active OAuth sessions', async () => {
  const { hook, cancelled, completed, scans } = loadAddAccountHook();
  hook.flush().openAddModal('oauth');
  hook.flush();
  await settlePromises();

  hook.flush().selectOauthMethod('secondary');
  await settlePromises();
  assert.equal(hook.flush().oauthUrl, 'wechat-url');
  assert.deepEqual(completed, ['browser-0', 'wechat-1']);
  assert.deepEqual(cancelled, ['browser-0']);

  hook.flush().selectOauthMethod('primary');
  await settlePromises();
  assert.equal(hook.flush().oauthUrl, 'browser-url');
  assert.deepEqual(cancelled, ['browser-0', 'wechat-1']);

  hook.flush().closeAddModal();
  scans[1].resolve(undefined);
  await settlePromises();

  assert.deepEqual(cancelled, ['browser-0', 'wechat-1', 'browser-2']);
  assert.equal(hook.flush().showAddModal, false);
  assert.equal(hook.flush().oauthUrl, null);
  assert.equal(hook.flush().addStatus, 'idle');
  hook.unmount();
});

test('a successful scan does not prefetch another QR code or close a reopened modal', async () => {
  const { hook, started, scans, timers } = loadAddAccountHook();
  hook.flush().openAddModal('oauth');
  hook.flush();
  await settlePromises();

  hook.flush().selectOauthMethod('secondary');
  await settlePromises();
  scans[1].resolve(undefined);
  await settlePromises();

  assert.equal(hook.flush().addStatus, 'success');
  assert.deepEqual(started, ['browser-0', 'wechat-1']);
  assert.equal(timers.length, 1);

  hook.flush().closeAddModal();
  hook.flush().openAddModal('oauth');
  hook.flush();
  await settlePromises();
  timers[0]();
  assert.equal(hook.flush().showAddModal, true);
  assert.deepEqual(started, ['browser-0', 'wechat-1', 'browser-2']);
  hook.unmount();
});
