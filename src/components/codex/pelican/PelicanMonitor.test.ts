import test from 'node:test';
import assert from 'node:assert/strict';
import { isValidElement, type ReactElement } from 'react';
import { deferred, loadHookModule, settlePromises } from '../../../../tests/helpers/reactHookHarness';

function all(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(all);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...all(node.props.children)];
}

function fixture(schedule: Record<string, unknown> = {}) {
  const state = {
    selectedAccountIds: ['b'], accounts: [
      { id: 'a', email: 'one@example.invalid' }, { id: 'b', email: 'two@example.invalid' },
      { id: 'api', email: 'key@example.invalid', api: true }, { id: 'web', email: 'web@example.invalid', web: true },
    ], draft: { model: 'initial', effort: 'medium' },
  };
  const row = { accountId: 'b', enabled: true, intervalMinutes: 15, model: 'saved', effort: 'high', nextAt: 100, ...schedule };
  const saved: Array<Record<string, unknown>> = [];
  const batches: Array<Array<Record<string, unknown>>> = [];
  const presets = ['initial', 'saved', 'edited', 'unlisted'].map(model => ({
    model, id: 'preset-' + model, name: model.toUpperCase(), allowed_reasoning_efforts: ['medium', 'high'],
    default_reasoning_effort: 'medium',
  }));
  const bank = {
    ready: true, status: { ready: true, calibrated: true, supportedModels: ['initial', 'saved', 'edited'] },
    check() {},
  };
  const released: string[] = [];
  const pending = deferred<unknown>();
  const t = (key: string) => key;
  const store = (fn: (s: typeof state) => unknown) => fn(state);
  const errors = { clear() {}, report(e: string) { assert.fail(e); } };
  const h = loadHookModule(new URL('./PelicanMonitor.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t }) },
    '@tauri-apps/api/event': { listen: async () => () => {} },
    '../../../stores/useCodexAccountStore': { useCodexAccountStore: store },
    '../../../stores/useCodexPelicanStore': { useCodexPelicanStore: store },
    '../../../services/codexWakeupService': { getCodexWakeupState: async () => ({ model_presets: presets }) },
    './PelicanFingerprintBank': { PelicanFingerprintBank: 'bank', usePelicanFingerprintBank: () => bank },
    '../../../services/codexPelicanService': {
      monitorSchedules: async () => [row],
      setMonitorSchedules: async (settings: Array<Record<string, unknown>>) => {
        batches.push(structuredClone(settings));
        return settings;
      },
      releaseMonitorExclusion: async (id: string) => { released.push(id); return { ...row, autoExcluded: false }; },
      setMonitorSchedule: async (settings: Record<string, unknown>) => { saved.push(structuredClone(settings)); return { ...settings }; },
      monitorHistory: async (id: string) => id === 'b' ? pending.promise : {
        items: [{ id: 2, model: 'latest', status: 'normal', checkedAt: 1, effort: 'high' }], hasMore: false,
      },
    },
    './pelicanSetupModel': {
      pelicanAccountContext: () => [], eligiblePelicanAccounts: (items: any[]) => items.filter(a => !a.api && !a.web),
    },
    './PelicanAccountPicker': { PelicanAccountPicker: 'accounts' },
    './pelicanUtils': { pelicanError: String },
    '../../SingleSelectDropdown': { SingleSelectDropdown: 'picker' },
    '../../ModalErrorMessage': { ModalErrorMessage: 'error', useModalErrorState: () => errors },
  });
  const open = async () => {
    h.render(() => h.exports.PelicanMonitor({ mask: () => '***' }));
    await settlePromises();
    return all(h.flush());
  };
  const editor = () => all(h.render(() => {
    const parent = all(h.exports.PelicanMonitor({ mask: () => '***' }));
    const component = parent.find(node => node.props.targets)!;
    return (component.type as any)({ ...component.props, setBusy() {}, onSaved() {} });
  }));
  return { h, open, row, saved, batches, presets, bank, released, pending, editor };
}

test('the shared picker selects one eligible login and changes editor and history together', async ctx => {
  const { h, open, row } = fixture();
  ctx.after(h.unmount);
  const nodes = await open();
  const picker = nodes.find(node => node.type === 'accounts')!.props;
  assert.deepEqual([...picker.selected], ['b']);
  assert.equal(picker.accounts.length, 2);
  const target = nodes.find(node => node.props.targets)!.props.targets[0];
  assert.equal(target.saved.model, row.model);
  assert.doesNotMatch(target.label, /@/);
  picker.onChange(new Set(['a', 'api', 'web']));
  const fresh = all(h.flush());
  const targets = fresh.find(node => node.props.targets)!.props.targets;
  assert.equal(targets.length, 1);
  assert.equal(targets[0].accountId, 'a');
  assert.equal(targets[0].saved, undefined);
  assert.equal(fresh.find(n => n.props.refresh !== undefined)?.props.accountId, 'a');
  picker.onChange(new Set());
  assert.ok(!all(h.flush()).some(node => node.props.targets || node.props.refresh !== undefined));
});

test('invalid edits cannot block stopping a schedule or overwrite the stored model and interval', async ctx => {
  const { h, open, row, saved, editor } = fixture();
  ctx.after(h.unmount);
  await open();
  const nodes = editor();
  nodes.find(n => n.props.ariaLabel === 'pelican.model')!.props.onChange('edited');
  nodes.find(n => n.props.inputMode === 'numeric')!.props.onChange({ target: { value: '0' } });
  const updated = all(h.flush());
  assert.equal(updated.find(node => node.props.type === 'submit')?.props.disabled, true);
  updated.find(node => node.props.children?.[0] === 'common.disable')!.props.onClick();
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

const fingerprint = {
  mode: 'fingerprint', minimumConfidence: 75, consecutive: 3, notify: true, excludeAutoSwitch: true, pauseApi: true,
};

test('the model must be a preset and fingerprint choices require support from the checked bank', async ctx => {
  const { h, open, editor, saved } = fixture({ model: 'unlisted' });
  ctx.after(h.unmount);
  await open();
  const nodes = editor();
  const picker = () => all(h.flush()).find(n => n.props.ariaLabel === 'pelican.model')!.props;
  const submit = () => all(h.flush()).find(n => n.type === 'form')!.props.onSubmit({ preventDefault() {} });
  assert.equal(nodes.some(n => n.type === 'input' && !n.props.inputMode), true);
  assert.ok(picker().options.some((p: any) => p.value === 'unlisted'));
  nodes.find(n => n.props.children === 'pelican.fingerprint.modeFingerprint')!.props.onClick();
  assert.equal(picker().placeholder, 'unlisted');
  assert.ok(!picker().options.some((p: any) => p.value === 'unlisted'));
  assert.ok(all(h.flush()).some(n => n.props.children === 'pelican.error.fingerprintModelUnavailable'));
  for (const invalid of ['unlisted', 'typed-value', 'preset-edited']) {
    picker().onChange(invalid);
    submit();
    assert.equal(saved.length, 0);
  }
  picker().onChange('edited');
  submit();
  await settlePromises();
  assert.equal(saved[0].model, 'edited');
  assert.equal(saved[0].effort, 'medium');
});

test('loading, missing and uncalibrated references block both fingerprint modes, never stop or reasoning', async ctx => {
  const { h, open, editor, bank, saved } = fixture({ options: fingerprint });
  ctx.after(h.unmount);
  await open();
  bank.ready = false;
  const nodes = editor();
  const controls = () => all(h.flush());
  const submit = () => controls().find(n => n.type === 'form')!.props.onSubmit({ preventDefault() {} });
  nodes.find(n => n.props.inputMode === 'numeric')!.props.onChange({ target: { value: '17' } });
  for (const mode of ['pelican.fingerprint.modeFingerprint', 'pelicanMonitor.both']) {
    controls().find(n => n.props.children === mode)!.props.onClick();
    for (const [ready, calibrated] of [[false, true], [true, false]]) {
      bank.ready = ready;
      bank.status.calibrated = calibrated;
      assert.equal(controls().find(n => n.props.type === 'submit')!.props.disabled, true);
      submit();
      assert.equal(saved.length, 0);
    }
  }
  controls().find(n => n.props.children?.[0] === 'common.disable')!.props.onClick();
  await settlePromises();
  assert.equal(saved[0].enabled, false);
  assert.equal(saved[0].intervalMinutes, 15);
  controls().find(n => n.props.children === 'pelicanMonitor.reasoning')!.props.onClick();
  submit();
  await settlePromises();
  assert.equal(saved[1].enabled, true);
  assert.equal(saved[1].intervalMinutes, 17);
});

test('a custom reasoning model remains usable even when absent from the presets', async ctx => {
  const { h, open, editor, saved } = fixture({ model: 'retired', enabled: false });
  ctx.after(h.unmount);
  await open();
  const nodes = editor();
  assert.equal(nodes.find(n => n.props.ariaLabel === 'pelican.model')!.props.placeholder, 'retired');
  assert.ok(!nodes.some(n => n.props.children === 'pelican.error.modelUnavailable'));
  nodes.find(n => n.type === 'form')!.props.onSubmit({ preventDefault() {} });
  await settlePromises();
  assert.equal(saved[0].model, 'retired');
});

test('bulk edits require explicit confirmation, hide per-account history and exclude unsupported logins', async ctx => {
  const { h, open, editor, saved, batches } = fixture();
  ctx.after(h.unmount);
  const page = await open();
  page.find(n => n.type === 'accounts')!.props.onChange(new Set(['a', 'b', 'api', 'web']));
  assert.ok(!all(h.flush()).some(n => n.props.refresh !== undefined));
  const nodes = editor();
  const controls = () => all(h.flush());
  const submit = () => controls().find(n => n.type === 'form')!.props.onSubmit({ preventDefault() {} });
  const confirm = () => controls().find(n => n.props.children === 'common.confirm')!.props.onClick();
  nodes.find(n => n.props.ariaLabel === 'pelican.model')!.props.onChange('edited');
  submit();
  submit();
  assert.equal(batches.length, 0);
  assert.equal(controls().filter(n => n.type === 'li').length, 2);
  assert.ok(controls().filter(n => n.type === 'li').every(n => n.props.children === '***'));
  controls().find(n => n.props.children === 'common.cancel')!.props.onClick();
  assert.equal(batches.length, 0);
  submit();
  confirm();
  await settlePromises();
  assert.deepEqual(batches[0].map(item => item.accountId), ['a', 'b']);
  assert.ok(batches[0].every(s => s.enabled && s.model === 'edited'));
  controls().find(n => n.props.children?.[0] === 'common.disable')!.props.onClick();
  assert.equal(controls().filter(n => n.type === 'li').length, 1);
  confirm();
  await settlePromises();
  assert.deepEqual(batches[1], [{ accountId: 'b', enabled: false, model: 'saved', effort: 'high', intervalMinutes: 15 }]);
  assert.equal(saved.length, 0);
});

test('an existing schedule stays reasoning-only until the user chooses fingerprint and saves', async ctx => {
  const { h, open, editor, saved } = fixture();
  ctx.after(h.unmount);
  await open();
  const nodes = editor();
  assert.equal(nodes.find(n => n.props.children === 'pelicanMonitor.reasoning')?.props['aria-pressed'], true);
  assert.equal(nodes.filter(n => n.props.type === 'checkbox').length, 0);
  nodes.find(n => n.props.children === 'pelican.fingerprint.modeFingerprint')!.props.onClick();
  const fp = all(h.flush());
  assert.deepEqual(fp.filter(n => n.props.inputMode === 'numeric').map(n => n.props.value), ['15', '75', '3']);
  assert.deepEqual(fp.filter(n => n.props.type === 'checkbox').map(n => n.props.checked), [true, false, false]);
  assert.equal(saved.length, 0);
  fp.find(n => n.type === 'form')!.props.onSubmit({ preventDefault() {} });
  await settlePromises();
  assert.deepEqual(saved, [{ accountId: 'b', enabled: true, model: 'saved', effort: 'high', intervalMinutes: 15, options: { ...fingerprint, excludeAutoSwitch: false, pauseApi: false } }]);
});

test('combined mode validates both thresholds and saves independent actions', async ctx => {
  const { h, open, editor, saved } = fixture({ options: fingerprint });
  ctx.after(h.unmount);
  await open();
  editor().find(n => n.props.children === 'pelicanMonitor.both')!.props.onClick();
  const controls = () => all(h.flush());
  const input = (i: number, value: string) => controls().filter(n => n.props.inputMode === 'numeric')[i].props.onChange({ target: { value } });
  const submit = () => controls().find(n => n.type === 'form')!.props.onSubmit({ preventDefault() {} });
  for (const invalid of ['0', '101', '1.5', '']) {
    input(1, invalid);
    submit();
  }
  input(1, '82');
  for (const invalid of ['1', '2', '101', '-3', '3.5']) {
    input(2, invalid);
    submit();
  }
  assert.equal(saved.length, 0);
  input(2, '4');
  controls().filter(n => n.props.type === 'checkbox')[2].props.onChange({ target: { checked: false } });
  submit();
  await settlePromises();
  assert.deepEqual(saved[0].options, { ...fingerprint, mode: 'both', minimumConfidence: 82, consecutive: 4, pauseApi: false });
});

test('manual release targets just the excluded login and never saves a draft or adds API members', async ctx => {
  const { h, open, editor, saved, released } = fixture({
    options: fingerprint, fingerprintStreak: 0, autoExcluded: true, apiAction: 'paused', enabled: false,
  });
  ctx.after(h.unmount);
  await open();
  const nodes = editor();
  assert.ok(nodes.some(n => n.props.children === 'pelicanMonitor.manualRecovery'));
  nodes.find(n => n.props.children === 'pelicanMonitor.release')!.props.onClick();
  await settlePromises();
  assert.deepEqual(released, ['b']);
  assert.equal(saved.length, 0);
});

test('combined history keeps the reasoning score separate from the fingerprint and pool results', async ctx => {
  const { h, open, pending } = fixture({ options: { ...fingerprint, mode: 'both' } });
  ctx.after(h.unmount);
  await open();
  h.render(() => {
    const parent = all(h.exports.PelicanMonitor({ mask: () => '***' }));
    const history = parent.find(node => node.props.refresh !== undefined)!;
    return (history.type as any)(history.props);
  });
  pending.resolve({ items: [{
    id: 8, checkedAt: 1, model: 'expected', effort: 'high', status: 'normal', score: 3,
    fingerprint: { verdict: 'low_confidence', prediction: 'other', probability: 0.63, streak: 3, limit: 3,
      status: 'suspect', withReasoning: true, autoExcluded: true, apiAction: 'paused' },
  }], hasMore: false });
  await settlePromises();
  const nodes = all(h.flush());
  const result = nodes.find(n => n.props.className?.includes('pelican-monitor-result'));
  assert.ok(result);
  const text = JSON.stringify(result.props.children);
  assert.match(text, /low_confidence/);
  assert.match(text, /63\.0/);
  assert.match(text, /pelicanMonitor.api.paused/);
  assert.ok(nodes.some(n => n.props['data-state'] === 'normal' && JSON.stringify(n.props.children).includes('3/3')));
});

test('API dispatch can be re-enabled independently of auto-switch exclusion', async ctx => {
  const { h, open, editor, released } = fixture({
    options: { ...fingerprint, excludeAutoSwitch:false }, fingerprintStreak:3, autoExcluded:false, apiAction:'paused',
  });
  ctx.after(h.unmount);
  await open();
  editor().find(n => n.props.children === 'pelicanMonitor.release')!.props.onClick();
  await settlePromises();
  assert.deepEqual(released, ['b']);
});
