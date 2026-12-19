import assert from "node:assert/strict";
import test from "node:test";
import { Children, isValidElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { deferred, loadHookModule, settlePromises } from "../../tests/helpers/reactHookHarness";
import { codexOtpPreview } from "../utils/codexLoginOtp";

const file = new URL("./CodexLoginDetails.tsx", import.meta.url);
const t = (key: string, args?: { seconds?: number; time?: number }) =>
  args?.time ? `Refreshes in ${args.time}s` : args?.seconds ? `${args.seconds}s` : key;
type Control = {
  children?: ReactNode;
  disabled: boolean;
  value: string;
  onClick(): void;
  onChange(event: { target: { value: string } }): void;
};
function controls(tree: ReactNode): Control[] {
  if (!isValidElement<Control>(tree)) return [];
  if (tree.type === "button" || tree.type === "input") return [tree.props];
  return Children.toArray(tree.props.children).flatMap(controls);
}

function clock() {
  const timers = new Map<number, { callback: () => void; delay: number }>();
  let id = 0;
  const window = Object.assign(new EventTarget(), {
    setTimeout(callback: () => void, delay: number) {
      timers.set(++id, { callback, delay });
      return id;
    },
    clearTimeout(handle: number) { timers.delete(handle); },
  });
  const document = Object.assign(new EventTarget(), { visibilityState: "visible" });
  const time = { now: 56000 };
  const globals = { window, document, Date: { now: () => time.now } };
  return { timers, time, globals };
}

test("reveals are scoped to one key and expire after backgrounding, sleep or clock rollback", () => {
  const { timers, time, globals } = clock();
  const h = loadHookModule(file, {
    "../hooks/useMfaCountdown": { useMfaSecond: () => Math.floor(time.now / 1000) },
    "../utils/codexLoginOtp": { codexOtpPreview },
  }, globals);
  // Public RFC 6238 vector, 6-digit truncation.
  const key = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
  let secret = key;
  const render = () => h.render(() => h.exports.CodexLoginOtp({ secret, t }));
  const html = () => renderToStaticMarkup(render());
  const press = () => controls(render())[0].onClick();
  const hidden = () => {
    assert.doesNotMatch(html(), /role="timer"|GEZDG|287082|359152/);
    assert.equal(timers.size, 0);
  };
  hidden();
  press();
  assert.match(html(), /287082/);
  assert.equal(timers.size, 1);
  const previous = Array.from(timers.values())[0];
  assert.equal(previous.delay, 60000);
  time.now = 57000;
  assert.match(html(), /Refreshes in 3s/);
  assert.doesNotMatch(html(), /287082/);
  secret = "JBSWY3DPEHPK3PXP";
  hidden();
  secret = key;
  hidden();
  time.now = 60000;
  press();
  assert.match(html(), /359152/);
  previous.callback();
  assert.match(html(), /359152/);
  globals.document.dispatchEvent(new Event("visibilitychange"));
  hidden();
  for (const [event, jump] of [["pagehide", 0], ["focus", 61000], ["pageshow", -2000]] as const) {
    press();
    assert.match(html(), /role="timer"/);
    time.now += jump;
    globals.window.dispatchEvent(new Event(event));
    hidden();
  }
  const click = controls(render())[0].onClick;
  click();
  click();
  hidden();
  press();
  render();
  Array.from(timers.values())[0].callback();
  hidden();
  press();
  render();
  h.unmount();
  assert.equal(timers.size, 0);
});

test("editor refreshes across a full period and rechecks the clock before copying", () => {
  const { time, globals } = clock();
  const h = loadHookModule(file, {
    "../hooks/useMfaCountdown": { useMfaSecond: () => Math.floor(time.now / 1000) },
    "../utils/codexLoginOtp": { codexOtpPreview },
  }, globals);
  const copies: string[] = [];
  const render = (secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ") => h.render(() =>
    h.exports.CodexNoteOtp({ secret, t, saving: false, copied: false, onCopy: (code: string) => copies.push(code) }));
  assert.match(renderToStaticMarkup(render()), /287082/);
  const delayed = controls(render())[0];
  delayed.onClick();
  time.now = 57000;
  delayed.onClick();
  assert.deepEqual(copies, ["287082"]);
  assert.equal(controls(render())[0].disabled, true);
  assert.match(renderToStaticMarkup(render()), /Refreshes in 3s/);
  assert.doesNotMatch(renderToStaticMarkup(render()), /287082/);
  time.now = 86000;
  assert.match(renderToStaticMarkup(render()), /359152/);
  delayed.onClick();
  assert.deepEqual(copies, ["287082", "359152"]);
  assert.equal(controls(render("234567")).length, 0);
  assert.match(renderToStaticMarkup(render("234567")), /twoFactorSecretInvalid/);
  h.unmount();
});

test("the authenticator list never substitutes raw secret characters for a missing code", () => {
  const { time, globals } = clock();
  const h = loadHookModule(file, {
    "../hooks/useMfaCountdown": { useMfaSecond: () => Math.floor(time.now / 1000) },
    "../utils/codexLoginOtp": { codexOtpPreview },
  }, globals);
  const records = ["234567", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"].map((secret, id) =>
    ({ secret, id: String(id), accountName: "", time: 0 }));
  const render = () => h.render(() => h.exports.CodexNoteKeyPicker({ t, records, selected: "", onSelect() {} }));
  assert.equal(controls(render())[0].disabled, true);
  assert.equal(controls(render())[1].disabled, false);
  assert.match(renderToStaticMarkup(render()), /287082/);
  time.now = 58000;
  const waiting = renderToStaticMarkup(render());
  assert.match(waiting, /2s/);
  assert.doesNotMatch(waiting, /234567|GEZDG|287082/);
  time.now = 60000;
  assert.match(renderToStaticMarkup(render()), /359152/);
  h.unmount();
});

test("a suspended countdown resynchronizes once with the current second and stops on unmount", () => {
  const { timers, time, globals } = clock();
  const h = loadHookModule(new URL("../hooks/useMfaCountdown.ts", import.meta.url), {}, globals);
  const render = (active: boolean) => h.render(() => h.exports.useMfaSecond(active));
  assert.equal(render(true), 56);
  assert.equal(timers.size, 1);
  globals.document.visibilityState = "hidden";
  globals.document.dispatchEvent(new Event("visibilitychange"));
  assert.equal(timers.size, 0);
  time.now = 111654;
  globals.window.dispatchEvent(new Event("focus"));
  assert.equal(timers.size, 0);
  globals.document.visibilityState = "visible";
  globals.window.dispatchEvent(new Event("pageshow"));
  globals.window.dispatchEvent(new Event("focus"));
  assert.equal(h.flushPending(), 111);
  assert.equal(timers.size, 1);
  assert.equal(Array.from(timers.values())[0].delay, 346);
  render(false);
  assert.equal(timers.size, 0);
  time.now = 223000;
  assert.equal(render(true), 223);
  h.unmount();
  globals.window.dispatchEvent(new Event("pageshow"));
  assert.equal(timers.size, 0);
});

test("a group write holds the import gate through reload and releases it on failure or unmount", async () => {
  const group = { id: "g", name: "group", accountIds: [] };
  const pending = deferred<typeof group>();
  const reload = deferred<void>();
  const events: unknown[] = [];
  let create = () => pending.promise;
  const h = loadHookModule(file, {
    "../services/codexAccountGroupService": {
      createCodexGroup: () => { events.push("create"); return create(); },
    },
  });
  const render = () => h.render(() => h.exports.CodexLoginGroups({
    t, target: null, disabled: false, codexGroups: [],
    onTarget: (id: string | null) => events.push(id),
    onBusyChange: (busy: boolean) => events.push(busy),
    reloadCodexGroups: () => reload.promise,
  }));
  const enter = () => controls(render())[1].onChange({ target: { value: "new" } });
  enter();
  const [clear, , save] = controls(render());
  save.onClick();
  save.onClick();
  clear.onClick();
  assert.deepEqual(events, [true, "create"]);
  pending.resolve(group);
  await settlePromises();
  assert.equal(controls(render())[2].disabled, true);
  reload.resolve();
  await settlePromises();
  assert.deepEqual(events, [true, "create", "g", false]);
  events.length = 0;
  create = async () => { throw new Error("private payload"); };
  enter();
  controls(render())[2].onClick();
  await settlePromises();
  assert.deepEqual(events, [true, "create", false]);
  const markup = renderToStaticMarkup(render());
  assert.match(markup, /groupFailed/);
  assert.doesNotMatch(markup, /private payload/);
  const last = deferred<typeof group>();
  create = () => last.promise;
  events.length = 0;
  controls(render())[2].onClick();
  h.unmount();
  last.resolve(group);
  await settlePromises();
  assert.deepEqual(events, [true, "create", false]);
});

test("switching accounts releases only the old group write and ignores its late error", async () => {
  const group = { id: "group", name: "group", accountIds: [] };
  const first = deferred<typeof group>();
  const second = deferred<typeof group>();
  const events: string[] = [];
  const h = loadHookModule(file, {
    "../services/codexAccountGroupService": {
      assignAccountsToCodexGroup: (_: string, [id]: string[]) =>
        id === "one" ? first.promise : second.promise,
    },
  });
  const render = (accountId: string) => h.render(() => h.exports.CodexLoginGroups({
    t, accountId, disabled: false, codexGroups: [group], reloadCodexGroups: async () => {},
    onBusyChange: (busy: boolean) => events.push(`${accountId}=${busy}`),
  }));
  controls(render("one"))[1].onChange({ target: { value: "draft for one" } });
  controls(render("one"))[0].onClick();
  const next = controls(render("two"));
  assert.equal(next[1].value, "");
  assert.equal(next[0].disabled, false);
  next[0].onClick();
  first.reject(new Error("delayed error"));
  await settlePromises();
  assert.equal(controls(render("two"))[0].disabled, true);
  assert.doesNotMatch(renderToStaticMarkup(render("two")), /groupFailed|draft for one/);
  assert.deepEqual(events, ["one=true", "one=false", "two=true"]);
  second.resolve(group);
  await settlePromises();
  assert.equal(controls(render("two"))[0].disabled, false);
  assert.deepEqual(events, ["one=true", "one=false", "two=true", "two=false"]);
  h.unmount();
});
