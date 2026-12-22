import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createHash } from "node:crypto";
import vm from "node:vm";

const file = (name: string) => readFileSync(new URL("../extensions/edge/" + name, import.meta.url), "utf8");

test("only the top-level OpenAI sign-in page receives the isolated helper", () => {
  const manifest = JSON.parse(file("manifest.json"));
  assert.equal(manifest.manifest_version, 3);
  assert.equal(manifest.minimum_chrome_version, "106");
  assert.equal(manifest.incognito, "spanning");
  assert.deepEqual(manifest.host_permissions, ["https://chatgpt.com/*", "https://auth.openai.com/*"]);
  assert.deepEqual(manifest.permissions, ["nativeMessaging", "webRequest"]);
  assert.deepEqual(manifest.content_scripts, [{
    matches: ["https://auth.openai.com/*"],
    js: ["login-fields.js", "content.js"],
    run_at: "document_idle",
    all_frames: false,
    world: "ISOLATED",
  }]);
  assert.equal(manifest.externally_connectable, undefined);
  assert.equal(manifest.web_accessible_resources, undefined);
  assert.equal(manifest.optional_host_permissions, undefined);
  assert.equal(manifest.optional_permissions, undefined);
  const id = createHash("sha256").update(Buffer.from(manifest.key, "base64")).digest("hex")
    .slice(0, 32).replace(/./g, n => String.fromCharCode(97 + parseInt(n, 16)));
  const host = readFileSync(new URL("../src-tauri/src/modules/edge_host.rs", import.meta.url), "utf8");
  assert.ok(host.includes('"chrome-extension://' + id + '/"'));
  assert.match(host, /"allowed_origins": \[ORIGIN\]/);
});

function launchPage(language = "en", remainingMs = 179000) {
  const source = readFileSync(new URL("../src-tauri/src/modules/codex_edge_launch.rs", import.meta.url), "utf8");
  const script = source.match(/const PAGE: &str = r#"[\s\S]*?<script>([\s\S]*?)<\/script>/)?.[1];
  assert.ok(script);
  let now = 0;
  let focused = true;
  const redirects: string[] = [];
  const message = { textContent: "" };
  const resume = { hidden: true, textContent: "继续登录", onclick: (_event: { isTrusted: boolean }) => {} };
  const budget = { textContent: "" };
  const events = new Map<string, () => void>();
  const addEventListener = (event: string, fn: () => void) => events.set(event, fn);
  const userActivation = { isActive: false };
  const document = {
    addEventListener, hidden: false, documentElement: { lang: "" }, title: "",
    hasFocus: () => focused,
    querySelector: (selector: string) => selector === "main" ? message : selector === "button" ? resume : selector === "small" ? budget : { textContent: "" },
  };
  const timers: Array<{ at: number; fn: () => void }> = [];
  assert.match(source, /^const TIMEOUT: Duration = Duration::from_secs\(180\);$/m);
  assert.ok(script.includes("__REMAINING_MS__"));
  vm.runInNewContext(script.replace("__REMAINING_MS__", String(remainingMs)), {
    document, window: { addEventListener }, navigator: { language, userActivation }, performance: { now: () => now },
    location: { replace: (path: string) => redirects.push(path) },
    setTimeout: (fn: () => void, ms: number) => {
      const timer = { at: now + ms, fn };
      timers.push(timer);
      return timer;
    },
    clearTimeout: (timer: typeof timers[number]) => {
      const index = timers.indexOf(timer);
      if (index !== -1) timers.splice(index, 1);
    },
  });
  return {
    redirects, message, document, resume, budget,
    click(trusted = true, active = true) {
      userActivation.isActive = active;
      resume.onclick({ isTrusted: trusted });
      userActivation.isActive = false;
    },
    event: (name: string) => events.get(name)!(),
    focus: (value: boolean) => { focused = value; },
    advance(until: number) {
      while (timers.length && timers[0].at <= until) {
        const timer = timers.shift()!;
        assert.ok(timer.at > now);
        now = timer.at;
        timer.fn();
      }
      now = until;
    },
  };
}

test("a cold Edge launch waits through the browser startup focus change and redirects only once", () => {
  const page = launchPage();
  page.advance(3000);
  assert.deepEqual(page.redirects, []);
  page.document.hidden = true;
  page.advance(5500);
  assert.deepEqual(page.redirects, []);
  page.document.hidden = false;
  page.focus(false);
  page.advance(7000);
  assert.deepEqual(page.redirects, []);
  page.focus(true);
  page.advance(7250);
  page.advance(30000);
  assert.deepEqual(page.redirects, ["continue"]);
});

test("a visible but unfocused Edge launch offers recovery before the one-use redirect", () => {
  for (const language of ["en", "zh-CN"]) {
    const page = launchPage(language);
    page.advance(5100);
    assert.deepEqual(page.redirects, []);
    page.focus(false);
    page.advance(6100);
    assert.equal(page.resume.hidden, false);
    assert.equal(page.resume.textContent, language === "en" ? "Continue sign-in" : "继续登录");
    page.click(false);
    page.document.hidden = true;
    page.focus(true);
    page.click();
    page.advance(7000);
    assert.deepEqual(page.redirects, []);
    page.document.hidden = false;
    page.click();
    page.click();
    page.advance(30000);
    assert.deepEqual(page.redirects, ["continue"]);
  }
});

test("a visible, explicitly activated button works even if Edge still reports stale focus", () => {
  const page = launchPage("zh-CN");
  page.focus(false);
  page.advance(6400);
  assert.match(page.budget.textContent, /173 秒/);
  page.click(false, true);
  page.click(true, false);
  assert.deepEqual(page.redirects, []);
  page.click();
  assert.deepEqual(page.redirects, ["continue"]);
  page.click();
  page.event("focus");
  page.advance(180000);
  assert.deepEqual(page.redirects, ["continue"]);
});

test("transient prompt focus cannot spend the ticket and foreground recovery needs no click", () => {
  const page = launchPage();
  page.focus(false);
  page.advance(8000);
  page.focus(true);
  page.event("focus");
  page.advance(8200);
  page.focus(false);
  page.event("blur");
  page.advance(11200);
  assert.deepEqual(page.redirects, []);
  page.focus(true);
  page.event("focus");
  page.advance(11599);
  assert.deepEqual(page.redirects, []);
  page.advance(11600);
  assert.deepEqual(page.redirects, ["continue"]);
});

test("hidden and expired launches reject activation even with a trusted gesture", () => {
  const page = launchPage("en", 8100);
  page.focus(false);
  page.advance(6500);
  page.document.hidden = true;
  page.event("visibilitychange");
  page.click();
  page.advance(8100);
  page.document.hidden = false;
  page.event("pageshow");
  page.click();
  assert.deepEqual(page.redirects, []);
  assert.match(page.message.textContent, /timed out/);
});

test("a long first-run prompt can release focus after 90 seconds without losing the launch", () => {
  const page = launchPage("zh-CN");
  page.focus(false);
  page.advance(90000);
  assert.equal(page.resume.hidden, false);
  assert.deepEqual(page.redirects, []);
  page.focus(true);
  page.click();
  page.advance(181000);
  assert.deepEqual(page.redirects, ["continue"]);
});

test("a slow startup uses the remaining desktop budget, not a fresh full timeout", () => {
  const page = launchPage("en", 14000);
  page.focus(false);
  page.advance(15000);
  page.focus(true);
  page.click();
  assert.match(page.message.textContent, /timed out/);
  assert.deepEqual(page.redirects, []);
});

test("an uninterrupted Edge launch needs no click and an expired recovery button does nothing", () => {
  const active = launchPage();
  active.advance(6100);
  assert.equal(active.resume.hidden, true);
  assert.deepEqual(active.redirects, ["continue"]);
  const stale = launchPage();
  stale.focus(false);
  stale.advance(181000);
  stale.focus(true);
  stale.click();
  assert.deepEqual(stale.redirects, []);
});

test("an expired background launch cannot redirect when the user returns", () => {
  for (const language of ["en", "zh-CN"]) {
    const page = launchPage(language);
    page.focus(false);
    page.advance(181000);
    page.focus(true);
    page.advance(190000);
    assert.deepEqual(page.redirects, []);
    assert.match(page.message.textContent, language === "en" ? /timed out/ : /超时/);
  }
});

test("startup registers the login worker without opening a competing setup tab", () => {
  const manifest = JSON.parse(file("manifest.json"));
  assert.equal(manifest.background.type, "module");
  assert.equal(manifest.options_page, "setup.html");
  assert.equal(manifest.action.default_popup, manifest.options_page);
  assert.equal(manifest.background.service_worker, "auth-worker.mjs");
  assert.doesNotMatch(file(manifest.background.service_worker),
    /\b(?:openOptionsPage|onInstalled)\b|\btabs\.create\s*\(/);
});

test("InPrivate setup distinguishes denial from failure, handles a blocked link and rechecks on return", async () => {
  const callbacks: Record<string, () => Promise<void>> = {};
  const addEventListener = (event: string, fn: () => Promise<void>) => { callbacks[event] = fn; };
  const fields: Record<string, { dataset: Record<string, string>; hidden: boolean; disabled?: boolean; textContent?: string; addEventListener: typeof addEventListener }> = {};
  for (const match of file("setup.html").matchAll(/id="([^"]+)"/g)) {
    fields[match[1]] = { dataset: {}, hidden: true, addEventListener: (type, fn) => {
      callbacks[match[1] + type] = fn;
    } };
  }
  let protocol = 0;
  const root = "chrome-extension://fixture/";
  const manifest = JSON.parse(file("manifest.json"));
  const ready = { script: root + manifest.background.service_worker, version: manifest.version, nativeHost: "tools.cockpit.edge" };
  let bundledVersion: unknown = manifest.version;
  let worker: unknown = ready;
  let activeTab: { id: number; windowId: number; incognito: boolean; url: string } | undefined;
  let lastRequest: unknown;
  let reloads = 0;
  let permission: boolean | undefined | Promise<boolean>;
  const links: string[] = [];
  vm.runInNewContext(file("setup.js"), {
    URL,
    fetch: async (url: string, options: { cache: string; redirect: string; credentials: string }) => {
      assert.equal(url, root + "manifest.json");
      assert.equal(options.cache, "no-store");
      assert.equal(options.redirect, "error");
      assert.equal(options.credentials, "omit");
      if (bundledVersion === null) throw new Error("unreadable manifest");
      return { ok: true, json: async () => ({ version: bundledVersion }) };
    },
    setTimeout: (fn: () => void, ms: number) => setTimeout(fn, protocol === -1 || permission instanceof Promise ? 1 : ms), clearTimeout,
    document: { documentElement: {}, getElementById: (id: string) => fields[id], addEventListener },
    window: { addEventListener },
    chrome: {
      runtime: { id: "fixture", getManifest: () => manifest, getURL: (path: string) => root + path,
        reload: () => { reloads++; },
        sendMessage: async (request: unknown) => {
          lastRequest = structuredClone(request);
          if (!activeTab) assert.equal(JSON.stringify(request), '{"action":"autofill_status"}');
          if (worker === undefined) throw new Error("no service worker");
          return worker;
        },
        sendNativeMessage: async (host: string, request: unknown) => {
        assert.equal(host, "tools.cockpit.edge");
        assert.equal(JSON.stringify(request), '{"action":"status"}');
        if (protocol === -1) return new Promise(() => {});
        if (protocol === -2) return { ok: false };
        if (protocol === -3) return null;
        if (!protocol) throw new Error("unavailable");
        return { ok: true, protocol, version: "1.0" };
      } }, i18n: { getUILanguage: () => "zh-CN" },
      extension: { isAllowedIncognitoAccess: async () => {
        if (permission === undefined) throw new Error("unavailable");
        return permission;
      } },
      tabs: { query: async () => [activeTab], create: async ({ url }: { url: string }) => { links.push(url); throw new Error("restricted"); } },
    },
  });
  await callbacks.focus();
  assert.match(fields.scope.textContent ?? "", /每一步都要点击.*顶部的 Cockpit 按钮.*当前项/);
  assert.equal(fields.state.dataset.state, "error");
  assert.equal(fields.connection.dataset.state, "error");
  protocol = -1;
  await callbacks.focus();
  assert.equal(fields.connection.dataset.state, "timeout");
  protocol = -2;
  await callbacks.focus();
  assert.equal(fields.connection.dataset.state, "error");
  assert.equal(fields.repair.hidden, false);
  protocol = -3;
  permission = false;
  await callbacks.focus();
  assert.equal(fields.connection.dataset.state, "error");
  assert.equal(fields.retry.hidden, false);
  permission = new Promise(() => {});
  await callbacks.retryclick();
  assert.equal(fields.state.dataset.state, "timeout");
  assert.equal(fields.configure.disabled, false);
  assert.deepEqual(links, []);
  let resolveOld!: (value: boolean) => void;
  permission = new Promise<boolean>(resolve => { resolveOld = resolve; });
  const old = callbacks.focus();
  assert.equal(fields.configure.disabled, true);
  assert.equal(fields.state.dataset.state, "pending");
  permission = true;
  protocol = 1;
  await callbacks.focus();
  resolveOld(false);
  await old;
  assert.equal(fields.state.dataset.state, "on");
  assert.equal(fields.connection.dataset.state, "incompatible");
  protocol = 2;
  await callbacks.focus();
  assert.equal(fields.connection.dataset.state, "on");
  assert.equal(fields.repair.hidden, true);
  assert.equal(fields.done.dataset.state, "on");
  assert.equal(fields.reload.hidden, true);
  assert.ok(fields.installed.textContent?.includes(manifest.version));
  assert.equal(fields.pageStatus.hidden, true);
  activeTab = { id: 42, windowId: 11, incognito: true, url: "https://auth.openai.com/log-in-or-create-account?state=fixture" };
  worker = { ...ready, page: "offered" };
  await callbacks.focus();
  assert.deepEqual(lastRequest, { action: "autofill_status", tab: { id: 42, windowId: 11, incognito: true } });
  assert.match(fields.pageStatus.textContent ?? "", /蓝色 Cockpit 按钮/);
  worker = { ...ready, page: "unrecognized" };
  await callbacks.focus();
  assert.match(fields.pageStatus.textContent ?? "", /尚未识别/);
  worker = { ...ready, page: "inactive" };
  await callbacks.focus();
  assert.match(fields.pageStatus.textContent ?? "", /没有有效/);
  worker = { ...ready, page: "constructor" };
  await callbacks.focus();
  assert.equal(fields.pageStatus.hidden, true);
  activeTab.url = "https://auth.openai.com.invalid/log-in";
  worker = ready;
  await callbacks.focus();
  assert.deepEqual(lastRequest, { action: "autofill_status" });
  activeTab = undefined;
  // The loaded worker still matches the old manifest after an in-place update.
  bundledVersion = "8.4.1";
  await callbacks.focus();
  assert.equal(fields.connection.dataset.state, "on");
  assert.equal(fields.done.dataset.state, "stale");
  assert.equal(fields.reload.hidden, false);
  assert.ok(fields.workerHint.textContent?.includes("8.4.1"));
  assert.equal(reloads, 0);
  for (const broken of [null, undefined, 42, "", "9.9.not-a-version"]) {
    bundledVersion = broken;
    await callbacks.focus();
    assert.equal(fields.done.dataset.state, "error");
    assert.equal(fields.reload.hidden, false);
  }
  bundledVersion = manifest.version;
  await callbacks.focus();
  assert.equal(fields.done.dataset.state, "on");
  assert.equal(fields.reload.hidden, true);
  for (const stale of [
    undefined, null, { ...ready, version: "0.0.1" }, { ...ready, script: root + "old.js" },
    { script: ready.script, version: ready.version }, { ...ready, nativeHost: "tools.cockpit.other" },
  ]) {
    worker = stale;
    await callbacks.focus();
    assert.equal(fields.connection.dataset.state, "on");
    assert.equal(fields.done.dataset.state, "error");
    assert.equal(fields.reload.hidden, false);
    assert.equal(fields.workerHint.hidden, false);
    assert.equal(reloads, 0);
  }
  await callbacks.reloadclick();
  await callbacks.reloadclick();
  assert.equal(reloads, 1);
  worker = ready;
  await callbacks.focus();
  assert.equal(fields.done.dataset.state, "on");
  assert.equal(fields.workerHint.hidden, true);
  assert.equal(fields.reload.hidden, true);
  await callbacks.reloadclick();
  assert.equal(reloads, 1);
  permission = false;
  await callbacks.configureclick();
  assert.equal(fields.state.dataset.state, "off");
  assert.equal(fields.retry.hidden, true);
  await Promise.all([callbacks.configureclick(), callbacks.configureclick()]);
  assert.deepEqual(links, ["edge://extensions/?id=fixture"]);
  assert.equal(fields.fallback.hidden, false);
  permission = true;
  await callbacks.focus();
  assert.equal(fields.state.dataset.state, "on");
  assert.equal(fields.fallback.hidden, true);
  permission = false;
  await callbacks.focus();
  assert.equal(fields.state.dataset.state, "off");
});

test("the desktop bundle includes the complete unpacked extension with a directory-only opener grant", () => {
  const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  const capability = JSON.parse(readFileSync(new URL("../src-tauri/capabilities/default.json", import.meta.url), "utf8"));
  const grants = capability.permissions.find((p: { identifier?: string }) =>
    p.identifier === "opener:allow-open-path").allow;
  assert.deepEqual(grants.filter((g: { path: string }) => g.path.includes("cockpit-edge")),
    [{ path: "$RESOURCE/resources/cockpit-edge" }]);
  const manifest = JSON.parse(file("manifest.json"));
  const html = file(manifest.options_page);
  const assets = Array.from(html.matchAll(/(?:src|href)="([^"]+)"/g), m => m[1]);
  const scripts = manifest.content_scripts.flatMap((entry: { js: string[] }) => entry.js);
  for (const name of new Set(["manifest.json", "selection.mjs", "auth-worker.mjs", ...scripts,
    manifest.options_page, manifest.action.default_popup, manifest.background.service_worker, ...assets])) {
    assert.ok(file(name).length > 0);
    assert.equal(config.bundle.resources["../extensions/edge/" + name], "resources/cockpit-edge/" + name);
  }
});
