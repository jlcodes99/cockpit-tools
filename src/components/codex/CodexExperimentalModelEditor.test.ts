import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import * as ordering from '../../utils/codexExperimentalModelOrder';
import * as modelConfig from '../../utils/codexModelConfig';
import type { CodexExperimentalModelDefinition } from '../../types/codex';

function nodes(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  return tree?.props ? [tree, ...nodes(tree.props.children)] : [];
}

function editorFixture() {
  return loadHookModule(new URL('./CodexExperimentalModelEditor.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../DialogFrame': {}, '../SingleSelectDropdown': {}, './CodexModelConfigTransferModal': {},
    './CodexProviderModelFetch': {}, '../../utils/platformMeta': {}, '../../utils/dropdownPlacement': {},
    '../../utils/scrollbarContainment': {}, '../../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    '../../utils/codexExperimentalModelOrder': ordering, '../../utils/codexModelConfig': modelConfig,
    '../../utils/codexModelContext': { validateModelContext: () => null, getCodexModelContextTemplate: () => undefined },
    '../../services/codexService': { getCodexBaseCatalogSource: async () => 'cache', getCodexModelReasoningEfforts: async () => ({}) },
  }, { window: new EventTarget() });
}

test('a reordered model keeps its ID, source, default marker and reasoning values under their headings', t => {
  const view = editorFixture();
  t.after(view.unmount);
  const id = 'team/' + 'long-model-'.repeat(8);
  const props = {
    mode: 'summary',
    models: [
      { model_id: id, display_name: 'Work', reasoning_efforts: ['medium', 'high'], default_reasoning_effort: 'high' },
      { model_id: 'demo', display_name: 'Work' },
    ] as CodexExperimentalModelDefinition[],
    defaultModelId: id,
    resolveModelSource: (modelId: string) => ({ kind: 'api', label: modelId.split('/')[0] }),
    onChange: (next: CodexExperimentalModelDefinition[]) => { props.models = next; },
  };
  const render = () => nodes(view.render(() => view.exports.CodexExperimentalModelEditor(props)));
  const list = render().find(n => n.props.role === 'region');
  assert.equal(list.props.tabIndex, 0);
  const rows = (tree: any) => nodes(tree).filter(n => n.props.className?.includes('summary__row'));
  assert.equal(rows(list).length, 2);
  assert.ok(nodes(list).some(n => n.props.className?.includes('summary__table-head')));
  nodes(rows(list)[0]).find(n => n.type === 'button').props.onMouseDown({
    button: 0, preventDefault() {}, stopPropagation() {},
  });
  rows(render())[1].props.onMouseEnter();
  const [first, second] = rows(render()).map(nodes);
  assert.equal(first.find(n => n.type === 'code').props.title, 'demo');
  assert.ok(!first.some(n => n.props.role === 'img'));
  assert.equal(second.find(n => n.type === 'code').props.title, id);
  assert.equal(second.find(n => n.props.source).props.source.label, 'team');
  assert.equal(second.find(n => n.props.role === 'img').props['aria-label'], 'codex.experimentalModelCatalog.models.default');
  assert.ok(second.some(n => n.props.title?.includes('defaultReasoning · codex.wakeup.reasoningEfforts.high')));
  props.models = [];
  const empty = render();
  assert.ok(!empty.some(n => n.props.role === 'region'));
  assert.ok(empty.some(n => n.props.children === 'common.noData'));
});

test('only the permanent Reserve entry is locked in the model list', t => {
  const view = editorFixture();
  t.after(view.unmount);
  const models = ['GPT-Reserve', 'custom/gpt-reserve', 'demo']
    .map(model_id => ({ model_id, display_name: model_id }));
  let updated = models;
  const output = view.render(() => view.exports.CodexExperimentalModelEditor({
    mode: 'inline', models, onChange: (next: typeof models) => { updated = next; },
  }));
  const remove = nodes(output).filter(n => n.type === 'button' &&
    (n.props.title === 'codex.experimentalModelCatalog.models.remove' ||
      n.props.title === 'codex.experimentalModels.reserveFixed'));
  assert.equal(remove.length, 3);
  assert.equal(remove[0].props.disabled, true);
  assert.equal(remove[0].props['aria-label'], 'codex.experimentalModels.reserveFixed');
  assert.equal(remove[1].props.disabled, false);
  remove[1].props.onClick();
  assert.deepEqual(updated.map(model => model.model_id), ['GPT-Reserve', 'demo']);
});
