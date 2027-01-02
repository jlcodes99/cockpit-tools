import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { loadHookModule, settlePromises } from '../../../../tests/helpers/reactHookHarness';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import { CODEX_PELICAN_DEFAULT_PROMPT, type CodexPelicanBatch } from '../../../types/codexPelican';
import type { CodexAccount } from '../../../types/codex';
import { filterPelicanAccounts, pelicanAccountRows, togglePelicanVisible } from './pelicanSetupModel';
import { PELICAN_BENCHMARKS } from './pelicanBenchmarks';

function elements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...elements(node.props.children)];
}

test('only live account results open the exact account once, keeping the batch and privacy settings', t => {
  const store = useCodexPelicanStore;
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window');
  const target = new EventTarget();
  const navigation: string[] = [];
  target.addEventListener('app-request-navigate', event => navigation.push((event as CustomEvent).detail));
  Object.defineProperty(globalThis, 'window', { configurable: true, value: target });
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous);
    else Reflect.deleteProperty(globalThis, 'window');
    store.setState(store.getInitialState(), true);
  });
  const email = 'same@example.org';
  const accounts = [{ id: 'first', email }, { id: 'second', email, organization_id: 'org-secret' }];
  const result = { status: 'completed', accountEmail: email, hasHtml: false } as const;
  const batch: CodexPelicanBatch = {
    id: 'run', status: 'completed', prompt: 'example', model: 'mock', effort: 'medium',
    revision: 1, createdAt: 1, concurrency: 1,
    items: [
      { ...result, id: 'a', accountId: 'second' },
      { ...result, id: 'b', accountId: 'first', provider: {
        providerId: 'provider', providerName: 'provider', apiKeyId: 'id', apiKeyName: 'key',
        model: 'mock', baseUrl: 'https://example.org', wireApi: 'responses',
      } },
      { ...result, id: 'c', accountId: 'deleted' },
    ],
  };
  const h = loadHookModule(new URL('./PelicanResults.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../../stores/useCodexAccountStore': {
      useCodexAccountStore: (read: (state: { accounts: typeof accounts }) => unknown) => read({ accounts }),
    },
    '../../../stores/useCodexPelicanStore': { useCodexPelicanStore: store },
    '../../TagEditModal': {}, '../../ModalErrorMessage': {}, './PelicanFingerprintCard': {},
    './PelicanReference': {}, './PelicanScore': {}, './PelicanAccountSummary': { PelicanPlanBadge: 'plan' },
  });
  t.after(h.unmount);
  for (const mode of ['benchmark', 'fingerprint']) {
    store.setState({ visible: true, batch, active: batch });
    const items = elements(h.render(() => h.exports.PelicanResults({
      batch: { ...batch, mode }, mask: () => '***',
    })));
    const links = items.filter(node => node.type === 'button' && node.props.className?.includes('pelican-open-account'));
    assert.equal(links.length, 1);
    assert.equal(items.filter(node => node.type === 'plan').length, 1);
    assert.doesNotMatch(links[0].props.title, /same@|org-secret/);
    links[0].props.onClick();
    assert.equal(store.getState().visible, false);
    assert.equal(store.getState().batch, batch);
    assert.equal(store.getState().active, batch);
    assert.equal(store.getState().takeAccountPreview(), 'second');
    assert.equal(store.getState().takeAccountPreview(), null);
  }
  assert.deepEqual(navigation, ['codex', 'codex']);
});

test('a pinned custom question survives presets and fresh drafts until explicitly replaced or unpinned', async (t) => {
  const store = useCodexPelicanStore;
  const freshDraft = () => store.setState(store.getInitialState(), true);
  t.after(freshDraft);
  let saved = '';
  let failSave = false;
  const translate = (key: string) => key;
  const error = { clear() {}, set: (message: string) => { errors.push(message); } };
  const errors: string[] = [];
  const h = loadHookModule(new URL('./PelicanSetup.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: translate }) },
    '../../../stores/useCodexPelicanStore': {
      useCodexPelicanStore: (select: (state: ReturnType<typeof store.getState>) => unknown) => select(store.getState()),
    },
    '../../../stores/useCodexAccountStore': { useCodexAccountStore: () => [] },
    '../../../services/codexWakeupService': { getCodexWakeupState: async () => ({ model_presets: [] }) },
    '../../../hooks/useDurableUiSetting': { useDurableUiSetting: () => saved },
    '../../../utils/durableUiSettings': {
      CODEX_PELICAN_PINNED_PROMPT_KEY: 'pinned-prompt',
      async saveDurableUiSetting(key: string, value: string) {
        assert.equal(key, 'pinned-prompt');
        if (failSave) throw new Error('write failed');
        saved = value;
      },
    },
    '../../ModalErrorMessage': { useModalErrorState: () => error, ModalErrorMessage: () => null },
    '../../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    './PelicanAccountPicker': { PelicanAccountPicker: 'account-picker' },
    './PelicanProviderSetup': { PelicanProviderSetup: () => null },
  }, {
    requestAnimationFrame: (cb: () => void) => { cb(); return 0; },
  });
  t.after(h.unmount);
  h.render(() => h.exports.PelicanSetup({ mask: (value: string) => value }));
  const find = (match: (node: ReactElement<Record<string, any>>) => boolean) => {
    const node = elements(h.flush()).find(match);
    assert.ok(node);
    return node.props;
  };
  const prompt = () => find(node => node.type === 'textarea');
  const select = (id: string) => find(node => node.props.ariaLabel === 'pelican.benchmark').onChange(id);
  const edit = (value: string) => prompt().onChange({ target: { value } });
  const button = (key: string) => find(node => node.type === 'button' && node.props.children === key);
  const click = async (key: string) => {
    const action = button(key);
    assert.equal(action.type, 'button');
    assert.equal(action.disabled, false);
    action.onClick();
    await settlePromises();
  };

  assert.equal(prompt().value, CODEX_PELICAN_DEFAULT_PROMPT);
  select('custom');
  edit('  ');
  assert.equal(button('pelican.pinPrompt').disabled, true);
  const question = '  Explain this example.\n请给出两种解法。  ';
  edit(question);
  assert.equal(saved, '');
  await click('pelican.pinPrompt');
  assert.equal(saved, question);
  select('candy');
  assert.equal(prompt().value, PELICAN_BENCHMARKS.candy);
  select('custom');
  assert.equal(prompt().value, question);

  edit('A second question');
  assert.equal(saved, question);
  failSave = true;
  await click('pelican.replacePinnedPrompt');
  assert.equal(saved, question);
  assert.equal(prompt().value, 'A second question');
  assert.deepEqual(errors, ['pelican.savePromptFailed']);
  failSave = false;
  await click('pelican.replacePinnedPrompt');
  freshDraft();
  assert.equal(prompt().value, 'A second question');
  await click('pelican.unpinPrompt');
  assert.equal(saved, '');
  assert.equal(prompt().value, 'A second question');
  freshDraft();
  assert.equal(prompt().value, CODEX_PELICAN_DEFAULT_PROMPT);

  select('custom');
  edit(PELICAN_BENCHMARKS.candy);
  await click('pelican.pinPrompt');
  assert.equal(saved, PELICAN_BENCHMARKS.candy);
  freshDraft();
  assert.equal(prompt().value, PELICAN_BENCHMARKS.candy);
  await click('pelican.unpinPrompt');
  assert.equal(saved, '');
});

test('benchmark and fingerprint modes each render a single effort selector, accurate field columns, and recover hidden provider validation', async (t) => {
  const store = useCodexPelicanStore;
  const reset = () => store.setState(store.getInitialState(), true);
  reset();
  t.after(reset);

  const accounts = [{ id: 'acc-1', email: 'a@example.com' }];
  const translate = (key: string) => key;
  const error = { clear() {}, set() {} };

  const h = loadHookModule(new URL('./PelicanSetup.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: translate }) },
    '../../../stores/useCodexPelicanStore': {
      useCodexPelicanStore: (select: (state: ReturnType<typeof store.getState>) => unknown) => select(store.getState()),
    },
    '../../../stores/useCodexAccountStore': { useCodexAccountStore: () => accounts },
    '../../../services/codexWakeupService': { getCodexWakeupState: async () => ({ model_presets: [] }) },
    '../../../services/codexPelicanService': {
      fingerprintDataStatusPelican: async () => ({ ready: true, modelCount: 84, builtAt: '2026-12-18T00:00:00Z' }),
      fingerprintDataRefreshPelican: async () => ({ ready: true, modelCount: 84, builtAt: '2026-12-18T00:00:00Z' }),
      fingerprintPrepareChallengesPelican: async () => [],
    },
    '../../../hooks/useDurableUiSetting': { useDurableUiSetting: () => '' },
    '../../../utils/durableUiSettings': {
      CODEX_PELICAN_PINNED_PROMPT_KEY: 'pinned-prompt',
      async saveDurableUiSetting() {},
    },
    '../../ModalErrorMessage': { useModalErrorState: () => error, ModalErrorMessage: () => null },
    '../../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    './PelicanAccountPicker': { PelicanAccountPicker: 'account-picker' },
    './PelicanProviderSetup': { PelicanProviderSetup: () => null },
  }, {
    requestAnimationFrame: (cb: () => void) => { cb(); return 0; },
  });
  t.after(h.unmount);

  const rerender = () => {
    h.render(() => h.exports.PelicanSetup({ mask: (value: string) => value }));
    return elements(h.flush());
  };

  // 1. Benchmark mode (accounts): exactly 1 effort dropdown (low..ultra), 3-column fields grid
  let nodes = rerender();
  let effortDropdowns = nodes.filter((node) => node.props.ariaLabel === 'pelican.effort');
  assert.equal(effortDropdowns.length, 1);
  assert.equal(effortDropdowns[0].props.value, 'medium');
  assert.deepEqual(
    Array.from(effortDropdowns[0].props.options, (opt: { value: string }) => opt.value),
    ['low', 'medium', 'high', 'xhigh', 'max', 'ultra'],
  );
  let fieldsDiv = nodes.find((node) => typeof node.props.className === 'string' && node.props.className.includes('pelican-fields'));
  assert.ok(fieldsDiv);
  assert.equal(fieldsDiv.props.className.includes('pelican-fields-two-col'), false);

  // 2. Benchmark mode (providers): model input hidden -> 2-column fields grid, still 1 effort dropdown
  store.getState().setSourceMode('providers');
  nodes = rerender();
  effortDropdowns = nodes.filter((node) => node.props.ariaLabel === 'pelican.effort');
  assert.equal(effortDropdowns.length, 1);
  fieldsDiv = nodes.find((node) => typeof node.props.className === 'string' && node.props.className.includes('pelican-fields'));
  assert.ok(fieldsDiv);
  assert.equal(fieldsDiv.props.className.includes('pelican-fields-two-col'), true);

  // 3. Fingerprint mode (providers only): 1 effort dropdown (default/none/minimal/low..ultra), 2-column grid
  store.getState().setTestMode('fingerprint');
  nodes = rerender();
  effortDropdowns = nodes.filter((node) => node.props.ariaLabel === 'pelican.effort');
  assert.equal(effortDropdowns.length, 1);
  assert.equal(effortDropdowns[0].props.value, '');
  assert.deepEqual(
    Array.from(effortDropdowns[0].props.options, (opt: { value: string }) => opt.value),
    ['', 'none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra'],
  );
  fieldsDiv = nodes.find((node) => typeof node.props.className === 'string' && node.props.className.includes('pelican-fp-fields'));
  assert.ok(fieldsDiv);
  assert.equal(fieldsDiv.props.className.includes('pelican-fields-two-col'), true);

  // 4. Fingerprint mixed mode (accounts selected while viewing providers): 3-column grid
  store.getState().setSelectedAccountIds(['acc-1']);
  store.getState().setProviderTargets([{ providerId: 'p1', apiKeyId: 'k1', model: '' }]);
  nodes = rerender();
  fieldsDiv = nodes.find((node) => typeof node.props.className === 'string' && node.props.className.includes('pelican-fp-fields'));
  assert.ok(fieldsDiv);
  assert.equal(fieldsDiv.props.className.includes('pelican-fields-two-col'), false);

  // 5. Hidden invalid provider target switches back to 'providers' tab instead of silently failing
  const providerSetup = nodes.find((node) => typeof node.props.onValidChange === 'function');
  assert.ok(providerSetup);
  providerSetup.props.onValidChange(false);
  store.getState().setSourceMode('accounts');
  nodes = rerender();
  assert.equal(store.getState().sourceMode, 'accounts');
  const form = nodes.find((node) => node.type === 'form');
  assert.ok(form);
  form.props.onSubmit({ preventDefault() {} });
  await settlePromises();
  assert.equal(store.getState().sourceMode, 'providers');
});

test('manual tests share filtered selection and searchable presets without overriding the draft', async t => {
  const store = useCodexPelicanStore;
  store.setState(store.getInitialState(), true);
  t.after(() => store.setState(store.getInitialState(), true));
  const accounts = [
    { id: 'one', email: 'one@example.test', tags: ['private-tag'] },
    { id: 'two', email: 'two@example.test' },
    { id: 'web', token_source_mode: 'chatgpt_web_session' },
    { id: 'api', auth_mode: 'apikey' },
  ];
  const presets = [
    { id: 'old', name: 'First', model: 'gpt-5', default_reasoning_effort: 'high' },
    { id: 'new', name: 'Second', model: 'gpt-6.3', default_reasoning_effort: 'low' },
  ];
  const mask = () => '***';
  const translate = (key: string) => key;
  const error = { clear() {}, set(message: string) { assert.fail(message); } };
  const h = loadHookModule(new URL('./PelicanSetup.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: translate }) },
    '../../../stores/useCodexPelicanStore': {
      useCodexPelicanStore: (select: (s: ReturnType<typeof store.getState>) => unknown) => select(store.getState()),
    },
    '../../../stores/useCodexAccountStore': { useCodexAccountStore: () => accounts },
    '../../../services/codexWakeupService': { getCodexWakeupState: async () => ({ model_presets: presets }) },
    '../../../services/codexPelicanService': { fingerprintDataStatusPelican: async () => ({ ready: true }) },
    '../../../hooks/useDurableUiSetting': { useDurableUiSetting: () => null },
    '../../ModalErrorMessage': { useModalErrorState: () => error, ModalErrorMessage: () => null },
    '../../SingleSelectDropdown': { SingleSelectDropdown: 'dropdown' },
    './PelicanAccountPicker': { PelicanAccountPicker: 'account-picker' },
    './PelicanProviderSetup': { PelicanProviderSetup: 'providers' },
  });
  t.after(h.unmount);
  store.getState().updateDraft({ model: 'custom-benchmark' });
  h.render(() => h.exports.PelicanSetup({ mask }));
  await settlePromises();
  for (const mode of ['benchmark', 'fingerprint'] as const) {
    store.getState().setTestMode(mode);
    if (mode === 'fingerprint') {
      assert.notEqual(store.getState().draft.model, 'custom-benchmark');
      store.getState().updateDraft({ model: 'custom-fingerprint' });
    }
    const nodes = elements(h.flush());
    const picker = nodes.find(node => node.type === 'account-picker');
    assert.ok(picker);
    assert.equal(picker.props.mask, mask);
    assert.deepEqual(picker.props.accounts.map((a: { id: string }) => a.id), ['one', 'two']);
    picker.props.onChange(new Set(['two']));
    assert.deepEqual([...store.getState().selectedAccountIds], ['two']);
    const model = nodes.find(node => node.props.ariaLabel === 'pelican.model');
    assert.ok(model?.props.search);
    assert.equal(model.props.options[0].value, 'new');
    assert.match(model.props.options[0].searchText, /gpt-6.3/);
    assert.equal(presets[0].id, 'old');
    assert.equal(store.getState().draft.model, 'custom-' + mode);
  }
  store.getState().setTestMode('benchmark');
  assert.equal(store.getState().draft.model, 'custom-benchmark');
  store.getState().setTestMode('fingerprint');
  assert.equal(store.getState().draft.model, 'custom-fingerprint');
  store.getState().setSourceMode('providers');
  assert.ok(!elements(h.flush()).some(node => node.type === 'account-picker'));
});

test('account filters preserve hidden choices and keep private labels out of rendered and searchable text', () => {
  const accounts = [
    { id: 'one', email: 'one@example.test', account_note: 'sensitive', tags: ['private-tag'] },
    { id: 'two', email: 'two@example.test' },
  ] as CodexAccount[];
  const groups = [{ id: 'g', name: 'paused', accountIds: ['one'], quotaAutoRefreshMinutes: -1, createdAt: 0, sortOrder: 1 }];
  const rows = pelicanAccountRows(accounts, groups, value => value);
  const visible = filterPelicanAccounts(rows, 'SENSITIVE', 'g', 'private-tag');
  assert.equal(visible.length, 1);
  assert.equal(visible[0].disabledRefresh, true);
  assert.deepEqual(filterPelicanAccounts(rows, '', '__ungrouped__', ''), [rows[1]]);
  const ids = visible.map(row => row.account.id);
  const selected = togglePelicanVisible(new Set(['two']), ids);
  assert.deepEqual([...selected], ['two', 'one']);
  assert.deepEqual([...togglePelicanVisible(selected, ids)], ['two']);
  const [masked] = pelicanAccountRows(accounts, groups, () => '***');
  assert.doesNotMatch([masked.name, ...masked.context, ...masked.details, masked.search].join(' '),
    /one|example|sensitive|private-tag|paused/);
});
