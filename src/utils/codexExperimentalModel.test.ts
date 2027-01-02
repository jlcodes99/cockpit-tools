import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { getCodexExperimentalModelErrorMessage } from './codexExperimentalModel';

test('a rejected default names the model and its actual choices in both settings entry points', () => {
  const t = ((key: string, args?: Record<string, string>) =>
    args ? [key, args.model, args.selected, args.levels].join('|') : key) as TFunction;
  const code = 'EXPERIMENTAL_MODEL_CATALOG_DEFAULT_REASONING_INVALID';
  const detail = JSON.stringify({ model: 'workbuddy/demo', selected: 'max', supported: ['low', 'high'] });
  assert.equal(getCodexExperimentalModelErrorMessage(t, new Error(code + ' ' + detail)),
    'codex.experimentalModels.unsupportedModelDefault|workbuddy/demo|max|low, high');
  for (const message of [code, code + ' {', code + ' {}']) {
    assert.equal(getCodexExperimentalModelErrorMessage(t, message), 'codex.experimentalModels.defaultReasoningInvalid');
  }
});
