import test from 'node:test';
import assert from 'node:assert/strict';
import { isValidElement, type ReactElement } from 'react';
import { deferred, loadHookModule, settlePromises } from '../../../../tests/helpers/reactHookHarness';

function all(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(all);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...all(node.props.children)];
}

function fixture() {
  const state = {
    selectedAccountIds: ['b'], accounts: [
      { id: 'a', email: 'one@example.invalid' }, { id: 'b', email: 'two@example.invalid' },
      { id: 'api', email: 'key@example.invalid', api: true }, { id: 'web', email: 'web@example.invalid', web: true },
    ], draft: { model: 'initial', effort: 'medium' },
  };
  const row = { accountId: 'b', enabled: true, intervalMinutes: 15, model: 'saved', effort: 'high', nextAt: 100 };
  const saved: Array<Record<string, unknown>> = [];
  const pending = deferred<unknown>();
  const t = (key: string) => key;
  const store = (fn: (s: typeof state) => unknown) => fn(state);
  const errors = { clear() {}, report(e: string) { assert.fail(e); } };
  const h = loadHookModule(new URL('./PelicanMonitor.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t }) },
    '@tauri-apps/api/event': { listen: async () => () => {} },
    '../../../stores/useCodexAccountStore': { useCodexAccountStore: store },
    '../../../stores/useCodexPelicanStore': { useCodexPelicanStore: store },
    '../../../types/codex': { isCodexApiKeyAccount: (a: any) => a.api, isCodexWebSessionAccount: (a: any) => a.web },
    '../../../services/codexPelicanService': {
      monitorSchedules: async () => [row],
      setMonitorSchedule: async (settings: Record<string, unknown>) => { saved.push({ ...settings }); return { ...settings }; },
      monitorHistory: async (id: string) => id === 'b' ? pending.promise : {
        items: [{ id: 2, model: 'latest', status: 'normal', checkedAt: 1, effort: 'high' }], hasMore: false,
      },
    },
    './pelicanSetupModel': { pelicanAccountContext: () => [] },
    './PelicanAccountSummary': { PelicanPlanBadge: 'badge' },
    './pelicanUtils': { pelicanError: String },
    '../../SingleSelectDropdown': { SingleSelectDropdown: 'picker' },
    '../../ModalErrorMessage': { ModalErrorMessage: 'error', useModalErrorState: () => errors },
  });
  const open = async () => {
    h.render(() => h.exports.PelicanMonitor({ mask: () => '***' }));
    await settlePromises();
    return all(h.flush());
  };
  return { h, open, row, saved, pending };
}

test('scheduled test opens on the selected eligible login with its saved values and masked account options', async ctx => {
  const { h, open, row } = fixture();
  ctx.after(h.unmount);
  const nodes = await open();
  const picker = nodes.find(node => node.type === 'picker')!.props;
  assert.equal(picker.value, 'b');
  assert.equal(picker.options.length, 2);
  assert.ok(picker.options.every((option: any) => !option.label.includes('@') && option.badge.type === 'badge'));
  assert.equal(nodes.find(node => node.props.saved)?.props.saved.model, row.model);
  picker.onChange('a');
  assert.ok(all(h.flush()).some(node => node.props.accountId === 'a' && node.props.saved === undefined));
});

test('invalid edits cannot block stopping a schedule or overwrite the stored model and interval', async ctx => {
  const { h, open, row, saved } = fixture();
  ctx.after(h.unmount);
  await open();
  const fields = all(h.render(() => {
    const parent = all(h.exports.PelicanMonitor({ mask: () => '***' }));
    const editor = parent.find(node => node.props.saved)!;
    return (editor.type as any)({ ...editor.props, setBusy() {}, onSaved() {} });
  })).filter(node => node.type === 'input');
  fields[0].props.onChange({ target: { value: 'edited' } });
  fields[1].props.onChange({ target: { value: '0' } });
  const updated = all(h.flush());
  assert.equal(updated.find(node => node.props.type === 'submit')?.props.disabled, true);
  updated.find(node => node.props.children === 'common.disable')!.props.onClick();
  await settlePromises();
  assert.deepEqual(saved, [{ accountId: 'b', enabled: false, model: row.model, effort: 'high', intervalMinutes: 15 }]);
});

test('a slow history page from the previously selected account cannot replace the new account history', async ctx => {
  const { h, open, pending } = fixture();
  ctx.after(h.unmount);
  await open();
  let accountId = 'b';
  h.render(() => {
    const parent = all(h.exports.PelicanMonitor({ mask: () => '***' }));
    const history = parent.find(node => node.props.refresh !== undefined)!;
    return (history.type as any)({ ...history.props, accountId });
  });
  accountId = 'a';
  h.flush();
  await settlePromises();
  pending.resolve({ items: [{ id: 1, model: 'old', status: 'suspect', checkedAt: 5, effort: 'high' }], hasMore: false });
  await settlePromises();
  const rows = all(h.flush()).filter(node => node.props.className?.includes('pelican-monitor-model'));
  assert.equal(rows.length, 1);
  assert.ok(rows[0].props.title.startsWith('latest'));
});
