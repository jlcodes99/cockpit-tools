import assert from "node:assert/strict";
import test from "node:test";

import modelTemplates from "../../resources/codex/codex_client_models.json";
import { getCodexModelContextTemplate } from "./codexModelContext.ts";

test("catalog templates derive missing compact limits from the default context window", () => {
  for (const model of modelTemplates.models) {
    // Reserve uses the Luna template, not its own catalog entry.
    if (model.slug === "gpt-reserve") continue;
    assert.deepEqual(getCodexModelContextTemplate(model.slug), {
      context_window: model.context_window,
      max_context_window: model.max_context_window,
      auto_compact_token_limit: model.auto_compact_token_limit ?? Math.floor(model.context_window * 0.9),
    }, model.slug);
  }
});
