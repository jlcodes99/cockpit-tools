import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { deferred, loadHookModule } from '../../../tests/helpers/reactHookHarness';
import { recoveryKind } from '../../services/antigravityRecovery';
import { antigravityAuthAction } from '../../presentation/platformAccountPresentation';
import type { Account } from '../../types/account';

const account = { id: 'one', email: 'one@example.test' } as Account;

test('account actions separate missing authorization, web verification and policy restrictions', () => {
  const withError = (reason: string) => ({
    ...account, quota_error: { reason, message: reason, timestamp: 1 },
  });
  assert.equal(antigravityAuthAction(account), null);
  assert.equal(antigravityAuthAction(withError('invalid_grant')), 'login');
  assert.equal(antigravityAuthAction(withError('ANTIGRAVITY_QUOTA_AUTH_REQUIRED')), 'login');
  assert.equal(antigravityAuthAction({ ...account, disabled_reason: 'invalid_grant: expired' }), 'login');
  assert.equal(antigravityAuthAction(withError('VALIDATION_REQUIRED'), { one: 'invalid_grant' }), 'verify');
  assert.equal(antigravityAuthAction(withError('TOS_VIOLATION')), null);
  assert.equal(antigravityAuthAction(withError('ANTIGRAVITY_QUOTA_CLI_TIMEOUT')), null);
});

function findCode(node: ReactNode): { onChange: (value: string) => void; onSubmit: () => Promise<void> } | undefined {
  if (Array.isArray(node)) return node.map(findCode).find(Boolean);
  if (!isValidElement<{ children?: ReactNode }>(node)) return;
  if (node.type === 'auth-code') return node.props as ReturnType<typeof findCode>;
  for (const child of Children.toArray(node.props.children)) {
    const field = findCode(child);
    if (field) return field;
  }
}

function setup(pending = false, error = 'ANTIGRAVITY_UNIFIED_LOGIN_REQUIRED') {
  const calls: string[] = [];
  let activeId = '';
  const saved = deferred<typeof account>();
  let current = true;
  const request = {
    accountId: account.id, error, kind: recoveryKind(error),
    finish(ok: boolean) { if (current) calls.push(ok ? 'resume' : 'cancel'); current = false; },
  };
  const queue = () => current ? [request] : [];
  const store = { accounts: [{ ...account, pending_oauth: pending }], fetchAccounts: () => calls.push('refresh') };
  const fixture = loadHookModule(new URL('./AntigravityRecoveryDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../DiagnosticDialog': { DiagnosticDialog: 'dialog', DiagnosticStatus: 'status' },
    './AntigravityErrorDialog': { AntigravityErrorMessage: 'error' },
    './AntigravityAuthorizationCode': { AntigravityAuthorizationCode: 'auth-code' },
    './AntigravityCliInstallGuide': { AntigravityCliUpgradeAction: 'install' },
    '../authorization/ExternalAuthorizationAction': { ExternalAuthorizationAction: 'authorize' },
    '../../utils/privacy': { maskSensitiveValue: (email: string) => email, isPrivacyModeEnabledByDefault: () => false },
    '../../utils/account': { getAntigravityTierBadge: () => ({ label: 'Free' }) },
    '../../stores/useAccountStore': {
      useAccountStore: Object.assign((select: (state: typeof store) => unknown) => select(store), { getState: () => store }),
    },
    '../../services/antigravityRecovery': {
      recoveryKind, useAntigravityRecovery: Object.assign((select: (items: ReturnType<typeof queue>) => unknown) => select(queue()), { getState: queue }),
    },
    '../../services/authorizationBrowserService': {
      openAuthorizationLink: async (browser: string) => calls.push(browser),
    },
    '../../services/accountService': {
      prepareOAuthUrl: async (flowId: string, accountId: string) => {
        assert.ok(flowId);
        assert.equal(accountId, account.id);
        activeId = flowId;
        return 'https://example.test/login';
      },
      submitOAuthCallbackUrl: async (flowId: string, code: string) => {
        assert.equal(flowId, activeId);
        calls.push(code);
      },
      completeOAuthLogin: async (flowId: string, update: unknown, email: string) => {
        assert.equal(flowId, activeId);
        assert.equal(update, undefined);
        calls.push(email);
        return saved.promise;
      },
      cancelOAuthLogin: async (flowId: string) => { assert.equal(flowId, activeId); calls.push('abort'); },
    },
  });
  const dialog = fixture.exports.AntigravityRecoveryDialog();
  const render = () => fixture.render(() => dialog.type(dialog.props)).props;
  const submit = async () => {
    await render().primaryAction.props.onOpen('browser');
    findCode(render().children)!.onChange(' sample ');
    return findCode(render().children)!.onSubmit;
  };
  return { calls, saved, render, submit };
}

test('bind the original account, submit once, resume only after saving the same account', async () => {
  const { calls, saved, render, submit } = setup();
  const dialog = render();
  assert.equal(dialog.title, 'common.shared.oauth.reauthorizationRequired');
  assert.equal(dialog.primaryAction.props.label, 'common.reauthorize');
  assert.equal(dialog.subject, account.email);
  const send = await submit();
  const first = send();
  await send();
  assert.deepEqual(calls, ['browser', 'sample', account.email]);
  saved.resolve(account);
  await first;
  assert.deepEqual(calls, ['browser', 'sample', account.email, 'refresh', 'resume']);
});

test('wrong Google identity leaves the dialog ready for another attempt', async () => {
  const { calls, saved, render, submit } = setup(true);
  assert.equal(render().primaryAction.props.label, 'accounts.oauth.authorizeNow');
  const send = await submit();
  saved.reject(Error('ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH'));
  await send();
  assert.equal(findCode(render().children), undefined);
  assert.ok(render().primaryAction);
  assert.deepEqual(calls, ['browser', 'sample', account.email]);
  render().onClose();
  assert.equal(calls[calls.length - 1], 'cancel');
});

test('closing while exchanging the code never completes login or resumes the action', async () => {
  const { calls, render, submit } = setup();
  const send = await submit();
  const submitted = send();
  render().onClose();
  await submitted;
  assert.deepEqual(calls, ['browser', 'sample', 'abort', 'cancel']);
});

test('an official verification link takes precedence over the renewal error code', () => {
  const { render } = setup(false, 'error_code=invalid_grant: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE\nVerify account: https://example.test/verify');
  assert.equal(render().primaryAction, null);
});

test('repeated clicks during Google login preparation open one browser', async () => {
  const { calls, render } = setup();
  const open = render().primaryAction.props.onOpen;
  await Promise.all([open('browser'), open('browser')]);
  assert.deepEqual(calls, ['browser']);
});
