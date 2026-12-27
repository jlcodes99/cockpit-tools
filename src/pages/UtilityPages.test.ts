import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { readFileSync } from 'node:fs';
import { isValidElement } from 'react';
import postcss from 'postcss';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import * as mfaVault from '../utils/mfaVault';
import type { MfaRecord } from '../utils/mfaVault';
import type { MfaRecoveryStatus } from '../services/mfaRecoveryService';

const translate = (key: string) => key;
const translations = { useTranslation: () => ({ t: translate }) };
function elements(node: unknown): any[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  return isValidElement<{ children?: unknown }>(node)
    ? [node, ...elements(node.props.children)] : [];
}

const alice = { id: 'alice', accountName: 'Example:alice', time: 1000, secret: 'JBSWY3DPEHPK3PXP' };
const bob = { id: 'bob', accountName: 'Other:bob', time: 2000, secret: 'GEZDGNBVGY3TQOJQ' };

function mountVault(t: TestContext, saved: MfaRecord[], history: MfaRecord[] = []) {
  let publish: () => void;
  let setRecovery: (status: MfaRecoveryStatus) => void;
  let second = 29;
  const copy = t.mock.fn();
  const generate = t.mock.fn(mfaVault.getMfaOtpToken);
  const confirm = t.mock.fn(async () => true);
  const saveExportFile = t.mock.fn(async (_data: string, _name: string) => {});
  const rememberMfaQuery = t.mock.fn(async () => {});
  const startMfaRecovery = t.mock.fn(async () => {});
  const buildMfaMigrationQrPages = t.mock.fn((source: MfaRecord[]) => source.map(({ id }) => ({
    svg: `svg-${id}`, dataUrl: `image-${id}`, count: 1,
  })));
  const vault = loadHookModule(new URL('../components/MfaVaultManager.tsx', import.meta.url), {
    'react-i18next': translations,
    '../hooks/useClipboardFeedback': { useClipboardFeedback: () => ({ copy }) },
    '../hooks/useDurableUiSetting': { useDurableUiSetting: () => '2' },
    '../hooks/useMfaCountdown': { useMfaSecond: () => second },
    '../utils/mfaVault': { ...mfaVault, getMfaOtpToken: generate },
    '@tauri-apps/plugin-dialog': { confirm },
    '../services/mfaExport': { saveExportFile },
    '../utils/mfaMigrationQr': { buildMfaMigrationQrPages },
    '../services/mfaRecoveryService': {
      loadSavedMfaRecords: () => saved, loadMfaHistoryRecords: () => history,
      subscribeMfaRecovery(listener: typeof setRecovery) { setRecovery = listener; },
      subscribeMfaVault(listener: typeof publish) { publish = listener; },
      rememberMfaQuery, startMfaRecovery,
      updateSavedMfaRecords: async (update: (items: MfaRecord[]) => MfaRecord[]) => {
        saved = update(saved);
        publish();
      },
    },
  });
  t.after(vault.unmount);
  vault.render(vault.exports.MfaVaultManager);
  const nodes = () => elements(vault.flush());
  const input = () => nodes().find(node => node.props.id === 'mfa-credential-input');
  const buttons = (label: string) => nodes().filter(node => node.type === 'button'
    && (node.props.children?.includes?.(label) || node.props.title === label));
  const button = (label: string) => buttons(label)[0];
  const search = (value: string) => nodes().find(node => node.props.type === 'search').props.onChange({ target: { value } });
  const switchTab = (name: string) => nodes().find(node => node.props.items).props.onChange(name);
  const checkboxes = () => nodes().filter(node => node.props.type === 'checkbox');
  return {
    nodes, input, button, buttons, search, switchTab, checkboxes, copy, confirm, saveExportFile, generate,
    rememberMfaQuery, buildMfaMigrationQrPages, startMfaRecovery,
    saved: () => saved, tick: (now: number) => { second = now; },
    recover: (status: MfaRecoveryStatus) => setRecovery(status),
  };
}

test('2FA shows an invalid field, clears it on correction and keeps querying separate from saving', async (t) => {
  const { input, button, nodes, saved, rememberMfaQuery } = mountVault(t, []);
  const query = () => button('twoFactorAuth.btnQuery');
  const save = () => button('twoFactorAuth.btnSaveToFavorites');
  assert.ok(query().props.disabled && save().props.disabled);
  input().props.onChange({ target: { value: '***' } });
  query().props.onClick();
  assert.equal(input().props['aria-invalid'], true);
  assert.equal(rememberMfaQuery.mock.callCount(), 0);
  input().props.onChange({ target: { value: 'JBSWY3DPEHPK3PXP' } });
  assert.equal(input().props['aria-invalid'], false);
  input().props.onKeyDown({ key: 'Enter' });
  assert.equal(rememberMfaQuery.mock.callCount(), 1);
  assert.equal(saved().length, 0);
  assert.match(nodes().find(node => node.props.className === 'query-result-code').props.children, /^\d{6}$/);
  await save().props.onClick();
  assert.equal(saved().length, 1);
  button('common.clear').props.onClick();
  assert.equal(input().props.value, '');
  assert.ok(!nodes().some(node => node.props.className === 'query-result-code'));
  assert.equal(saved().length, 1);
});

test('2FA copies a fresh code at the rollover and shows individual timers only for mixed periods', t => {
  let now = 29;
  t.mock.method(Date, 'now', () => now * 1000);
  const configured = { ...bob, secret: `otpauth://totp/Bob?secret=${bob.secret}&period=60&digits=8` };
  const view = mountVault(t, [alice, configured], [bob]);
  const timers = () => view.nodes().filter(node => node.props.className === 'mfa-countdown');
  const codes = () => view.nodes().filter(node => node.props.className === 'tfa-code-cell');
  assert.deepEqual(timers().map(node => node.props['data-expiring']), [true, false]);
  assert.deepEqual(codes().map(node => node.props.children.length), [6, 8]);
  const copyFirst = view.button('mfaVault.copyCode');
  now = 30;
  copyFirst.props.onClick();
  assert.equal(view.copy.mock.calls[0].arguments[1], mfaVault.getMfaOtpToken(alice.secret));
  view.tick(now);
  view.search('alice');
  assert.equal(timers().length, 1);
  assert.equal(timers()[0].props['data-expiring'], false);
  view.search('');
  view.switchTab('history');
  assert.equal(view.checkboxes().length, 0);
  view.button('twoFactorAuth.actionReload').props.onClick();
  assert.equal(view.input().props.value, bob.secret);
  assert.equal(view.rememberMfaQuery.mock.callCount(), 0);
  assert.equal(view.nodes().find(node => node.props.className === 'query-result-code').props.children,
    mfaVault.getMfaOtpToken(bob.secret));
});

test('2FA reuses codes between ticks and updates at either period boundary or a clock jump', t => {
  let now = 29;
  t.mock.method(Date, 'now', () => now * 1000);
  const other = { ...bob, secret: `otpauth://totp/Bob?secret=${bob.secret}&period=45` };
  const view = mountVault(t, [alice, other]);
  const codesAt = (time: number) => {
    now = time;
    view.tick(now);
    const codes = view.nodes().filter(node => node.props.className === 'tfa-code-cell');
    assert.deepEqual(codes.map(node => node.props.children), [alice, other].map(row => mfaVault.getMfaOtpToken(row.secret)));
  };
  codesAt(30);
  const count = view.generate.mock.callCount();
  codesAt(31);
  codesAt(44);
  assert.equal(view.generate.mock.callCount(), count);
  codesAt(45);
  codesAt(60);
  codesAt(151);
  codesAt(28);
});

test('2FA migration uses selected rows, JSON always backs up the entire list, and selection can be cleared', async t => {
  const view = mountVault(t, [alice, bob]);
  view.search('Example');
  view.checkboxes()[0].props.onChange();
  assert.equal(view.buttons('messages.clearSelection').length, 1);
  await view.button('mfaVault.exportBackup').props.onClick();
  const json = view.saveExportFile.mock.calls[0].arguments[0];
  assert.deepEqual(JSON.parse(json).map((row: MfaRecord) => row.accountName), [alice.accountName, bob.accountName]);
  view.button('mfaVault.exportMigrationQr').props.onClick();
  assert.deepEqual(view.buildMfaMigrationQrPages.mock.calls[0].arguments[0], [alice]);
  view.nodes().find(node => node.type === 'dialog').props.onCancel();
  view.button('messages.clearSelection').props.onClick();
  assert.equal(view.checkboxes()[0].props.checked, false);
  view.button('mfaVault.exportMigrationQr').props.onClick();
  assert.deepEqual(view.buildMfaMigrationQrPages.mock.calls[1].arguments[0], [alice, bob]);
});

test('2FA keeps separate sort orders and edits the right saved record after sorting', async t => {
  const view = mountVault(t, [alice, bob], [alice, bob]);
  const names = () => view.nodes().filter(node => node.props.className === 'mfa-account-name').map(node => node.props.children);
  const sort = () => view.nodes().find(node => node.props.className === 'tfa-sort-toggle').props.onClick();
  const editor = () => view.nodes().find(node => node.props.title === 'mfaVault.editAccountHint');
  sort();
  sort();
  assert.deepEqual(names(), ['bob', 'alice']);
  view.switchTab('history');
  assert.deepEqual(names(), ['alice', 'bob']);
  assert.equal(view.button('mfaVault.editAccountName'), undefined);
  view.switchTab('saved');
  assert.deepEqual(names(), ['bob', 'alice']);
  view.button('mfaVault.editAccountName').props.onClick();
  editor().props.onChange({ target: { value: 'discard' } });
  editor().props.onKeyDown({ key: 'Escape', nativeEvent: {}, preventDefault() {} });
  assert.equal(editor(), undefined);
  view.button('mfaVault.editAccountName').props.onClick();
  assert.equal(editor().props.value, bob.accountName);
  editor().props.onChange({ target: { value: 'Other:robert' } });
  await view.button('mfaVault.saveAccountName').props.onClick();
  assert.equal(view.saved()[0].accountName, alice.accountName);
  assert.equal(view.saved()[1].accountName, 'Other:robert');
  assert.equal(view.saved()[1].secret, bob.secret);
});

test('2FA keeps QR save failures in the dialog and removes the error on paging or closing', async t => {
  const view = mountVault(t, [alice, bob]);
  const dialog = () => view.nodes().find(node => node.type === 'dialog');
  const errors = (tree: any[]) => tree.filter(node => node.props.role === 'alert');
  view.saveExportFile.mock.mockImplementation(async () => { throw Error('failed'); });
  view.button('mfaVault.exportMigrationQr').props.onClick();
  assert.equal(view.button('mfaVault.migrationPrevious').props.disabled, true);
  await view.button('mfaVault.migrationSaveImage').props.onClick();
  assert.equal(errors(elements(dialog()))[0].props.children, 'mfaVault.exportFailed');
  assert.equal(errors(view.nodes()).length, 1);
  view.button('mfaVault.migrationNext').props.onClick();
  assert.equal(errors(view.nodes()).length, 0);
  assert.equal(view.button('mfaVault.migrationNext').props.disabled, true);
  await view.button('mfaVault.migrationSaveImage').props.onClick();
  assert.equal(view.saveExportFile.mock.calls[1].arguments[0], 'svg-bob');
  dialog().props.onClose();
  assert.equal(errors(view.nodes()).length, 0);
  const pending = deferred<void>();
  view.saveExportFile.mock.mockImplementation(() => pending.promise);
  view.button('mfaVault.exportMigrationQr').props.onClick();
  const saving = view.button('mfaVault.migrationSaveImage').props.onClick();
  assert.ok(view.button('mfaVault.migrationSaveImage').props.disabled);
  dialog().props.onCancel();
  pending.reject(new Error('closed'));
  await saving;
  assert.equal(errors(view.nodes()).length, 0);
  view.button('mfaVault.exportMigrationQr').props.onClick();
  assert.equal(errors(view.nodes()).length, 0);
});

test('2FA deletes only filtered selections and ignores a repeated click during confirmation', async t => {
  const view = mountVault(t, [alice, bob]);
  const confirmation = deferred<boolean>();
  view.confirm.mock.mockImplementation(() => confirmation.promise);
  view.checkboxes()[0].props.onChange();
  view.search('Other');
  assert.equal(view.checkboxes()[0].props.checked, false);
  view.checkboxes()[0].props.onChange();
  const remove = view.button('mfaVault.batchDelete').props.onClick;
  const pending = remove();
  await remove();
  assert.equal(view.confirm.mock.callCount(), 1);
  assert.ok(view.checkboxes().every(box => box.props.disabled));
  confirmation.resolve(true);
  await pending;
  assert.deepEqual(view.saved(), [alice]);
  assert.equal(view.buttons('messages.clearSelection').length, 0);
  view.search('');
  assert.equal(view.checkboxes()[0].props.disabled, false);
});

test('2FA shows recovery and retry separately from empty lists or no matches', t => {
  const view = mountVault(t, []);
  const empty = () => view.nodes().find(node => node.props.className === 'mfa-empty');
  assert.ok(empty());
  for (const status of ['running', 'restoring', 'checkpoint-required', 'failed'] as const) {
    view.recover(status);
    assert.equal(empty(), undefined);
    assert.ok(view.nodes().some(node => node.props.role === 'alert' || node.props.role === 'status'));
  }
  view.button('common.retry').props.onClick();
  assert.equal(view.startMfaRecovery.mock.callCount(), 1);
  view.recover('complete');
  view.search('missing');
  assert.ok(elements(empty()).some(node => node.props.children === 'mfaVault.noSearchResults'));
  view.button('common.clear').props.onClick();
  assert.ok(elements(empty()).some(node => node.props.children === 'mfaVault.noData'));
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
