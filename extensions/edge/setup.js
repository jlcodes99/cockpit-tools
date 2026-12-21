"use strict";
const nativeHost = "tools.cockpit.edge";
const zh = /^zh/i.test(chrome.i18n.getUILanguage());
document.documentElement.lang = zh ? "zh-CN" : "en";
const tr = (cn, en) => zh ? cn : en;
const el = id => document.getElementById(id);
const button = el("configure");
const retry = el("retry");
const reload = el("reload");
retry.textContent = tr("重新检查", "Check again");
reload.textContent = tr("重新加载扩展", "Reload extension");
el("installed").textContent = tr("自动填充组件", "Autofill component") + " · " + chrome.runtime.getManifest().version;
el("desktop").textContent = tr("本机连接程序", "Native messaging host");
el("scope").textContent = tr(
  "在 Cockpit 选好账号并打开 Edge。每一步都要点击 OpenAI 登录页顶部的 Cockpit 按钮，才会填入当前项。请核对后自行点「继续」或确认登录。",
  "Choose an account in Cockpit and open Edge. At each step, click the Cockpit button at the top of the OpenAI sign-in page to fill just that field. Check it, then click Continue or confirm sign-in yourself.",
);
el("heading").textContent = tr("检查 Edge 扩展", "Check the Edge extension");
const timeout = Symbol("timeout");
const checking = tr("检查中…", "Checking…");
async function probe(read) {
  let timer;
  try {
    return await Promise.race([
      read(),
      new Promise(resolve => { timer = setTimeout(() => resolve(timeout), 5000); }),
    ]);
  } catch {
    return undefined;
  } finally {
    clearTimeout(timer);
  }
}
async function checkWorker(current) {
  const field = el("done");
  field.dataset.state = "pending";
  field.textContent = checking;
  reload.hidden = true;
  el("workerHint").hidden = true;
  // The in-memory manifest and worker can both be stale after a desktop update.
  const [reply, bundled] = await Promise.all([
    probe(() => chrome.runtime.sendMessage({ action: "autofill_status" })),
    probe(async () => {
      const response = await fetch(chrome.runtime.getURL("manifest.json"), {
        cache: "no-store", redirect: "error", credentials: "omit",
      });
      if (!response.ok) return;
      const { version } = await response.json();
      return typeof version === "string" && /^\d+(?:\.\d+){0,3}$/.test(version) ? version : undefined;
    }),
  ]);
  if (revision !== current) return;
  const manifest = chrome.runtime.getManifest();
  const changed = typeof bundled === "string" && bundled !== manifest.version;
  const timedOut = reply === timeout || bundled === timeout;
  const ready = bundled === manifest.version && reply?.version === manifest.version &&
    reply.nativeHost === nativeHost && reply.script === chrome.runtime.getURL(manifest.background.service_worker);
  field.dataset.state = ready ? "on" : changed ? "stale" : timedOut ? "timeout" : "error";
  field.textContent = ready ? tr("已就绪", "Ready") : changed ? tr("需要重新加载", "Reload required") :
    timedOut ? tr("检查超时", "Timed out") : tr("未就绪", "Unavailable");
  el("workerHint").hidden = ready;
  el("workerHint").textContent = changed ? tr(
    "安装目录中的扩展版本为 " + bundled + "。请点「重新加载扩展」，再从 Cockpit 打开登录页。",
    "The installed extension is version " + bundled + ". Reload it, then reopen sign-in from Cockpit.",
  ) : tr(
    "自动填充组件未响应，或与当前的 Cockpit 不匹配。请点「重新加载扩展」，再从 Cockpit 打开登录页。",
    "The autofill component is unavailable or does not match this Cockpit installation. Reload the extension, then reopen sign-in from Cockpit.",
  );
  reload.disabled = false;
  reload.hidden = ready;
}
async function checkDesktop(current) {
  const field = el("connection");
  field.dataset.state = "pending";
  field.textContent = checking;
  el("repair").hidden = true;
  const result = await probe(() => chrome.runtime.sendNativeMessage(nativeHost, { action: "status" }));
  if (revision !== current) return;
  const state = result === timeout ? "timeout" : result?.ok !== true ? "error" :
    result.protocol === 2 && typeof result.version === "string" && result.version.trim() ? "on" : "incompatible";
  field.dataset.state = state;
  field.textContent = {
    on: tr("已连接", "Connected"), error: tr("未连接", "Disconnected"),
    timeout: tr("检查超时", "Timed out"), incompatible: tr("版本不兼容", "Incompatible"),
  }[state];
  el("repair").hidden = state === "on";
  el("repair").textContent = {
    timeout: tr("本机连接程序未在 5 秒内响应。请重新检查。", "The native host did not respond within 5 seconds. Check again."),
    error: tr("在 Cockpit 的「OAuth 授权」或空白的「导入账号」页展开「配置 Edge 扩展」，重新配置后返回此页。", "Run Edge setup again from OAuth Authorization or the empty Import accounts panel in Cockpit, then return here."),
    incompatible: tr("请重新加载当前 Cockpit 随附的 Edge 扩展。", "Reload the Edge extension bundled with your current Cockpit installation."),
  }[state] ?? "";
}
el("fallback").textContent = tr("在地址栏打开 edge://extensions，选择 Cockpit · Edge → 详细信息 → 在 InPrivate 中允许。", "Open edge://extensions and choose Cockpit · Edge → Details → Allow in InPrivate.");
let revision = 0;
async function check() {
  const current = ++revision;
  button.disabled = true;
  retry.hidden = true;
  button.textContent = checking;
  el("state").dataset.state = "pending";
  el("state").textContent = checking;
  el("hint").textContent = "";
  const desktop = Promise.all([checkDesktop(current), checkWorker(current)]);
  const allowed = await probe(() => chrome.extension.isAllowedIncognitoAccess());
  if (revision !== current) return;
  const status = allowed === true ? "on" : allowed === false ? "off" : allowed === timeout ? "timeout" : "error";
  el("state").dataset.state = status;
  el("state").textContent = {
    on: tr("已允许", "Allowed"), off: tr("待开启", "Off"), error: tr("未知", "Unknown"),
    timeout: tr("检查超时", "Timed out"),
  }[status];
  el("hint").textContent = {
    on: tr("已允许此扩展在 InPrivate 运行。", "This extension may run in InPrivate."),
    off: tr("打开详情，勾选「在 InPrivate 中允许」。回到此页会自动检查。", "Open details and select Allow in InPrivate. Return here to check automatically."),
    error: tr("请重试，或在 Edge 扩展管理页检查。", "Try again or check Edge extension settings."),
    timeout: tr("Edge 未返回无痕权限状态，请重新检查。", "Edge did not report InPrivate access. Check again."),
  }[status];
  if (status === "on") el("fallback").hidden = true;
  await desktop;
  if (revision !== current) return;
  button.disabled = false;
  button.textContent = status === "off" ? tr("打开扩展详情", "Open extension details") : retry.textContent;
  retry.hidden = status !== "off" || el("connection").dataset.state === "on";
}
reload.addEventListener("click", () => {
  if (reload.disabled || reload.hidden) return;
  reload.disabled = true;
  try {
    chrome.runtime.reload();
  } catch {
    reload.disabled = false;
    el("workerHint").textContent = tr(
      "请在 edge://extensions 中找到 Cockpit · Edge，点击「重新加载」。",
      "Open edge://extensions and select Reload for Cockpit · Edge.",
    );
  }
});
retry.addEventListener("click", check);
button.addEventListener("click", async () => {
  if (button.disabled) return;
  if (el("state").dataset.state !== "off") return check();
  const current = revision;
  button.disabled = true;
  el("fallback").hidden = false;
  try {
    await probe(() => chrome.tabs.create({ url: "edge://extensions/?id=" + chrome.runtime.id }));
  } finally {
    if (revision === current) button.disabled = false;
  }
});
window.addEventListener("focus", check);
document.addEventListener("visibilitychange", () => { if (!document.hidden) void check(); });
void check();
