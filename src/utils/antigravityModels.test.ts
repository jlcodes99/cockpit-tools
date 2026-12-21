import assert from 'node:assert/strict';
import test from 'node:test';
import { filterAntigravityModelOptions, getAntigravityModelDisplayName } from './antigravityModels';

test('wake-up keeps new agy model IDs and labels without local quota aliases', () => {
  const model = { id: 'new-cli-model-high', displayName: 'New CLI model (High)' };
  const options = filterAntigravityModelOptions([model, model, { id: ' ', displayName: '' }]);
  assert.equal(options.length, 1);
  assert.equal(options[0].id, model.id);
  assert.equal(options[0].displayName, model.displayName);
});

test('Helium keeps the CLI model identifier while telemetry aliases share its label', () => {
  const rows = filterAntigravityModelOptions([
    { id: 'gemini-helium', displayName: '' },
    { id: 'gemini-helium-xhigh', displayName: '' },
  ]);
  assert.deepEqual(rows.map(({ id, displayName }) => [id, displayName]), [
    ['gemini-helium', 'Gemini Helium'],
    ['gemini-helium-xhigh', 'Gemini Helium (XHigh)'],
  ]);
  assert.equal(getAntigravityModelDisplayName('MODEL_PLACEHOLDER_M559'), rows[1].displayName);
  assert.equal(getAntigravityModelDisplayName('gemini-4-helium-xhigh'), rows[1].displayName);
});
