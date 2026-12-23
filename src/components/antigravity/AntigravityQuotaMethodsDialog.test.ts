import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function setup() {
  const calls: string[] = [];
  const urls: string[] = [];
  const write = deferred<void>();
  let failure = '';
  let failQuery = false;
  const harness = loadHookModule(new URL('./AntigravityQuotaMethodsDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string, args?: {method: string}) => args?.method ?? key }) },
    '../DiagnosticDialog': { DiagnosticDialog: 'dialog', DiagnosticStatus: 'status' },
    '../../services/accountService': {
      setAntigravityDirectQuota: (id: string, on: boolean) => { calls.push(`save ${id} ${on}`); return write.promise; },
    },
    '../../stores/useAccountStore': { useAccountStore: { getState: () => ({
      fetchAccounts: async () => { calls.push('reload'); },
      refreshQuota: async (id: string) => {
        calls.push('refresh ' + id);
        if (failQuery) throw new Error('failed');
      },
    }) } },
    '../ModalErrorMessage': {
      ModalErrorMessage: 'feedback',
      useModalErrorState: () => ({
        clear: () => { failure = ''; },
        report: (value: string) => { failure = value; },
      }),
    },
    '@tauri-apps/plugin-opener': { openUrl: async (url: string) => {
      urls.push(url);
      if (urls.length === 1) throw new Error('browser unavailable');
    } },
  });
  const render = (options = {}) => harness.render(() => harness.exports.AntigravityQuotaMethodsDialog({
    subject: 'u***@example.test',
    account: { id: 'a', email: 'user@example.test', token: {}, ...options },
    onClose: () => calls.push('close'),
  })).props;
  return { render, calls, write, urls, error: () => failure, rejectQuery: () => { failQuery = true; } };
}

test('quota dialog shows risk and public sources without changing the account', async () => {
  const { render, calls, urls, error } = setup();
  const dialog = render();
  assert.equal(dialog.subject, 'u***@example.test');
  assert.equal(dialog.context, 'accounts.agyQuota.official');
  const [official, risk, actions] = dialog.children;
  assert.equal(official.props.title, 'accounts.agyQuota.official');
  assert.deepEqual([...risk.props.children.props.children], ['accounts.agyQuota.directWarning', ' ', 'accounts.agyQuota.directScope']);
  for (const button of actions.props.children) {
    button.props.onClick();
    await settlePromises();
    assert.equal(error(), urls.length === 1 ? 'common.shared.authorizationBrowser.launchFailed' : '');
  }
  assert.deepEqual(urls, ['https://antigravity.google/terms/', 'https://antigravity.google/docs/faq/']);
  assert.deepEqual(calls, []);
});

test('only explicit selection changes a failed account, once, before refreshing', async () => {
  const { render, calls, write } = setup();
  const quota = { models: [{ percentage: 0 }], last_updated: 10 };
  assert.equal(render({ quota }).primaryAction, false);
  assert.equal(render({ pending_oauth: true }).primaryAction, false);
  const account = { quota, agy_quota_check: { error: { reason: 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE' } } };
  const action = render(account).primaryAction.props;
  assert.equal(action.children, 'accounts.agyQuota.enableDirect');
  const first = action.onClick();
  await action.onClick();
  assert.equal(render(account).primaryAction.props.disabled, true);
  assert.deepEqual(calls, ['save a true']);
  write.resolve();
  await first;
  assert.deepEqual(calls, ['save a true', 'reload', 'refresh a', 'close']);
});

test('direct lookup can always be turned off and refresh failure leaves the method dialog open', async () => {
  const { render, calls, write, rejectQuery, error } = setup();
  const dialog = render({ direct_quota: true, quota: { models: [{ percentage: 86 }] } });
  assert.equal(dialog.context, 'accounts.agyQuota.directRisk');
  assert.equal(dialog.primaryAction.props.children, 'accounts.agyQuota.restoreCli');
  rejectQuery();
  write.resolve();
  await dialog.primaryAction.props.onClick();
  assert.deepEqual(calls, ['save a false', 'reload', 'refresh a']);
  assert.equal(error(), 'accounts.agyQuota.switchedFailed');
});

test('a rejected preference save does not trigger a quota call', async () => {
  const { render, calls, write, error } = setup();
  const request = render().primaryAction.props.onClick();
  write.reject(new Error('failed'));
  await request;
  assert.deepEqual(calls, ['save a true']);
  assert.equal(error(), 'common.operationFailedTitle');
});
