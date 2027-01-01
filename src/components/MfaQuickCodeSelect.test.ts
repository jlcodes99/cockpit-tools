import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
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
