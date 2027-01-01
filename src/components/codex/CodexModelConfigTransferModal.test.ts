import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { CodexModelConfigImportPreview } from '../../types/codex';
import type { importCodexModelConfig, previewCodexModelConfigImport } from '../../services/codexService';

type Element = { type: unknown; props: Record<string, any> };
function nodes(tree: unknown): Element[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  if (!tree || typeof tree !== 'object' || !('props' in tree)) return [];
  const node = tree as Element;
  return [node, ...nodes(node.props.children)];
}

const json = '{"models":[{"model_id":"demo"}]}';
const result: CodexModelConfigImportPreview = {
  revision: 'snapshot-A', entries: [{ section: 'models', id: 'demo', action: 'added' }],
  added: ['models/demo'], updated: [], conflicts: [], skipped: [], errors: [],
  committed: 0, models: [], defaultModelId: null,
};

function setup(t: TestContext, preview: typeof previewCodexModelConfigImport = async () => result) {
  const calls: Parameters<typeof importCodexModelConfig>[0][] = [];
  const translate = (key: string) => key;
  const harness = loadHookModule(new URL('./CodexModelConfigTransferModal.tsx', import.meta.url), {
    'react-dom': { createPortal: (tree: unknown) => tree },
    'react-i18next': { useTranslation: () => ({ t: translate }) },
    '@tauri-apps/plugin-dialog': {},
    '@tauri-apps/plugin-fs': {},
    '../../utils/tauriEventListener': { listenSafely: async () => () => {} },
    '../ModalErrorMessage': {
      ModalErrorMessage: 'alert', useModalErrorState: () => ({ clear() {}, report() {} }),
    },
    '../SingleSelectDropdown': { SingleSelectDropdown: 'strategy' },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../../services/codexLocalAccessService': {},
    '../../services/codexService': {
      previewCodexModelConfigImport: preview,
      importCodexModelConfig: async (input: Parameters<typeof importCodexModelConfig>[0]) => {
        calls.push(input);
        return { ...result, committed: 1 };
      },
    },
  }, { document: { body: {} }, requestAnimationFrame: (callback: () => void) => callback() });
  t.after(harness.unmount);
  harness.render(() => harness.exports.CodexModelConfigTransferModal({
    instanceId: 'work', onClose() {}, onImported() {},
  }));
  const view = () => nodes(harness.flush());
  function field(type: string) {
    const node = view().find(el => el.type === type);
    assert.ok(node, type);
    return node.props;
  }
  function findButton(key: string) {
    const name = 'codex.modelConfig.' + key;
    return view().find(({ type, props }) => type === 'button' && [props.children].flat().includes(name))?.props;
  }
  function button(key: string) {
    const action = findButton(key);
    assert.ok(action, key);
    return action;
  }
  const edit = (value: string) => field('textarea').onChange({ target: { value } });
  edit(json);
  return { calls, button, edit, field, canConfirm: () => Boolean(findButton('import')) };
}

test('a preview double click cannot confirm an import, and a separate activation commits the reviewed revision once', async t => {
  const { button, calls, canConfirm } = setup(t);
  assert.equal(canConfirm(), false);
  button('preview').onClick({ detail: 1 });
  await settlePromises();
  const confirm = button('import');
  assert.equal(confirm.disabled, false);
  confirm.onClick({ detail: 2 });
  assert.equal(calls.length, 0);
  confirm.onClick({ detail: 0 });
  confirm.onClick({ detail: 1 });
  await settlePromises();
  assert.equal(calls.length, 1);
  assert.deepEqual({ ...calls[0] }, {
    instanceId: 'work', jsonContent: json, conflictStrategy: 'keep_existing', expectedRevision: 'snapshot-A',
  });
});

test('returning from review keeps the JSON and replacement choice but discards the old preview', async t => {
  const { field, button, calls, edit, canConfirm } = setup(t);
  field('strategy').onChange('replace');
  button('preview').onClick({ detail: 1 });
  await settlePromises();
  button('editImport').onClick();
  assert.equal(field('textarea').value, json);
  assert.equal(field('strategy').value, 'replace');
  assert.equal(canConfirm(), false);
  edit(json + ' ');
  button('preview').onClick({ detail: 1 });
  await settlePromises();
  button('import').onClick({ detail: 1 });
  await settlePromises();
  assert.equal(calls[0].conflictStrategy, 'replace');
  assert.equal(calls[0].jsonContent, json + ' ');
});

for (const [state, entry] of [['invalid', 'error'], ['unchanged', 'skipped'], ['conflict', 'conflict']] as const) {
  test(`a preview with only ${state} rows offers editing without confirmation`, async t => {
    const { button, calls, canConfirm } = setup(t, async () => ({
      ...result, added: [], entries: [{ section: 'models', id: 'demo', action: entry }],
      skipped: entry === 'error' ? [] : ['models/demo'], conflicts: entry === 'conflict' ? ['models/demo'] : [],
      errors: entry === 'error' ? ['models/demo:MODEL_CONFIG_DUPLICATE'] : [],
    }));
    button('preview').onClick({ detail: 1 });
    await settlePromises();
    assert.equal(canConfirm(), false);
    assert.ok(button('editImport'));
    assert.equal(calls.length, 0);
  });
}

test('editing while a preview is pending keeps the latest text and ignores the late response', async t => {
  const late = deferred<CodexModelConfigImportPreview>();
  const { field, button, edit, canConfirm } = setup(t, () => late.promise);
  button('preview').onClick({ detail: 1 });
  edit('{"models":[]}');
  late.resolve(result);
  await settlePromises();
  assert.equal(field('textarea').value, '{"models":[]}');
  assert.equal(canConfirm(), false);
  assert.ok(!button('preview').disabled);
});
