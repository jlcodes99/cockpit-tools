import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function nodes(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(nodes);
  return value?.props ? [value, ...nodes(value.props.children)] : [];
}

test('configuration blocks mask even escaped keys, copy the original template, and reset reveal and errors on client changes', async t => {
  let clipboard = '';
  let failed = false;
  let issue = '';
  const error = {
    clear: () => { issue = ''; },
    report: (value: string) => { issue = value; },
    get message() { return issue; },
  };
  const view = loadHookModule(new URL('./ApiKeyFunKeyConfigModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../ModalErrorMessage': { ModalErrorMessage: () => null, useModalErrorState: () => error },
    '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    '../DialogFrame': { DialogFrame: () => null },
    '../../services/apiKeyFunGeminiCli': {},
  }, {
    window: { setTimeout, clearTimeout },
    navigator: { clipboard: { writeText: async (text: string) => {
      if (failed) throw new Error('copy failed');
      clipboard = text;
    } } },
  });
  t.after(view.unmount);
  const props = {
    endpoint: 'https://example.invalid/v1', apiKey: 'offline-"private"\\fixture', keyName: 'QA',
    models: ['gpt-5.4'], modelsLoading: false, onClose() {},
  };
  const render = () => nodes(view.render(() => view.exports.ApiKeyFunKeyConfigModal(props)));
  const auth = () => render().find(n => n.type === 'pre' && n.props.children.includes('OPENAI_API_KEY')).props.children;
  const reveal = () => render().find(n => n.props['aria-label'] === 'codex.api.showApiKey').props.onClick();
  const copy = () => render().find(n => n.type === 'button' && n.props['aria-label']?.includes('auth.json')).props.onClick();
  assert.doesNotMatch(auth(), /private/);
  copy();
  await settlePromises();
  assert.equal(JSON.parse(clipboard).OPENAI_API_KEY, props.apiKey);
  assert.doesNotMatch(auth(), /private/);
  reveal();
  assert.equal(JSON.parse(auth()).OPENAI_API_KEY, props.apiKey);
  props.apiKey = 'second-private';
  assert.doesNotMatch(auth(), /private/);
  failed = true;
  copy();
  await settlePromises();
  assert.equal(issue, 'common.shared.export.copyFailed');
  reveal();
  render().filter(n => n.type === 'button' && n.props.className?.includes('apikey-fun-config-client'))[1].props.onClick();
  assert.doesNotMatch(auth(), /private/);
  assert.equal(issue, '');
  failed = false;
  copy();
  await settlePromises();
  assert.equal(JSON.parse(clipboard).OPENAI_API_KEY, 'second-private');
});
