import assert from "node:assert/strict";
import test from "node:test";

import modelTemplates from "../../resources/codex/codex_client_models.json";
import { getCodexModelContextTemplate } from "./codexModelContext.ts";

const template = modelTemplates.models[0];
assert.ok(template, "a context template is required for these regressions");

function withCompactLimit(limit: number | null, run: () => void) {
  // Widen the JSON fixture's inferred null field only in memory, then restore it.
  // This never writes the catalog or changes a user's model configuration.
  const fixture: { auto_compact_token_limit: number | null } = template;
  const previous = fixture.auto_compact_token_limit;
  fixture.auto_compact_token_limit = limit;
  try {
    run();
  } finally {
    fixture.auto_compact_token_limit = previous;
  }
}

test("context templates preserve valid numeric limits and normalize model ids", () => {
  const limit = Math.floor(template.context_window * 0.9);
  withCompactLimit(limit, () => {
    assert.deepEqual(
      getCodexModelContextTemplate(` ${template.slug.toUpperCase()} `),
      {
        context_window: template.context_window,
        max_context_window: template.max_context_window,
        auto_compact_token_limit: limit,
      },
    );
  });
});

test("context templates still reject null and invalid compact limits", () => {
  for (const limit of [
    null,
    0,
    -1,
    1.5,
    Number.NaN,
    Number.POSITIVE_INFINITY,
    template.context_window,
    template.context_window + 1,
  ]) {
    withCompactLimit(limit, () => {
      assert.throws(
        () => getCodexModelContextTemplate(template.slug),
        { message: `Invalid context fields in codex_client_models.json: ${template.slug}` },
      );
    });
  }
});

test("unknown model ids retain the caller's fallback", () => {
  assert.equal(getCodexModelContextTemplate("synthetic-unknown-context-model"), undefined);
});
