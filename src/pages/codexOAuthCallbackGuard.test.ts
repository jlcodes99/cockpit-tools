import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";
import ts from "typescript";
import { deferred, settlePromises } from "../../tests/helpers/reactHookHarness";

// Exercise all three entry points with controllable callback and exchange promises.
const path = new URL("./useCodexAccountsOAuthController.ts", import.meta.url);
const source = ts.createSourceFile(path.pathname, readFileSync(path, "utf8"), ts.ScriptTarget.Latest, true);
const scripts = new Map<string, vm.Script>();
const entries = new Set(["handleSubmitOauthCallbackUrl", "handleRetryOauthTokenExchange", "finishOauthLogin", "resolveCompletedOauthAccount"]);
ts.forEachChild(source, function visit(node) {
  let expression: ts.Expression | undefined;
  let name = "";
  if (ts.isVariableDeclaration(node) && entries.has(node.name.getText(source))) {
    name = node.name.getText(source);
    expression = node.initializer;
    if (expression && ts.isCallExpression(expression) && expression.expression.getText(source) === "useCallback") {
      expression = expression.arguments[0];
    }
  } else if (ts.isCallExpression(node) && node.expression.getText(source) === "useLayoutEffect" &&
      node.arguments[0].getText(source).includes("activeOAuthRevision.current")) {
    name = "onDialogChange";
    expression = node.arguments[0];
  } else if (ts.isCallExpression(node) && node.expression.getText(source) === "listen" &&
      node.arguments[0].getText(source) === '"codex-oauth-login-completed"') {
    name = "completed";
    expression = node.arguments[1];
  }
  if (expression) {
    const code = ts.transpileModule("(" + expression.getText(source) + ")", {
      compilerOptions: { target: ts.ScriptTarget.ES2022 },
    }).outputText;
    scripts.set(name, new vm.Script(code));
  }
  ts.forEachChild(node, visit);
});

function fixture() {
  const submitted = deferred<void>();
  const exchanged = deferred<{ id: string }>();
  const events: unknown[] = [];
  const oauthLoginIdRef = { current: "old" };
  const codexAddRevisionRef = { current: 1 };
  const oauthCompletingRef = { current: false };
  const context = vm.createContext({
    oauthLoginIdRef, codexAddRevisionRef, oauthCompletingRef,
    oauthCallbackInput: "fixture", oauthCompletedAccountRef: { current: null },
    oauthEventSeqRef: { current: 0 }, oauthAttemptSeqRef: { current: 1 },
    showAddModalRef: { current: true }, addTabRef: { current: "oauth" },
    addStatusRef: { current: "idle" }, oauthProxyChanging: { current: false },
    disposed: false, lostSavedLogin: false, t: (key: string) => key,
    setAddStatus: (value: string) => events.push(["status", value]),
    setAddMessage: (value: string) => events.push(["message", value]),
    setOauthCallbackSubmitting: (value: boolean) => events.push(["submitting", value]),
    setOauthCallbackError: (value: unknown) => events.push(["field", value]),
    setOauthRetryAction: (value: unknown) => events.push(["retry", value]),
    codexService: { submitCodexOAuthCallbackUrl: () => { events.push("submit"); return submitted.promise; } },
    resolveCompletedOauthAccount: () => { events.push("exchange"); return exchanged.promise; },
    completeOauthSuccess: () => events.push("success"),
    completeOauthError: (_error: unknown, retry: boolean, manual = false) => events.push(["error", retry, manual]),
  });
  for (const [name, script] of scripts) {
    if (name !== "resolveCompletedOauthAccount") context[name] = script.runInContext(context);
  }
  return {
    submitted, exchanged, events, oauthCompletingRef,
    markExchanged: () => { context.oauthCompletedAccountRef.current = { loginId: "old" }; },
    automatic: () => context.completed({ payload: { loginId: "old" } }),
    manual: () => context.handleSubmitOauthCallbackUrl(),
    retry: () => context.handleRetryOauthTokenExchange(),
    replace(changeId: boolean) {
      if (changeId) oauthLoginIdRef.current = "new";
      else codexAddRevisionRef.current++;
      oauthCompletingRef.current = true;
      events.length = 0;
    },
  };
}

test("the same OAuth tab can replace an old dialog without inheriting its URL or exchange lock", () => {
  const cancellations: string[] = [];
  const data: Record<string, any> = {
    activeOAuthRevision: { current: 1 }, dialogRevision: 1, oauthSelectedActive: true, showAddModal: true,
    openingBrowserLogin: { current: "old" }, savedLoginChange: { current: 3 },
    oauthProxyChangeSequence: { current: 3 }, oauthProxyChanging: { current: true },
    oauthLoginIdRef: { current: "old" }, oauthActiveRef: { current: true }, oauthCompletingRef: { current: true },
    oauthCompletedAccountRef: { current: { loginId: "old" } }, oauthAttemptSeqRef: { current: 5 },
    oauthProxyEnabled: true, oauthUrl: "https://example.invalid/old",
    cancelOauthSession: async (id: string) => { cancellations.push(id); },
    setSavedLoginChoice: () => assert.fail("must keep new selection"),
  };
  for (const field of ["AddStatus", "AddMessage", "OpeningChromeLoginId", "ChangingSavedLogin", "OauthUrl",
    "OauthUrlCopied", "OauthTimeoutInfo", "OauthCallbackInput", "OauthCallbackSubmitting", "OauthCallbackError",
    "OauthRetryAction", "OauthPrepareError", "OauthPortInUse", "DeviceAuthStarting", "DeviceAuthInfo",
    "DeviceAuthError", "OauthMethod", "DeviceCodeCopied", "OauthProxyEnabled", "OauthProxyReady", "OauthProxyInput",
    "OauthProxyFieldError", "OauthProxyUsesAccountExit", "OauthProxyExitLabel", "OauthProxyDefaultAccountId"]) {
    data["set" + field] = (value: unknown) => { data[field] = value; };
  }
  const changed = scripts.get("onDialogChange")!.runInNewContext(data);
  changed();
  assert.deepEqual(cancellations, []);
  data.dialogRevision++;
  changed();
  changed();
  assert.deepEqual(cancellations, ["old"]);
  assert.equal(data.oauthLoginIdRef.current, null);
  assert.equal(data.oauthCompletedAccountRef.current, null);
  assert.equal(data.oauthCompletingRef.current, false);
  assert.equal(data.oauthProxyChanging.current, false);
  assert.equal(data.openingBrowserLogin.current, null);
  assert.equal(data.OauthUrl, "");
  assert.equal(data.AddStatus, "idle");
});

test("a completed exchange cannot populate the cache of a reopened dialog", async () => {
  const exchange = deferred<{ id: string }>();
  const codexAddRevisionRef = { current: 1 };
  const oauthCompletedAccountRef = { current: null };
  const resolve = scripts.get("resolveCompletedOauthAccount")!.runInNewContext({
    codexAddRevisionRef, oauthCompletedAccountRef, reauthTargetAccountId: "old",
    oauthLoginIdRef: { current: "login" }, showAddModalRef: { current: true }, addTabRef: { current: "oauth" },
    codexService: { completeCodexOAuthLogin: () => exchange.promise },
  });
  const pending = resolve("login");
  codexAddRevisionRef.current++;
  exchange.resolve({ id: "old" });
  assert.equal(await pending, null);
  assert.equal(oauthCompletedAccountRef.current, null);
});

for (const entry of ["automatic", "manual", "retry"] as const) {
  test(entry + " completion cannot update or unlock a replacement dialog", async () => {
    for (const changeId of [true, false]) {
      for (const fail of [true, false]) {
        const flow = fixture();
        flow.submitted.resolve();
        const pending = flow[entry]();
        await settlePromises();
        assert.ok(flow.events.includes("exchange"));
        flow.replace(changeId);
        if (fail) flow.exchanged.reject(new Error("late failure"));
        else flow.exchanged.resolve({ id: "one" });
        await pending;
        assert.deepEqual(flow.events, []);
        assert.equal(flow.oauthCompletingRef.current, true);
      }
    }
  });

  test(entry + " failure of the current exchange keeps retry available", async () => {
    const flow = fixture();
    flow.submitted.resolve();
    const pending = flow[entry]();
    await settlePromises();
    flow.exchanged.reject(new Error("exchange failed"));
    await pending;
    assert.deepEqual(flow.events.filter(e => Array.isArray(e) && e[0] === "error"), [
      ["error", true, entry === "manual"],
    ]);
    assert.equal(flow.oauthCompletingRef.current, false);
    if (entry !== "automatic") assert.deepEqual(flow.events[flow.events.length - 1], ["submitting", false]);
  });
}

test("a delayed manual callback cannot start an exchange after the dialog changes", async () => {
  const flow = fixture();
  const pending = flow.manual();
  flow.replace(false);
  flow.submitted.resolve();
  flow.exchanged.resolve({ id: "one" });
  await pending;
  assert.deepEqual(flow.events, []);
  assert.equal(flow.oauthCompletingRef.current, true);
});

test("a rejected manual callback is a field error, not an exchange retry", async () => {
  const flow = fixture();
  const pending = flow.manual();
  flow.submitted.reject(new Error("invalid callback"));
  await pending;
  assert.equal(flow.events.includes("exchange"), false);
  assert.deepEqual(flow.events.slice(-2), [["error", false, true], ["submitting", false]]);
  assert.equal(flow.oauthCompletingRef.current, false);
});

test("overlapping callback, retry and event process the current login only once", async () => {
  const flow = fixture();
  const pending = flow.manual();
  await Promise.all([flow.retry(), flow.automatic(), flow.manual()]);
  flow.submitted.resolve();
  flow.exchanged.resolve({ id: "one" });
  await pending;
  assert.deepEqual(flow.events.filter(event => typeof event === "string"), ["submit", "exchange", "success"]);
  assert.equal(flow.oauthCompletingRef.current, false);
});

test("retrying the remaining save step skips resubmitting an accepted callback", async () => {
  const flow = fixture();
  flow.markExchanged();
  flow.exchanged.resolve({ id: "one" });
  await flow.manual();
  assert.equal(flow.events.includes("submit"), false);
  assert.ok(flow.events.includes("success"));
  assert.ok(flow.events.some(event => Array.isArray(event) && event[1] === "common.saving"));
});
