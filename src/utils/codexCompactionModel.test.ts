import assert from "node:assert/strict";
import test from "node:test";
import { changedModelRules, compactionModelIds, withModelRulesTimeout } from "./codexCompactionModel";

const saved = {
  modelAliases: [{ sourceModel: "gpt-6.1-terra", alias: "fast", fork: true }],
  excludedModels: ["hidden-*"],
  compactionModel: "gpt-6-luna",
};

test("compaction offers only catalog text candidates plus the saved custom ID", () => {
  assert.deepEqual(compactionModelIds([], ""), []);
  assert.deepEqual(compactionModelIds([
    " gpt-6.1-terra ", "gpt-image-2", "gpt-6.1-terra", "relay/codex-auto-review",
    "relay/grok-imagine-video", "gpt-6-luna", " ",
  ], "relay/private"), ["relay/private", "gpt-6.1-terra", "gpt-6-luna"]);
  assert.deepEqual(compactionModelIds(["terra", "luna"], "luna"), ["terra", "luna"]);
});

test("saving one model field cannot roll back independently edited rules", () => {
  const aliases = "gpt-6.1-terra => fast +";
  assert.deepEqual(changedModelRules(saved, aliases, "hidden-*", "gpt-6-luna"), {});
  assert.deepEqual(changedModelRules(saved, aliases, "hidden-*", "  "), { compactionModel: "" });
  assert.deepEqual(changedModelRules(saved, aliases, "hidden-*", " relay/local ID "), {
    compactionModel: "relay/local ID",
  });
  assert.deepEqual(changedModelRules(saved, "", "", "gpt-6-luna"), {
    modelAliases: [], excludedModels: [],
  });
  assert.deepEqual(changedModelRules({ ...saved, compactionModel: undefined }, aliases, "private-*", ""), {
    excludedModels: ["private-*"],
  });
});

test("slow settings reads end with a retryable error and preserve the next successful response", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const pending = withModelRulesTimeout(new Promise(() => {}), "timeout");
  t.mock.timers.tick(10_000);
  await assert.rejects(pending, /timeout/);
  assert.equal(await withModelRulesTimeout(Promise.resolve("next"), "timeout"), "next");
  await assert.rejects(withModelRulesTimeout(Promise.reject(new Error("write failed")), "timeout"), /write failed/);
});
