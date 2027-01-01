import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { splitMfaAccountName } from '../utils/mfaVault';
import { maskSensitiveValue, PRIVACY_MODE_CHANGED_EVENT } from '../utils/privacy';

test('quick codes mask every option, reveal only the selection and copy the fresh code', async () => {
  const records = [
    { id: 'a', accountName: 'alice@example.test', secret: 'first-fixture' },
    { id: 'b', accountName: 'bob@example.test', secret: 'second-fixture' },
    { id: 'c', accountName: '', secret: 'unnamed-key' },
  ];
  let token = '123456';
  let clipboard = '';
  const window = Object.assign(new EventTarget(), { setTimeout() {} });
  const view = loadHookModule(new URL('./MfaQuickCodeSelect.tsx', import.meta.url), {
    '../hooks/useMfaCountdown': { useMfaCountdown: () => 20 },
    '../services/mfaRecoveryService': { loadSavedMfaRecords: () => records, subscribeMfaVault: () => () => {} },
    '../utils/mfaVault': { getMfaOtpToken: () => token },
    '../utils/privacy': { maskSensitiveValue, PRIVACY_MODE_CHANGED_EVENT, isPrivacyModeEnabledByDefault: () => true },
    './SingleSelectDropdown': { SingleSelectDropdown: 'select' },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  }, { window, navigator: { clipboard: { writeText: async (code: string) => { clipboard = code; } } } });
  view.render(() => view.exports.MfaQuickCodeSelect({}));
  const read = () => {
    const [picker, output] = view.flush().props.children[1].props.children;
    const [value, toggle, copy] = output.props.children;
    return { options: picker.props.options, change: picker.props.onChange,
      code: value.props.children, toggle: toggle && toggle.props.onClick, copy: copy.props.onClick };
  };
  let panel = read();
  assert.equal(panel.code, '••••••');
  assert.doesNotMatch(JSON.stringify(panel.options), /alice|bob|example|fixture|unnamed-key/);
  assert.equal(panel.options[2].label, 'mfaQuick.unnamedSecret 3');
  token = '987654';
  await panel.copy();
  assert.equal(clipboard, token);
  assert.equal(read().code, '••••••');
  panel.toggle();
  panel = read();
  assert.equal(panel.code, token);
  assert.equal(panel.options[0].label, records[0].accountName);
  assert.notEqual(panel.options[1].label, records[1].accountName);
  panel.change('b');
  assert.equal(read().code, '••••••');
  read().toggle();
  assert.equal(read().options[1].label, records[1].accountName);
  read().toggle();
  assert.equal(read().code, '••••••');
  read().change('c');
  read().toggle();
  assert.doesNotMatch(JSON.stringify(read().options), /unnamed-key/);
  const privacy = (detail: boolean) =>
    window.dispatchEvent(Object.assign(new Event(PRIVACY_MODE_CHANGED_EVENT), { detail }));
  privacy(false);
  assert.equal(read().code, token);
  assert.equal(read().toggle, false);
  privacy(true);
  assert.equal(read().code, '••••••');
  assert.equal(read().options[0].label, maskSensitiveValue(records[0].accountName, true));
  view.unmount();
});

test('reauthorization prefers a linked 2FA secret or an unambiguous account email', t => {
  const records = [
    { id: 'other', accountName: 'other@example.test', secret: 'other-fixture' },
    { id: 'by-email', accountName: ' OpenAI: Alice@EXAMPLE.test ', secret: 'email-fixture' },
    { id: 'same-email-other-issuer', accountName: 'GitHub: alice@example.test', secret: 'github-fixture' },
    { id: 'by-secret', accountName: 'Authenticator label', secret: 'linked-fixture' },
    { id: 'old', accountName: 'bob@example.test', secret: 'old-fixture' },
    { id: 'new', accountName: 'bob@example.test', secret: 'new-fixture' },
  ];
  const window = new EventTarget();
  const view = loadHookModule(new URL('./MfaQuickCodeSelect.tsx', import.meta.url), {
    '../hooks/useMfaCountdown': { useMfaCountdown: () => 20 },
    '../services/mfaRecoveryService': { loadSavedMfaRecords: () => records, subscribeMfaVault: () => () => {} },
    '../utils/mfaVault': {
      getMfaOtpToken: (secret: string) => secret,
      splitMfaAccountName,
      toMfaSecretIdentity: (secret: string) => secret.toLowerCase(),
    },
    '../utils/privacy': { maskSensitiveValue, PRIVACY_MODE_CHANGED_EVENT, isPrivacyModeEnabledByDefault: () => true },
    './SingleSelectDropdown': { SingleSelectDropdown: 'select' },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  }, { window });
  t.after(view.unmount);
  const read = (preferredAccount: { name: string; secret?: string }) => {
    const panel = view.render(() => view.exports.MfaQuickCodeSelect({
      preferredAccount: { ...preferredAccount, issuers: ['openai', 'chatgpt', 'codex'] },
    }));
    const [picker, output] = panel.props.children[1].props.children;
    const [value, , copy] = output.props.children;
    return { selected: picker.props.value, code: value.props.children, copyDisabled: copy.props.disabled };
  };

  assert.deepEqual(read({ name: 'alice@example.test' }), { selected: 'by-email', code: '••••••', copyDisabled: false });
  assert.deepEqual(read({ name: 'alice@example.test', secret: 'LINKED-FIXTURE' }), {
    selected: 'by-secret', code: '••••••', copyDisabled: false,
  });
  assert.deepEqual(read({ name: 'alice@example.test', secret: 'account-only-fixture' }), {
    selected: 'linked-account', code: '••••••', copyDisabled: false,
  });
  assert.deepEqual(read({ name: 'bob@example.test' }), { selected: '', code: '—', copyDisabled: true });
  assert.deepEqual(read({ name: 'missing@example.test' }), { selected: '', code: '—', copyDisabled: true });
});
