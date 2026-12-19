import assert from "node:assert/strict";
import test from "node:test";
import { Children, isValidElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { deferred, loadHookModule, settlePromises } from "../../tests/helpers/reactHookHarness";
import * as login from "../utils/codexSavedLogin";
import { codexOtpPreview } from "../utils/codexLoginOtp";
import { getMfaOtpToken } from "../utils/mfaVault";

type Control = {
  children?: ReactNode;
  role?: string;
  "aria-label"?: string;
  "aria-pressed"?: boolean;
  "aria-expanded"?: boolean;
  disabled?: boolean;
  onClick(): void;
  onFocus(): void;
  onChange(event: { target: { value: string } }): void;
  onPaste(event: { clipboardData: { getData(key: string): string }; preventDefault(): void }): void;
  onDrop(event: { dataTransfer: { getData(key: string): string }; preventDefault(): void }): void;
  onKeyDown(event: object): void;
};
function find(tree: ReactNode, predicate: (item: Control, type: unknown) => boolean): Control[] {
  if (!isValidElement<Control>(tree)) return [];
  return [
    ...(predicate(tree.props, tree.type) ? [tree.props] : []),
    ...Children.toArray(tree.props.children).flatMap(child => find(child, predicate)),
  ];
}
const t = (key: string, params?: { seconds: number }) => params?.seconds ? params.seconds + "s" : key;
const first = { id: "a", email: "a@example.invalid", account_password: "fixture-one", authorization_status: "pending" };
const second = { id: "b", email: "b@example.invalid", two_factor_secret: "fixture-two", authorization_status: "pending" };
const group = { id: "group", name: "Family", accountIds: ["b"] };
const key = (value: string, isComposing = false) => ({
  key: value, nativeEvent: { isComposing }, preventDefault() {}, stopPropagation() {},
});

test("the OAuth email field allows typing, masks results and only binds an explicit choice", () => {
  let escape: (() => void) | null = null;
  const h = loadHookModule(new URL("./CodexLoginPicker.tsx", import.meta.url), {
    "../utils/codexSavedLogin": login,
    "../hooks/useEscClose": { useEscCloseTopmost: (open: boolean, close: () => void) => { escape = open ? close : null; } },
  }, { window: { requestAnimationFrame() {} } });
  const selected: unknown[] = [];
  const pasted: string[] = [];
  let query = "";
  let disabled = false;
  let allowSelection = true;
  const render = () => h.render(() => h.exports.CodexLoginPicker({
    accounts: [first, second], codexGroups: [group], t, disabled, allowSelection,
    pendingOAuthEmailInput: query, maskAccountText: () => "masked",
    handlePendingOAuthEmailInputChange: (text: string) => { query = text; },
    onSelect: (choice: unknown) => selected.push({ ...(choice as object) }),
    onPasteRows: (text: string) => pasted.push(text),
  }));
  const input = () => find(render(), item => item.role === "combobox")[0];
  const options = () => find(render(), item => item.role === "option");
  input().onFocus();
  assert.equal(options().length, 2);
  const markup = renderToStaticMarkup(render());
  assert.match(markup, /masked/);
  assert.doesNotMatch(markup, /fixture|@example.invalid/);
  let prevented = 0;
  const paste = (text: string) => input().onPaste({
    clipboardData: { getData: () => text }, preventDefault: () => { prevented++; },
  });
  paste(first.email);
  const row = first.email + "----fixture-password----bad!";
  paste(row);
  assert.equal(prevented, 1);
  assert.deepEqual(pasted, [row]);
  assert.equal(query, "");
  assert.equal(input()["aria-expanded"], false);
  input().onChange({ target: { value: "family" } });
  assert.equal(options().length, 1);
  input().onKeyDown(key("Enter"));
  assert.deepEqual(selected, []);
  input().onKeyDown(key("ArrowDown"));
  input().onKeyDown(key("Enter", true));
  assert.deepEqual(selected, []);
  input().onKeyDown(key("Enter"));
  assert.deepEqual(selected, [{ id: "b", email: second.email }]);
  assert.equal(input()["aria-expanded"], false);
  input().onChange({ target: { value: "" } });
  input().onKeyDown(key("ArrowUp"));
  input().onKeyDown(key("ArrowDown"));
  input().onKeyDown(key("Enter"));
  assert.deepEqual(selected[1], { id: "a", email: first.email });
  input().onFocus();
  assert.equal(options().length, 2);
  const dismiss = escape as (() => void) | null;
  assert.ok(dismiss);
  dismiss();
  assert.equal(options().length, 0);
  input().onChange({ target: { value: "new@example.invalid" } });
  assert.equal(options().length, 0);
  assert.equal(query, "new@example.invalid");
  input().onChange({ target: { value: "" } });
  disabled = true;
  assert.equal(options().length, 0);
  disabled = false;
  allowSelection = false;
  assert.equal(options().length, 0);
  assert.equal(input().disabled, false);
  allowSelection = true;
  input().onFocus();
  options()[1].onClick();
  assert.deepEqual(selected[2], { id: "b", email: second.email });
  h.unmount();
});

test("partial paste, drop and replacement text never enter the email search state", () => {
  const h = loadHookModule(new URL("./CodexLoginPicker.tsx", import.meta.url), {
    "../utils/codexSavedLogin": login,
    "../hooks/useEscClose": { useEscCloseTopmost() {} },
  });
  const imported: string[] = [];
  let disabled = false;
  const render = () => h.render(() => h.exports.CodexLoginPicker({
    accounts: [], codexGroups: [], t, disabled, allowSelection: false,
    pendingOAuthEmailInput: "unchanged", maskAccountText: () => "masked",
    handlePendingOAuthEmailInputChange: () => assert.fail("must not put a row in search"),
    onSelect: () => assert.fail("unexpected choice"),
    onPasteRows: (text: string) => imported.push(text),
  }));
  const input = () => find(render(), item => item.role === "combobox")[0];
  const transfer = (text: string, drop: boolean) => {
    const data = { getData(key: string) { assert.equal(key, "text/plain"); return text; } };
    let prevented = false;
    const preventDefault = () => { prevented = true; };
    if (drop) input().onDrop({ dataTransfer: data, preventDefault });
    else input().onPaste({ clipboardData: data, preventDefault });
    return prevented;
  };
  const rows = [
    first.email + "----fixture-password", first.email + "\r\nfixture-password",
    first.email + "\tfixture-password", "----fixture-password----",
    first.email + "----fixture-password----bad!\r\n" + second.email,
    "otpauth://totp/fixture?secret=fixture-key",
  ];
  for (const drop of [false, true]) {
    for (const ordinary of ["Family", first.email, first.email + "\r\n"]) {
      assert.equal(transfer(ordinary, drop), false);
    }
    for (const text of rows) assert.equal(transfer(text, drop), true);
    assert.equal(transfer("", drop), true);
  }
  input().onChange({ target: { value: rows[0] } });
  disabled = true;
  assert.equal(transfer(rows[0], false), true);
  assert.equal(transfer(rows[0], true), true);
  input().onChange({ target: { value: rows[0] } });
  assert.deepEqual(imported, [...rows, ...rows, rows[0]]);
  assert.doesNotMatch(renderToStaticMarkup(render()), /fixture/);
  h.unmount();
});

test("same-address options keep their numbers and keyboard identity on reorder and filter", () => {
  const h = loadHookModule(new URL("./CodexLoginPicker.tsx", import.meta.url), {
    "../utils/codexSavedLogin": login,
    "../hooks/useEscClose": { useEscCloseTopmost() {} },
  }, { window: { requestAnimationFrame() {} } });
  const other = { ...second, email: first.email.toUpperCase(), id: "local-only-b" };
  const one = { ...first, id: "local-only-a" };
  let accounts = [one, other];
  const selected: unknown[] = [];
  let query = "";
  const render = () => h.render(() => h.exports.CodexLoginPicker({
    accounts, codexGroups: [{ ...group, accountIds: [other.id] }], t, allowSelection: true,
    pendingOAuthEmailInput: query, maskAccountText: () => "masked",
    handlePendingOAuthEmailInputChange: (text: string) => { query = text; },
    onSelect: (choice: object) => selected.push({ ...choice }),
  }));
  const input = () => find(render(), item => item.role === "combobox")[0];
  input().onFocus();
  const html = () => renderToStaticMarkup(render());
  assert.match(html(), /masked · #1.*masked · #2/);
  assert.doesNotMatch(html(), /local-only|fixture|@example/i);
  input().onKeyDown(key("ArrowUp"));
  accounts = [other, one];
  assert.match(html(), /masked · #2.*masked · #1/);
  input().onKeyDown(key("Enter"));
  assert.deepEqual(selected, [{ id: other.id, email: other.email }]);
  input().onChange({ target: { value: "Family" } });
  assert.match(html(), /masked · #2/);
  assert.doesNotMatch(html(), /#1/);
  h.unmount();
});

test("a refreshed, missing or ambiguous mailbox cannot inherit a keyboard selection", () => {
  const h = loadHookModule(new URL("./CodexLoginPicker.tsx", import.meta.url), {
    "../utils/codexSavedLogin": login,
    "../hooks/useEscClose": { useEscCloseTopmost() {} },
  }, { window: { requestAnimationFrame() {} } });
  let accounts = [first, second];
  let disabled = false;
  const selected: string[] = [];
  const render = () => h.render(() => h.exports.CodexLoginPicker({
    accounts, codexGroups: [], t, disabled, allowSelection: true, pendingOAuthEmailInput: "",
    maskAccountText: () => "masked", onSelect: ({ email }: typeof first) => selected.push(email),
  }));
  const input = () => find(render(), item => item.role === "combobox")[0];
  const send = (value: string) => input().onKeyDown(key(value));
  const active = () => renderToStaticMarkup(render()).includes("aria-activedescendant");
  for (const refreshed of [
    [{ ...first, email: "replacement@example.invalid" }, second],
    [second], [first, { ...first }, second], [],
  ]) {
    send("ArrowDown");
    assert.equal(active(), true);
    accounts = refreshed;
    assert.equal(active(), false);
    send("Enter");
    accounts = [first, second];
    assert.equal(active(), false);
    send("Enter");
    assert.deepEqual(selected, []);
  }
  send("ArrowDown");
  disabled = true;
  assert.equal(active(), false);
  disabled = false;
  send("Enter");
  assert.deepEqual(selected, []);
  send("ArrowDown");
  accounts = [second, { ...first, email: first.email.toUpperCase() }];
  send("Enter");
  assert.deepEqual(selected, [first.email.toUpperCase()]);
  h.unmount();
});

test("new and existing groups use the selected ID, skip duplicate names and block double clicks", async () => {
  const writes: unknown[] = [];
  const saving = deferred<unknown>();
  const h = loadHookModule(new URL("./CodexLoginDetails.tsx", import.meta.url), {
    "../services/codexAccountGroupService": {
      createCodexGroup: async (...args: unknown[]) => { writes.push(["create", ...args]); return group; },
      assignAccountsToCodexGroup: async (...args: unknown[]) => { writes.push(["assign", ...args]); return saving.promise; },
      removeAccountsFromCodexGroup: async (...args: unknown[]) => { writes.push(["remove", ...args]); return group; },
    },
  });
  const attached = { ...group, id: "here", name: "Here", accountIds: ["a"] };
  let reloads = 0;
  const render = () => h.render(() => h.exports.CodexLoginGroups({
    accountId: "a", codexGroups: [group, attached], reloadCodexGroups: async () => { reloads++; }, t,
  }));
  const buttons = () => find(render(), (_, type) => type === "button");
  const input = () => find(render(), (_, type) => type === "input")[0];
  assert.equal(buttons()[0]["aria-pressed"], false);
  assert.equal(buttons()[1]["aria-pressed"], true);
  const choose = buttons()[0].onClick;
  choose();
  choose();
  assert.equal(buttons()[1].disabled, true);
  saving.resolve(group);
  await settlePromises();
  buttons()[1].onClick();
  await settlePromises();
  input().onChange({ target: { value: " FAMILY " } });
  buttons()[2].onClick();
  assert.match(renderToStaticMarkup(render()), /error.duplicate/);
  input().onChange({ target: { value: " School " } });
  input().onKeyDown(key("Enter", true));
  assert.equal(writes.length, 2);
  input().onKeyDown(key("Enter"));
  await settlePromises();
  assert.equal(reloads, 3);
  assert.deepEqual(JSON.parse(JSON.stringify(writes)), [
    ["assign", "group", ["a"]], ["remove", "here", ["a"]], ["create", "School", null, ["a"]],
  ]);
  h.unmount();
});

test("a group created for an import does not change the target of a later dialog", async () => {
  const saving = deferred<unknown>();
  const targets: string[] = [];
  const h = loadHookModule(new URL("./CodexLoginDetails.tsx", import.meta.url), {
    "../services/codexAccountGroupService": { createCodexGroup: () => saving.promise },
  });
  const render = () => h.render(() => h.exports.CodexLoginGroups({
    onTarget: (id: string) => targets.push(id), target: null, t, codexGroups: [], reloadCodexGroups: async () => {},
  }));
  find(render(), (_, type) => type === "input")[0].onChange({ target: { value: "School" } });
  find(render(), (_, type) => type === "button").pop()!.onClick();
  h.unmount();
  saving.resolve(group);
  await settlePromises();
  assert.deepEqual(targets, []);
});

test("the selected account code and countdown use a single clock and hide during rollover and blur", () => {
  // Public RFC 6238 test vector, truncated to six digits.
  const secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
  const clock = { now: 56 };
  const listeners = new Map<string, () => void>();
  const events = {
    addEventListener: (name: string, fn: () => void) => listeners.set(name, fn),
    removeEventListener: (name: string) => listeners.delete(name),
    setTimeout: () => 1, clearTimeout() {},
  };
  const h = loadHookModule(new URL("./CodexLoginDetails.tsx", import.meta.url), {
    "../hooks/useMfaCountdown": { useMfaSecond: () => clock.now },
    "../utils/codexLoginOtp": { codexOtpPreview },
  }, { window: events, document: events });
  const render = () => h.render(() => h.exports.CodexLoginOtp({ t, secret }));
  const html = () => renderToStaticMarkup(render());
  assert.doesNotMatch(html(), /287082|GEZDG/);
  find(render(), (_, type) => type === "button")[0].onClick();
  assert.match(html(), /287082.*4s/);
  clock.now = 57;
  assert.doesNotMatch(html(), /287082|GEZDG/);
  assert.match(html(), /••••••.*3s/);
  clock.now = 60;
  assert.match(html(), /359152.*30s/);
  listeners.get("blur")!();
  assert.doesNotMatch(html(), /359152|GEZDG/);
  assert.equal(listeners.size, 0);
  assert.equal(getMfaOtpToken("otpauth://totp/invalid?secret=%xx"), "");
  h.unmount();
});
