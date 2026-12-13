import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { projectCodexCatalog } from '../scripts/codex-model-projection.ts';

test('the WebView receives only the actual context and vision fields of every template', () => {
  const source = readFileSync(new URL('../resources/codex/codex_client_models.json', import.meta.url), 'utf8');
  const projected = projectCodexCatalog(source);
  const fields = ['slug', 'context_window', 'max_context_window', 'auto_compact_token_limit', 'input_modalities'];
  const expected = JSON.parse(source).models.map((model: Record<string, unknown>) =>
    Object.fromEntries(Object.entries(model).filter(([name]) => fields.includes(name))));
  assert.deepEqual(JSON.parse(projected), { models: expected });
});
