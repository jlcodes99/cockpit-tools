import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { isValidElement } from 'react';
import postcss from 'postcss';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

const translate = (key: string) => key;
const translations = { useTranslation: () => ({ t: translate }) };
function elements(node: unknown): any[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  return isValidElement<{ children?: unknown }>(node)
    ? [node, ...elements(node.props.children)] : [];
}

test('2FA shows an invalid field, clears it on correction and keeps querying separate from saving', async (t) => {
  let stored = 0;
  let history = 0;
  const vault = loadHookModule(new URL('../components/MfaVaultManager.tsx', import.meta.url), {
    'react-i18next': translations,
    './ResponsiveDisclosure': { ResponsiveDisclosure: 'div' },
    '../hooks/useMfaCountdown': { useMfaSecond: () => 12 },
    '../services/mfaRecoveryService': {
      loadSavedMfaRecords: () => [], loadMfaHistoryRecords: () => [],
      subscribeMfaRecovery() {}, subscribeMfaVault() {},
      rememberMfaQuery: async () => { history++; },
      updateSavedMfaRecords: async (update: (items: unknown[]) => unknown[]) => { stored = update([]).length; },
    },
  });
  t.after(vault.unmount);
  vault.render(vault.exports.MfaVaultManager);
  const input = () => elements(vault.flush()).find(node => node.props.id === 'mfa-credential-input');
  const button = (label: string) => elements(vault.flush()).find(node =>
    node.type === 'button' && node.props.children?.includes?.(label));
  const query = () => button('twoFactorAuth.btnQuery');
  const save = () => button('twoFactorAuth.btnSaveToFavorites');
  assert.ok(query().props.disabled && save().props.disabled);
  input().props.onChange({ target: { value: '***' } });
  query().props.onClick();
  assert.equal(input().props['aria-invalid'], true);
  assert.equal(history, 0);
  input().props.onChange({ target: { value: 'JBSWY3DPEHPK3PXP' } });
  assert.equal(input().props['aria-invalid'], false);
  input().props.onKeyDown({ key: 'Enter' });
  assert.equal(history, 1);
  assert.equal(stored, 0);
  assert.match(elements(vault.flush()).find(node => node.props.className === 'query-result-code').props.children, /^\d{6}$/);
  await save().props.onClick();
  assert.equal(stored, 1);
});

test('2FA adapts to the available width instead of forcing a wide table', () => {
  const mfa = postcss.parse(readFileSync(new URL('./TwoFactorAuthPage.css', import.meta.url), 'utf8'));
  const responsive: string[] = [];
  mfa.walkAtRules('container', rule => { responsive.push(rule.params.split(' ')[0]); });
  assert.ok(responsive.includes('mfa-vault'));
  mfa.walkRules('.tfa-table', rule => {
    rule.walkDecls('min-width', decl => { assert.ok(parseFloat(decl.value) < 580); });
  });
});
