import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { loadHookModule, settlePromises } from '../../../../tests/helpers/reactHookHarness';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import { CODEX_PELICAN_DEFAULT_PROMPT } from '../../../types/codexPelican';
import { PELICAN_BENCHMARKS } from './pelicanBenchmarks';

function elements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...elements(node.props.children)];
}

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
    './PelicanProviderSetup': { PelicanProviderSetup: () => null },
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
