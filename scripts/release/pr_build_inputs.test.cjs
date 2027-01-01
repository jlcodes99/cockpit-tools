const { test } = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../..");
const read = name => readFileSync(path.join(root, name), "utf8");
const workflow = read(".github/workflows/build-matrix.yml");

test("frontend cache includes both imported catalogs and each local Vite plugin", () => {
  const key = workflow.split("\n").find(line => line.includes("key: frontend-"));
  const plugins = [...read("vite.config.ts").matchAll(/from ["']\.\/(scripts\/[^"']+)["']/g)].map(m => m[1] + ".ts");
  assert.ok(plugins.length > 0);
  const inputs = ["resources/codex/codex_client_models.json", "resources/codex/models.json", ...plugins];
  for (const file of inputs) {
    assert.ok(key.includes("'" + file + "'"), "A change to " + file + " must invalidate the cached dist");
    assert.ok(read(file).length);
  }
});

test("locale references are checked when the frontend cache hits", () => {
  const regressionJob = workflow.split("\n  preflight-tests:")[1].split("\n  preflight-ts-windows:")[0];
  assert.match(regressionJob, /run: npm ci[\s\S]*?run: node scripts\/check_locales\.cjs/);
  assert.doesNotMatch(regressionJob, /cache-hit/);
});
