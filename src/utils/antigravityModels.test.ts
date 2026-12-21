import assert from 'node:assert/strict';
import test from 'node:test';
import { filterAntigravityModelOptions } from './antigravityModels';

test('wake-up keeps new agy model IDs and labels without local quota aliases', () => {
  const model = { id: 'new-cli-model-high', displayName: 'New CLI model (High)' };
  const options = filterAntigravityModelOptions([model, model, { id: ' ', displayName: '' }]);
  assert.equal(options.length, 1);
  assert.equal(options[0].id, model.id);
  assert.equal(options[0].displayName, model.displayName);
});
