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
async function workerStatus() {
  const request = { action: "autofill_status" };
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (tab && Number.isSafeInteger(tab.id) && Number.isSafeInteger(tab.windowId) &&
        typeof tab.incognito === "boolean" && tab.url && new URL(tab.url).origin === "https://auth.openai.com") {
      request.tab = { id: tab.id, windowId: tab.windowId, incognito: tab.incognito };
    }
  } catch { /* The setup page can also run without a readable tab. */ }
  return chrome.runtime.sendMessage(request);
}

function showPageStatus(page) {
  const status = el("pageStatus");
  const messages = {
    inactive: tr("本页没有有效的登录会话。请回到 Cockpit 选好账号，再打开新窗口。", "No active sign-in for this tab. Select the account in Cockpit and open a new window."),
    waiting: tr("已看到启动请求，登录页还没接上。请关闭面板并回到原标签页。", "Launch detected. Close this popup and return to the original sign-in tab to connect."),
    checking: tr("登录页已连接，正在识别输入框。", "The sign-in page is connected. Checking the form."),
    unrecognized: tr("登录页已连接，尚未识别到可安全填入的输入框。请关闭面板，点网页空白处收起其他弹窗。", "Connected, but no eligible field was detected. Close the popup and dismiss any overlays."),
    blocked: tr("当前输入框已有内容，或尚不能核对账号。请核对后从 Cockpit 重新打开。", "The field is populated or the account cannot be confirmed. Check it and reopen sign-in from Cockpit."),
    offered: tr("已识别输入框。请关闭面板，点网页顶部中间的蓝色 Cockpit 按钮。", "Field detected. Close this popup and click the blue Cockpit button at the top center of the page."),
    next: tr("已填入上一步。请核对后点网页上的「继续」，等待下一步。", "Previous field filled. Check it and click Continue on the page to advance."),
    refresh: tr("动态码即将更新。请稍等几秒，再点网页顶部的填入按钮。", "A new code is due. Wait a few seconds, then click the fill button on the page."),
  };
  status.textContent = Object.hasOwn(messages, page) ? messages[page] : "";
  status.hidden = !status.textContent;
}

async function checkWorker(current) {
  const field = el("done");
  field.dataset.state = "pending";
  field.textContent = checking;
  reload.hidden = true;
  showPageStatus();
  el("workerHint").hidden = true;
  // The in-memory manifest and worker can both be stale after a desktop update.
  const [reply, bundled] = await Promise.all([
    probe(workerStatus),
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
  if (ready) showPageStatus(reply.page);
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
