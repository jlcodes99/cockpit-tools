import assert from "node:assert/strict";
import test from "node:test";
import { deferred, loadHookModule, settlePromises } from "../../tests/helpers/reactHookHarness";

function testDialog() {
  const loads: ReturnType<typeof deferred<string[]>>[] = [];
  const harness = loadHookModule(new URL("./useCodexTestModels.ts", import.meta.url), {
    "react-i18next": { useTranslation: () => ({ t: (key: string) => key }) },
    "../services/codexLocalAccessService": {
      listCodexLocalAccessTestModels() {
        const request = deferred<string[]>();
        loads.push(request);
        return request.promise;
      },
    },
  });
  let open = false;
  const collection = {
    enabled: true, updatedAt: 1, accountIds: [], apiKey: "primary",
    apiKeys: [{ id: "scoped", key: "primary", enabled: true, modelPrefix: "team", updatedAt: 1 }],
  };
  harness.render(() => harness.exports.useCodexTestModels(open, { ...collection }, "chat"));
  return {
    ...harness, collection, loads,
    toggle(active: boolean) { open = active; return harness.flush(); },
  };
}

test("test dialogs use only the primary key catalog and preserve its exact public IDs", async t => {
  const view = testDialog();
  t.after(view.unmount);
  assert.equal(view.loads.length, 0);
  assert.equal(view.toggle(true).loading, true);
  assert.equal(view.flush().modelId, "");
  view.loads[0].resolve(["team/image", "team/chat"]);
  await settlePromises();
  const result = view.flush();
  assert.equal(result.modelId, "team/chat");
  result.select("team/image");
  assert.equal(view.flush().modelId, "team/image");
  assert.equal(view.loads.length, 1);
  view.toggle(false);
  view.toggle(true);
  view.loads[1].resolve(["team/another"]);
  await settlePromises();
  assert.equal(view.flush().modelId, "team/another");
});

test("a replaced key cannot publish stale models and a catalog error can be retried", async t => {
  const view = testDialog();
  t.after(view.unmount);
  view.toggle(true);
  view.collection.apiKeys[0].id = "replacement";
  view.collection.apiKeys[0].enabled = false;
  view.flush();
  view.loads[1].reject("invalid_api_key");
  view.loads[0].resolve(["stale"]);
  await settlePromises();
  const failed = view.flush();
  assert.match(failed.error, /disabled/);
  assert.equal(failed.modelId, "");
  view.collection.apiKeys[0].enabled = true;
  assert.equal(view.flush().loading, true);
  view.loads[2].reject("service_unavailable");
  await settlePromises();
  view.flush().retry();
  assert.equal(view.flush().loading, true);
  view.loads[3].resolve(["current"]);
  await settlePromises();
  assert.equal(view.flush().modelId, "current");
  assert.equal(view.flush().error, "");
});
