import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';
import { resolveStoredCompactLimitInput } from '../../utils/codexModelContext';

// Exercise the actual Save handler with mocked React state and IPC.
const source = readFileSync(new URL('./CodexQuickConfigCard.tsx', import.meta.url), 'utf8');
const handler = source.slice(source.indexOf('  const handleSave ='), source.indexOf('  const handleCatalogToggle ='));
const runSave = new vm.Script(ts.transpileModule(handler + '\nhandleSave()', {
  compilerOptions: { target: ts.ScriptTarget.ES2022 },
}).outputText);

test('quick config preserves a pending catalog on context edits and allows explicit catalog writes', async () => {
  const models = [{ model_id: 'fixture', display_name: 'Fixture' }];
  const loadedConfig = {
    detected_model_context_window: 100,
    detected_auto_compact_token_limit: 90,
    experimental_model_catalog_enabled: true,
    experimental_model_catalog_models: models,
    experimental_model_catalog_default_model_id: 'fixture',
  };
  const save = async (changes: Record<string, unknown>) => {
    let args: unknown[] = [];
    const noop = () => {};
    await runSave.runInNewContext({
      loadedConfig, contextOverrideEnabled: true, contextWindow: '100', compactLimit: '90',
      defaultModelId: 'fixture', models, catalogEnabled: true, modelsError: null,
      useCallback: (fn: unknown) => fn, setValidation: noop, setNotice: noop, setError: noop,
      setSaving: noop, applyLoadedConfig: noop, t: String, resolveStoredCompactLimitInput,
      saveCodexQuickConfig: async (...payload: unknown[]) => { args = payload; },
      ...changes,
    });
    return args;
  };
  assert.deepEqual(await save({ contextWindow: '200' }), [200, 90, undefined, undefined, undefined]);
  assert.deepEqual(await save({ compactLimit: '80' }), [100, 80, undefined, undefined, undefined]);
  assert.deepEqual(await save({ contextOverrideEnabled: false }), Array(5).fill(undefined));
  assert.deepEqual(await save({}), [100, 90, true, models, 'fixture']);
  assert.deepEqual(await save({ contextWindow: '200', catalogEnabled: false }), [200, 90, false, models, 'fixture']);
  assert.deepEqual(await save({ contextWindow: '200', defaultModelId: null }), [200, 90, true, models, null]);
  const reordered = [{ model_id: 'new', display_name: 'New' }, ...models];
  assert.deepEqual(await save({ contextWindow: '200', models: reordered }), [200, 90, true, reordered, 'fixture']);
});
