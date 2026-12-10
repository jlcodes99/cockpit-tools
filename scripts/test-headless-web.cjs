// Browser smoke test using Node 22's built-in CDP WebSocket support.
// Set HEADLESS_WEB_BROWSER to a Chromium executable; no npm packages are needed.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { createInterface } = require('node:readline');

const root = path.resolve(__dirname, '..');
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'cockpit-headless-web-'));
const token = 'browser-smoke-test-only-token-1234567890';
const browserPath = process.env.HEADLESS_WEB_BROWSER || (process.platform === 'darwin'
  ? '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge'
  : process.platform === 'win32'
    ? 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'
    : 'chromium');
const cliPath = process.env.COCKPIT_CLI_BINARY || path.join(root, 'target', 'debug', process.platform === 'win32' ? 'cockpit-cli.exe' : 'cockpit-cli');
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
let server, browser, socket;

async function waitFor(read, label) {
  for (let i = 0; i < 100; i++) {
    const result = await read();
    if (result) return result;
    await pause(100);
  }
  throw new Error(`Timed out waiting for ${label}`);
}

async function main() {
  let launchError;
  server = spawn(cliPath, ['serve', '--port', '0'], {
    env: { ...process.env, COCKPIT_WEB_TOKEN: token, COCKPIT_TOOLS_DATA_DIR: path.join(scratch, 'accounts'), CODEX_HOME: path.join(scratch, 'codex') },
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  server.on('error', error => { launchError = error; });
  let address;
  createInterface({ input: server.stderr }).on('line', line => {
    if (line.startsWith('Cockpit browser UI: ')) address = line.slice('Cockpit browser UI: '.length);
  });
  await waitFor(() => { if (launchError) throw launchError; return address; }, 'server address');
  const browserProfile = path.join(scratch, 'browser');
  browser = spawn(browserPath, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check', '--remote-debugging-address=127.0.0.1', '--remote-debugging-port=0', `--user-data-dir=${browserProfile}`, 'about:blank'], { stdio: 'ignore' });
  browser.on('error', error => { launchError = error; });
  const debugPort = await waitFor(() => {
    if (launchError) throw launchError;
    try { return fs.readFileSync(path.join(browserProfile, 'DevToolsActivePort'), 'utf8').split('\n')[0]; }
    catch { return null; }
  }, 'browser debug port');
  const pages = await (await fetch(`http://127.0.0.1:${debugPort}/json`)).json();
  socket = new WebSocket(pages.find(page => page.type === 'page').webSocketDebuggerUrl);
  await once(socket, 'open');
  let id = 0;
  let acceptConfirmation = true;
  const pending = new Map(), errors = [];
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    pending.set(++id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params }));
  });
  socket.addEventListener('message', event => {
    const response = JSON.parse(event.data), request = pending.get(response.id);
    if (request) {
      pending.delete(response.id);
      response.error ? request.reject(new Error(response.error.message)) : request.resolve(response.result);
    }
    if (response.method === 'Runtime.exceptionThrown') errors.push(response.params.exceptionDetails);
    if (response.method === 'Page.javascriptDialogOpening') void send('Page.handleJavaScriptDialog', { accept: acceptConfirmation });
  });
  const evaluate = async expression => {
    const result = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
    return result.result.value;
  };
  const ready = () => waitFor(() => evaluate('!document.body.hasAttribute("aria-busy")'), 'UI operation');
  const fill = (selector, value) => evaluate(`document.querySelector(${JSON.stringify(selector)}).value = ${JSON.stringify(value)}`);
  const click = selector => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
  const importCodexKey = async key => {
    await fill('#import-json', JSON.stringify({ auth_mode: 'apikey', OPENAI_API_KEY: key }));
    await evaluate('document.querySelector("#import-form").requestSubmit()');
    await ready();
  };
  const activeAccount = () => evaluate('document.querySelector(".active-account:not([hidden])")?.closest(".account").querySelector(".account-id").textContent');
  const switchButton = '[data-action="switch"]:not([hidden])';
  await send('Page.enable');
  await send('Runtime.enable');
  await send('Page.navigate', { url: address });
  // Module scripts attach form handlers after parsing. Submitting while only
  // the first part of the HTML exists can trigger native form navigation.
  await waitFor(() => evaluate('document.readyState === "complete" && !!document.querySelector("#connect-form")'), 'login form handlers');
  await fill('#token', 'incorrect');
  await evaluate('document.querySelector("#connect-form").requestSubmit()');
  await ready();
  assert.match(await evaluate('document.querySelector("#status").textContent'), /access token/);
  await fill('#token', token);
  await evaluate('document.querySelector("#connect-form").requestSubmit()');
  await ready();
  assert.equal(await evaluate('document.querySelector("#workspace").hidden'), false);

  await importCodexKey('sk-browser-test-fake-key');
  assert.equal(await evaluate('document.querySelectorAll(".account").length'), 1);
  assert.equal(await evaluate('document.body.textContent.includes("sk-browser-test-fake-key")'), false);
  assert.equal(await activeAccount(), undefined);
  assert.equal(await evaluate(`document.querySelector('${switchButton}').textContent`), 'Switch to this account');
  await click('[data-action="cli-command"]');
  await ready();
  assert.equal(await evaluate('document.querySelector("#codex-launch").hidden'), false);
  const launchCommand = await evaluate('document.querySelector("#codex-command").value');
  const instances = path.join(scratch, 'accounts', 'instances', 'codex');
  const [instance] = fs.readdirSync(instances);
  assert.match(instance, /^cli-[0-9a-f]{12}$/);
  assert.ok(launchCommand.endsWith(`CODEX_HOME='${path.join(instances, instance)}' codex -c 'cli_auth_credentials_store="file"'`));
  assert.equal(JSON.parse(fs.readFileSync(path.join(instances, instance, 'auth.json'), 'utf8')).OPENAI_API_KEY, 'sk-browser-test-fake-key');
  assert.equal(fs.existsSync(path.join(scratch, 'codex', 'auth.json')), false);
  await evaluate('navigator.clipboard.writeText = async value => { window.copiedCommand = value; }');
  await click('#copy-command');
  assert.equal(await evaluate('window.copiedCommand'), launchCommand);
  await click(switchButton);
  await ready();
  assert.match(await evaluate('document.querySelector("#status").textContent'), /Default account updated/);
  assert.equal(JSON.parse(fs.readFileSync(path.join(scratch, 'codex', 'auth.json'), 'utf8')).OPENAI_API_KEY, 'sk-browser-test-fake-key');
  const firstAccount = await activeAccount();
  assert.ok(firstAccount);
  await importCodexKey('sk-browser-second-fake-key');
  assert.equal(await activeAccount(), firstAccount);
  acceptConfirmation = false;
  await click(switchButton);
  await ready();
  assert.equal(await activeAccount(), firstAccount);
  assert.equal(JSON.parse(fs.readFileSync(path.join(scratch, 'codex', 'auth.json'), 'utf8')).OPENAI_API_KEY, 'sk-browser-test-fake-key');
  acceptConfirmation = true;
  await click(switchButton);
  await ready();
  assert.ok(await activeAccount());
  assert.notEqual(await activeAccount(), firstAccount);
  assert.equal(await evaluate('document.querySelectorAll(".active-account:not([hidden])").length'), 1);
  assert.equal(JSON.parse(fs.readFileSync(path.join(scratch, 'codex', 'auth.json'), 'utf8')).OPENAI_API_KEY, 'sk-browser-second-fake-key');
  await fill('#search', 'no-match');
  await evaluate('document.querySelector("#search").dispatchEvent(new Event("input"))');
  assert.equal(await evaluate('document.querySelectorAll(".account").length'), 0);
  await fill('#search', '');
  await evaluate('document.querySelector("#search").dispatchEvent(new Event("input"))');
  assert.equal(await evaluate('document.querySelectorAll(".account").length'), 2);

  await click('[data-platform="cursor"]');
  await ready();
  assert.equal(await evaluate('document.querySelector("#codex-launch").hidden'), true);
  const fixture = path.join(scratch, 'cursor.json');
  fs.writeFileSync(fixture, JSON.stringify({ email: 'browser@example.test', access_token: 'cursor-browser-test-secret' }));
  const { root: documentRoot } = await send('DOM.getDocument');
  const { nodeId } = await send('DOM.querySelector', { nodeId: documentRoot.nodeId, selector: '#import-file' });
  await send('DOM.setFileInputFiles', { nodeId, files: [fixture] });
  await ready();
  await evaluate('document.querySelector("#import-form").requestSubmit()');
  await ready();
  assert.equal(await evaluate('document.querySelector(".account h3").textContent'), 'browser@example.test');
  await click('[data-platform="copilot"]');
  await ready();
  assert.match(await evaluate('document.querySelector("#accounts").textContent'), /No GitHub Copilot accounts/);
  await click('[data-platform="codex"]');
  await ready();
  await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  assert.equal(await evaluate('document.documentElement.scrollWidth <= window.innerWidth'), true);
  if (process.env.HEADLESS_WEB_SCREENSHOT) {
    const screenshot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true });
    fs.writeFileSync(process.env.HEADLESS_WEB_SCREENSHOT, Buffer.from(screenshot.data, 'base64'));
  }
  await click('#disconnect');
  assert.equal(await evaluate('document.querySelector("#workspace").hidden'), true);
  assert.equal(await evaluate('document.querySelector("#codex-command").value'), '');
  assert.equal(await evaluate('document.querySelector("#import-json").value'), '');
  assert.deepEqual(errors, []);
  console.log('Browser checks passed: authentication, imports, file upload, switching, search, platform tabs, mobile layout, disconnect.');
}

main().catch(error => { console.error(error); process.exitCode = 1; }).finally(async () => {
  socket?.close();
  browser?.kill();
  server?.kill();
  await pause(500);
  fs.rmSync(scratch, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
});
