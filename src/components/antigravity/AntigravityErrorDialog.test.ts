import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import type { TFunction } from 'i18next';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { parseAntigravityFailure } from '../../utils/antigravityCliError';
import { formatAntigravitySwitchError } from '../../utils/antigravitySwitchError';
import { recoveryKind } from '../../services/antigravityRecovery';

const verify = 'https://accounts.google.com/verify?continue=a%2Fb&x=2';
const appeal = 'https://support.google.com/appeal?case=123';
const message = 'Error: Eligibility check failed: Verification required.';
const t = ((key: string) => key) as TFunction;

test('official reason and actions stay separate from renewal policy and translated fallbacks', () => {
  const raw = 'error_code=invalid_grant: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE\n' + message + '\nVerify account: ' + verify;
  assert.equal(recoveryKind('AG_WAKEUP_ERROR_JSON:{"kind":"auth_required","message":"Please sign in."}'), 'login');
  assert.equal(recoveryKind('error_code=invalid_grant: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE\nGrant revoked.'), 'login');
  assert.deepEqual(parseAntigravityFailure(formatAntigravitySwitchError(t, raw)), { message, validationUrl: verify });
  assert.deepEqual(parseAntigravityFailure(message + '\nAppeal: ' + appeal), { message, appealUrl: appeal });
  assert.deepEqual(parseAntigravityFailure(message), { message });
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_OAUTH_TIMEOUT'), 'common.shared.oauth.sessionTimeout');
  assert.equal(formatAntigravitySwitchError(t, 'ANTIGRAVITY_RENEWAL_FAILED\nError: Bad Request'), 'Error: Bad Request');
});

function controls(node: ReactNode) {
  return Children.toArray((node as {props: {children: ReactNode}}).props.children)
    .filter(isValidElement).map(element => element.props as { title?: string; onClick?: () => void; accountId?: string; url?: string; message?: string });
}

test('copying the reason, verification link and appeal link writes only the selected value', async (ctx) => {
  const writes: string[] = [];
  const fixture = loadHookModule(new URL('./AntigravityErrorDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t }) },
    '../DiagnosticDialog': { DiagnosticDialog: 'dialog' },
    '../ModalErrorMessage': { ModalErrorMessage: 'copy-error' },
    '../authorization/ExternalAuthorizationAction': { ExternalAuthorizationAction: 'browser' },
  }, { navigator: { clipboard: { writeText: async (value: string) => {
    if (value === 'denied') throw new Error('denied');
    writes.push(value);
  } } } });
  ctx.after(fixture.unmount);
  const render = (props: object) => controls(fixture.render(() => fixture.exports.AntigravityErrorActions(props)));
  const first = render({ accountId: 'a', message, validationUrl: verify });
  assert.equal(first[2].url, verify);
  assert.equal(first[2].accountId, 'a');
  first[0].onClick!();
  await settlePromises();
  first[1].onClick!();
  await settlePromises();
  const next = render({ accountId: 'b', message, appealUrl: appeal });
  assert.equal(next[1].title, 'wakeup.errorUi.copyAppealUrl');
  assert.equal(next[2].url, appeal);
  assert.equal(next[2].accountId, 'b');
  next[1].onClick!();
  await settlePromises();
  assert.deepEqual(writes, [message, verify, appeal]);
  const noLink = render({ message: 'denied' });
  assert.equal(noLink.length, 1);
  noLink[0].onClick!();
  await settlePromises();
  assert.equal(controls(fixture.flush())[1].message, 'common.shared.export.copyFailed');
});

test('verification retains the original reason, action URL and a manual legacy option', () => {
  const fixture = loadHookModule(new URL('./AntigravityErrorDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t }) },
    '../DiagnosticDialog': { DiagnosticDialog: 'dialog' },
    '../ModalErrorMessage': { ModalErrorMessage: 'copy-error' },
    '../authorization/ExternalAuthorizationAction': { ExternalAuthorizationAction: 'browser' },
  });
  let switched = 0;
  const tree = fixture.render(() => fixture.exports.AntigravityErrorMessage({
    message: message + '\nVerify account: ' + verify, onTryLegacy: () => switched++,
  }));
  const [summary, original, actions, alternative] = tree.props.children;
  assert.equal(summary.props.children, 'accounts.status.needsReauthTooltip');
  assert.equal(actions.props.validationUrl, verify);
  assert.equal(actions.props.message, message);
  assert.equal(original.type, 'div');
  assert.equal(original.props.children, message);
  const region = 'Your current account is not eligible for Antigravity, because it is not currently available in your location.';
  const output = fixture.render(() => fixture.exports.AntigravityErrorMessage({ message: region }));
  assert.equal(output.props.children[0].props.children, 'accounts.oauth.diagnostic.region');
  const denied = fixture.render(() => fixture.exports.AntigravityErrorMessage({ message: 'UNSUPPORTED_LOCATION' }));
  assert.equal(denied.props.children[0].props.children, 'accounts.oauth.diagnostic.region');
  assert.equal(denied.props.children[1].props.children, 'UNSUPPORTED_LOCATION');
  assert.equal(output.props.children[1].type, 'div');
  assert.equal(output.props.children[1].props.children, region);
  const plain = fixture.render(() => fixture.exports.AntigravityErrorMessage({ message: 'Network error' }));
  assert.equal(plain.props.children[0].props.children, 'Network error');
  assert.ok(!plain.props.children[1]);
  assert.equal(switched, 0);
  alternative.props.children[1].props.onClick();
  assert.equal(switched, 1);
});
