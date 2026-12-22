import assert from "node:assert/strict";
import test from "node:test";
import { Children, isValidElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { loadHookModule, settlePromises } from "../../tests/helpers/reactHookHarness";
import { isCodexPendingOAuthAccount } from "../types/codex";
import { inspectCodexAccountPaste } from "../utils/codexAccountPaste";
import { maskSensitiveValue } from "../utils/privacy";

const maskAccountText = (email: string) => maskSensitiveValue(email, true);

type Control = {
  children?: ReactNode;
  ref?: { current: unknown };
  value?: string;
  disabled: boolean;
  onClick(): void;
  onBlur(): void;
  onChange(event: { target: { value: string } }): void;
};

function controls(node: ReactNode, selects = false): Control[] {
  if (!isValidElement<Control>(node)) return [];
  if (selects ? node.type === "select" : node.type === "button" || node.type === "textarea") return [node.props];
  return Children.toArray(node.props.children).flatMap(child => controls(child, selects));
}

test("pasted rows stay masked unless explicitly revealed and clear without submitting", () => {
  const h = loadHookModule(new URL("./CodexAccountPaste.tsx", import.meta.url), {
    "../utils/codexAccountPaste": { inspectCodexAccountPaste },
    "../types/codex": { isCodexPendingOAuthAccount },
  });
  let tokenInput = "";
  const calls: string[] = [];
  const row = "demo@example.org----fixture----JBSWY3DPEHPK3PXP";
  const render = () => h.render(() => h.exports.CodexAccountPaste({
    maskAccountText,
    tokenInput, importing: false, tokenImportProgress: null,
    setTokenInput: (next: string) => { tokenInput = next; },
    t: (name: string) => name,
    savePastedAccounts: (_: string, launch?: { index: number; mode: string }) => calls.push(launch ? launch.mode + launch.index : "save"),
  }));
  const buttons = () => controls(render());
  const html = () => renderToStaticMarkup(render());
  assert.equal(buttons()[3].disabled, true);
  buttons()[0].onChange({ target: { value: row } });
  assert.match(html(), /codex-paste-masked/);
  assert.match(html(), /pasteAuthorize/);
  buttons()[1].onClick();
  assert.doesNotMatch(html(), /codex-paste-masked/);
  buttons()[1].onBlur();
  assert.match(html(), /codex-paste-masked/);
  buttons()[0].onChange({ target: { value: row + "\n" + row } });
  assert.match(html(), /skippedRows/);
  assert.doesNotMatch(html(), /duplicateRows|locateRow/);
  assert.doesNotMatch(html(), /pasteAuthorize/);
  assert.match(html(), /saveOnly/);
  assert.equal(buttons()[3].disabled, false);
  buttons()[0].onChange({ target: { value: row + "\n" + row.replace("fixture", "other") } });
  assert.match(html(), /duplicateRows/);
  assert.equal(buttons().find(c => c.children === "codex.token.locateRow")?.disabled, false);
  assert.equal(buttons().pop()?.disabled, true);
  buttons()[2].onClick();
  assert.equal(tokenInput, "");
  assert.deepEqual(calls, []);
  buttons()[0].onChange({ target: { value: row } });
  buttons()[3].onClick();
  buttons()[4].onClick();
  assert.deepEqual(calls, ["cockpit0", "save"]);
  const batch = row + "\r\n" + row + "\r\n" + row.replace("demo", "alias");
  buttons()[0].onChange({ target: { value: batch } });
  assert.ok(html().includes("3 · " + maskAccountText("alias@example.org")));
  assert.ok(!html().includes("2 · " + maskAccountText("demo@example.org")));
  assert.equal(controls(render(), true).length, 1);
  controls(render(), true)[0].onChange({ target: { value: "1" } });
  assert.match(html(), /saveAndAuthorize/);
  assert.equal(controls(render(), true).length, 2);
  controls(render(), true)[1].onChange({ target: { value: "private" } });
  buttons()[3].onClick();
  assert.deepEqual(calls, ["cockpit0", "save", "private1"]);
  controls(render(), true)[0].onChange({ target: { value: "1" } });
  buttons()[0].onChange({ target: { value: batch.replace("alias", "changed") } });
  assert.equal(controls(render(), true).length, 1);
  buttons()[3].onClick();
  assert.deepEqual(calls, ["cockpit0", "save", "private1", "save"]);
  h.unmount();
});

test("the import confirmation and saved choices follow the same email privacy setting as OAuth", async () => {
  const h = loadHookModule(new URL("./CodexAccountPaste.tsx", import.meta.url), {
    "../utils/codexAccountPaste": { inspectCodexAccountPaste },
    "../types/codex": { isCodexPendingOAuthAccount },
  });
  // These aliases collided in the former first-letter + last-two-letters mask.
  const accounts = ["alias+blue01", "alias+green01"].map((name, index) => ({
    id: "local-" + index, email: name + "@example.invalid", authorization_status: "pending",
  }));
  const line = (a: typeof accounts[number]) => a.email + "----fixture-only----JBSWY3DPEHPK3PXP";
  let tokenInput = "\uFEFF  " + line(accounts[0]);
  let mask = (email: string) => email;
  const render = () => h.render(() => h.exports.CodexAccountPaste({
    accounts, tokenInput, importing: false, tokenImportProgress: null,
    maskAccountText: mask, t: (key: string) => key,
    setTokenInput: (value: string) => { tokenInput = value; },
    savePastedAccounts: async () => {
      tokenInput = "";
      return accounts.map((a, i) => ({ ...a, line: 2 * i + 1 }));
    },
  }));
  // Never inspect a textarea's serialized value as part of its visible summary.
  const summary = () => renderToStaticMarkup(render()).replace(/<textarea[\s\S]*?<\/textarea>/, "");
  assert.match(summary(), /codex.token.selectedLogin/);
  assert.ok(summary().includes(accounts[0].email));
  assert.doesNotMatch(summary(), /fixture-only|JBSW|\uFEFF/);
  mask = maskAccountText;
  assert.ok(summary().includes(maskAccountText(accounts[0].email)));
  assert.doesNotMatch(summary(), /example\.invalid|alias\+|fixture-only|JBSW/);
  controls(render())[0].onChange({ target: { value: "bad@example.invalid----invalid" } });
  assert.doesNotMatch(summary(), /codex.token.selectedLogin|@/);
  controls(render())[0].onChange({ target: { value: accounts.map(line).join("\r\n\r\n") } });
  assert.doesNotMatch(summary(), /example\.invalid|alias\+|fixture-only|JBSW/);
  mask = email => email;
  assert.ok(summary().includes("1 · " + accounts[0].email));
  assert.ok(summary().includes("3 · " + accounts[1].email));
  assert.doesNotMatch(summary(), /fixture-only|JBSW/);
  controls(render())[3].onClick();
  await settlePromises();
  assert.match(summary(), /codex.token.justSaved/);
  assert.ok(summary().includes("3 · " + accounts[1].email));
  mask = maskAccountText;
  assert.doesNotMatch(summary(), /example\.invalid|alias\+|fixture-only|JBSW/);
  h.unmount();
});

test("the first problem can be selected for replacement without revealing the rows", () => {
  const h = loadHookModule(new URL("./CodexAccountPaste.tsx", import.meta.url), {
    "../utils/codexAccountPaste": { inspectCodexAccountPaste },
    "../types/codex": { isCodexPendingOAuthAccount },
  });
  const row = "demo@example.invalid----示例----JBSWY3DPEHPK3PXP";
  const tokenInput = [row, "", row.replace("示例", "冲突"), "bad"].join("\r\n");
  const render = () => h.render(() => h.exports.CodexAccountPaste({
    maskAccountText,
    tokenInput, importing: false, tokenImportProgress: null,
    t: (key: string, args?: { row: number }) => args?.row ? key + args.row : key,
    savePastedAccounts: () => assert.fail("locating a problem must not save the form"),
  }));
  const items = controls(render());
  const events: unknown[] = [];
  items[0].ref!.current = {
    value: tokenInput.replace(/\r\n/g, "\n"),
    focus: () => events.push("focus"),
    setSelectionRange: (a: number, b: number) => events.push([a, b]),
  };
  items.find(item => item.children === "codex.token.locateRow3")!.onClick();
  assert.deepEqual(events, ["focus", [row.length + 2, 2 * row.length + 2]]);
  assert.match(renderToStaticMarkup(render()), /codex-paste-masked/);
  h.unmount();
});

test("save only keeps a masked, live picker for this paste and never switches to a different row", async () => {
  const h = loadHookModule(new URL("./CodexAccountPaste.tsx", import.meta.url), {
    "../utils/codexAccountPaste": { inspectCodexAccountPaste },
    "../types/codex": { isCodexPendingOAuthAccount },
  });
  const account = (id: string) => ({
    id, email: "fixture-" + id + "@example.invalid", authorization_status: "pending",
    account_password: "test-only-password", two_factor_secret: "JBSWY3DPEHPK3PXP",
  });
  const one = account("one");
  const two = account("two");
  const line = (a: typeof one) => [a.email, a.account_password, a.two_factor_secret].join("----");
  let accounts = [account("unrelated"), two, one];
  let tokenInput = [line(one), "", line(two)].join("\n");
  const opened: string[] = [];
  const render = () => h.render(() => h.exports.CodexAccountPaste({
    maskAccountText,
    accounts, tokenInput, importing: false, tokenImportProgress: null,
    t: (key: string) => key,
    setTokenInput: (value: string) => { tokenInput = value; },
    savePastedAccounts: async (_: string, launch?: unknown) => {
      assert.equal(launch, undefined);
      tokenInput = "";
      return [{ id: "one", email: one.email, line: 1 }, { id: "two", email: two.email, line: 3 }];
    },
    showEdgeSetup: true,
    openPendingAccountLogin: (a: typeof one, mode: string) => opened.push(a.id + "/" + mode),
  }));
  controls(render())[3].onClick();
  await settlePromises();
  const html = () => renderToStaticMarkup(render());
  assert.match(html(), /justSaved/);
  assert.ok(html().includes("1 · " + maskAccountText(one.email)));
  assert.ok(html().includes("3 · " + maskAccountText(two.email)));
  assert.doesNotMatch(html(), /fixture-|unrelated|test-only-password|JBSW|example\.invalid/);
  const login = () => controls(render()).pop()!;
  const picker = () => controls(render(), true)[0];
  assert.equal(login().disabled, true);
  picker().onChange({ target: { value: "two" } });
  assert.equal(login().disabled, false);
  const windowPicker = () => controls(render(), true)[1];
  assert.equal(windowPicker().value, "cockpit");
  assert.match(html(), /Microsoft Edge.*InPrivate/);
  windowPicker().onChange({ target: { value: "edge-private" } });
  assert.deepEqual(opened, []);
  accounts = [one, { ...two, email: "replacement@example.invalid" }];
  assert.equal(login().disabled, true);
  assert.equal(picker().value, "");
  accounts = [one, two];
  assert.equal(login().disabled, true, "a retired selection must stay cleared when its row returns");
  assert.equal(picker().value, "");
  picker().onChange({ target: { value: "two" } });
  assert.equal(login().disabled, false);
  accounts = [one, two, { ...two }];
  assert.equal(login().disabled, true);
  assert.doesNotMatch(html(), /3 ·/);
  accounts = [one, { ...two, authorization_status: "active", tokens: { access_token: "fixture" } } as typeof two];
  assert.equal(login().disabled, true);
  assert.equal(picker().value, "");
  login().onClick();
  assert.deepEqual(opened, []);
  picker().onChange({ target: { value: "one" } });
  login().onClick();
  assert.deepEqual(opened, ["one/edge-private"]);
  accounts = [];
  assert.doesNotMatch(html(), /justSaved/);
  controls(render())[0].onChange({ target: { value: line(two) } });
  accounts = [one, two];
  assert.doesNotMatch(html(), /justSaved/);
  h.unmount();
});

test("a failed group assignment stays separate from the next paste until retried or skipped", () => {
  const h = loadHookModule(new URL("./CodexAccountPaste.tsx", import.meta.url), {
    "../utils/codexAccountPaste": { inspectCodexAccountPaste },
  });
  const next = "next@example.invalid----fixture----JBSWY3DPEHPK3PXP";
  let tokenInput = "";
  let canRetryGroup = false;
  let pending = true;
  let importing = false;
  const actions: string[] = [];
  const render = () => h.render(() => h.exports.CodexAccountPaste({
    maskAccountText,
    tokenInput, importing, canRetryGroup, groupControl: "group chooser",
    tokenImportProgress: null, t: (key: string) => key,
    setTokenInput: (value: string) => { tokenInput = value; },
    retryGroup: pending ? (action = "retry") => actions.push(action) : undefined,
    savePastedAccounts: () => { actions.push("save"); },
  }));
  const button = (key: string) => controls(render()).find(item => item.children === key)!;
  assert.match(renderToStaticMarkup(render()), /group chooser/);
  assert.equal(button("codex.token.retryGroup").disabled, true);
  assert.equal(button("codex.token.skipGroup").disabled, false);
  controls(render())[0].onChange({ target: { value: next } });
  const saveOnly = () => button("codex.token.saveOnly");
  assert.equal(saveOnly().disabled, true);
  saveOnly().onClick();
  assert.deepEqual(actions, []);
  canRetryGroup = true;
  assert.equal(button("codex.token.retryGroup").disabled, false);
  button("codex.token.retryGroup").onClick();
  importing = true;
  assert.equal(button("codex.token.retryGroup").disabled, true);
  assert.equal(button("codex.token.skipGroup").disabled, true);
  importing = false;
  canRetryGroup = false;
  button("codex.token.skipGroup").onClick();
  pending = false;
  assert.equal(tokenInput, next);
  assert.equal(saveOnly().disabled, false);
  saveOnly().onClick();
  assert.deepEqual(actions, ["retry", "skip", "save"]);
  h.unmount();
});

test("paste reveal expires on blur, timeout and page changes without clearing unsaved text", () => {
  const handlers = new Map<string, () => void>();
  const events = {
    addEventListener: (name: string, listener: () => void) => handlers.set(name, listener),
    removeEventListener: (name: string) => handlers.delete(name),
    setTimeout: (fn: () => void, ms: number) => {
      assert.equal(ms, 30000);
      handlers.set("expiry", fn);
      return 1;
    },
    clearTimeout: () => handlers.delete("expiry"),
  };
  const h = loadHookModule(new URL("./CodexAccountPaste.tsx", import.meta.url), {
    "../utils/codexAccountPaste": { inspectCodexAccountPaste },
  }, { window: events, document: events });
  const render = () => h.render(() => h.exports.CodexAccountPaste({
    maskAccountText,
    tokenInput: "invalid fixture", importing: false, t: (key: string) => key,
    setTokenInput: () => assert.fail("hiding must preserve unfinished input"),
  }));
  for (const name of ["expiry", "blur", "pagehide", "visibilitychange"]) {
    controls(render())[1].onClick();
    assert.doesNotMatch(renderToStaticMarkup(render()), /codex-paste-masked/);
    handlers.get(name)!();
    assert.match(renderToStaticMarkup(render()), /codex-paste-masked/);
    assert.equal(handlers.size, 0);
  }
  h.unmount();
});

test("Edge setup on Windows needs no account input and stays separate from the built-in sign-in", () => {
  const h = loadHookModule(new URL("./CodexAccountPaste.tsx", import.meta.url), {
    "../utils/codexAccountPaste": { inspectCodexAccountPaste },
    "./CodexEdgeSetup": { CodexEdgeSetup: () => "fixtureEdgeSetup" },
  });
  let tokenInput = "";
  const render = (showEdgeSetup = true) => h.render(() => h.exports.CodexAccountPaste({
    maskAccountText,
    tokenInput, showEdgeSetup, importing: false, tokenImportProgress: null,
    t: (name: string) => name,
    savePastedAccounts: () => assert.fail("setup must not submit input"),
  }));
  assert.doesNotMatch(renderToStaticMarkup(render(false)), /fixtureEdgeSetup/);
  assert.match(renderToStaticMarkup(render()), /fixtureEdgeSetup/);
  tokenInput = "fixture@example.invalid----example----JBSWY3DPEHPK3PXP";
  assert.doesNotMatch(renderToStaticMarkup(render()), /fixtureEdgeSetup/);
  assert.doesNotMatch(renderToStaticMarkup(render(false)), /Microsoft Edge/);
  assert.match(renderToStaticMarkup(render()), /value="edge".*value="edge-private"/);
  controls(render(), true)[0].onChange({ target: { value: "private" } });
  assert.match(renderToStaticMarkup(render()), /fixtureEdgeSetup/);
  assert.doesNotMatch(renderToStaticMarkup(render(false)), /fixtureEdgeSetup/);
  h.unmount();
});

test("Edge setup opens only the bundled directory and reports failure without leaking local paths", async () => {
  const requested: string[] = [];
  let fail = true;
  let registrationError = "registry";
  let launched = false;
  let disabled = true;
  let registrations = 0;
  const h = loadHookModule(new URL("./CodexEdgeSetup.tsx", import.meta.url), {
    "@tauri-apps/api/core": { invoke: async (...args: unknown[]) => {
      assert.deepEqual(args, ["configure_edge_host"]);
      registrations++;
      if (registrationError) throw registrationError;
      return launched;
    } },
    "@tauri-apps/api/path": { resolveResource: async (name: string) => {
      assert.equal(name, "resources/cockpit-edge");
      return "/fixture/" + name;
    } },
    "@tauri-apps/plugin-opener": { openPath: async (folder: string) => {
      requested.push(folder);
      if (fail) throw new Error("sensitive-local-path");
    } },
  });
  const render = () => h.render(() => h.exports.CodexEdgeSetup({
    disabled,
    t: (name: string) => name,
  }));
  const setupButton = () => controls(render())[0];
  assert.doesNotMatch(renderToStaticMarkup(render()), /edgeNotConnected|<details[^>]* open/);
  const missed = renderToStaticMarkup(h.render(() => h.exports.CodexEdgeSetup({
    t: (name: string) => name, disabled: false, missed: true,
  })));
  assert.match(missed, /<details[^>]* open/);
  assert.match(missed, /role="alert"[^>]*>codex.token.edgeNotConnected/);
  assert.match(missed, /codex.token.edgeFolder/);
  assert.equal(setupButton().disabled, true);
  await setupButton().onClick();
  assert.equal(registrations, 0);
  disabled = false;
  const initial = setupButton();
  const first = initial.onClick();
  initial.onClick();
  assert.equal(setupButton().disabled, true);
  await first;
  assert.equal(registrations, 1);
  assert.match(renderToStaticMarkup(render()), /edgeRegistration/);
  registrationError = "unsupported";
  await setupButton().onClick();
  assert.match(renderToStaticMarkup(render()), /edgeUnsupported/);
  assert.equal(requested.length, 0);
  registrationError = "";
  await setupButton().onClick();
  assert.match(renderToStaticMarkup(render()), /edgeMissing/);
  assert.doesNotMatch(renderToStaticMarkup(render()), /sensitive-local-path/);
  fail = false;
  await setupButton().onClick();
  assert.match(renderToStaticMarkup(render()), /edgeSteps/);
  assert.match(renderToStaticMarkup(render()), /edgeManual/);
  launched = true;
  await setupButton().onClick();
  assert.doesNotMatch(renderToStaticMarkup(render()), /edgeManual/);
  assert.match(renderToStaticMarkup(render()), /edgeSteps/);
  assert.deepEqual(requested, Array(3).fill("/fixture/resources/cockpit-edge"));
  h.unmount();
});
