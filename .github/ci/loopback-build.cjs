// Disposable build for a synthetic local provider. No new protocol in production,
// no changes to field selection, account binding, callback validation or storage.
'use strict';
const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const root = path.resolve(__dirname, '../..');
const write = process.argv[2] === 'prepare';
const env = process.env;
if (write) {
  assert.equal(process.platform, 'win32');
  assert.equal(env.GITHUB_ACTIONS, 'true');
  assert.equal(env.RUNNER_ENVIRONMENT, 'github-hosted');
  assert.equal(env.GITHUB_REPOSITORY, 'xydadada/cockpit-tools');
  assert.equal(env.GITHUB_REF, 'refs/heads/codex/preview-flow-3be947fe');
  assert.equal(path.resolve(env.GITHUB_WORKSPACE), root);
  assert.equal(env.GITHUB_EVENT_NAME, 'push');
} else assert.equal(process.argv[2], 'check');
function edit(file, pairs) {
  const p = path.resolve(root, file);
  let text = fs.readFileSync(p, 'utf8').replaceAll('\r\n','\n');
  for (const [from,to,count=1] of pairs) {
    assert.equal(text.split(from).length - 1, count, 'Unexpected source: '+file+' '+from);
    text = text.replaceAll(from, () => to);
  }
  if (write) fs.writeFileSync(p, text);
}
const src = 'src-tauri/src/';
const mod = src + 'modules/';
const hosted = 'http://127.0.0.1:18761';
const auth = 'http://127.0.0.1:18762';
const launch = '/codex/desktop-auth';
edit(mod+'codex_oauth.rs', [
  ['"https://auth.openai.com/oauth/authorize"', '"'+auth+'/oauth/authorize"', 2],
  ['"https://auth.openai.com/oauth/token"', '"'+auth+'/oauth/token"'],
  ['"https://chatgpt.com'+launch+'"', '"'+hosted+launch+'"'],
  ['link.scheme() != "https"\n        || link.host_str() != Some("chatgpt.com")', 'link.origin().ascii_serialization() != "'+hosted+'"'],
  ['let allowed = matches!(url.scheme(), "https" | "about");', 'let allowed = matches!(url.origin().ascii_serialization().as_str(), "'+hosted+'" | "'+auth+'") || url.as_str() == "about:blank";'],
]);
edit(mod+'codex_login_fields.rs', [
  ['url.scheme() == "https"\n        && url.host_str() == Some("auth.openai.com")\n        && url.port().is_none()', 'url.origin().ascii_serialization() == "'+auth+'"'],
]);
edit(mod+'codex_login_autofill.rs', [
  ['url.scheme() == "https"\n                    && url.host_str() == Some("chatgpt.com")\n                    && url.port().is_none()', 'url.origin().ascii_serialization() == "'+hosted+'"'],
  ['https://auth.openai.com',auth],
]);
for (const file of ['login-fields.js','selection.mjs','auth-worker.mjs']) {
  const pairs = [['https://auth.openai.com',auth],['"https:"','"http:"']];
  if (file === 'auth-worker.mjs') pairs.push(['https://chatgpt.com'+launch,hosted+launch]);
  edit('extensions/edge/'+file,pairs);
}
edit('extensions/edge/manifest.json', [
  ['"https://chatgpt.com/*",\n    "https://auth.openai.com/*"','"http://127.0.0.1/*"'],
  ['"https://auth.openai.com/*"','"http://127.0.0.1/*"'],
]);
// No account fields, tab URLs, account identifiers, or credentials in diagnostics.
// In this disposable build the observer records only predefined control-flow labels.
edit('extensions/edge/auth-worker.mjs', [
  ['let active;', `let active;
function trace(label) {
  void fetch("http://127.0.0.1:18762/worker-event/"+label,{redirect:"error",credentials:"omit",cache:"no-store"}).catch(()=>{});
}`],
  ['  active = flow;', '  active = flow; trace("start");'],
  ['  active = null;', '  trace("revoked"); active = null;'],
  ['if (active?.windowId !== undefined && id !== active.windowId) stop(active);',
    'if (active?.windowId !== undefined && id !== active.windowId) { trace(id === -1 ? "focus-none" : "focus-other"); stop(active); }'],
  ['if (active && tabId !== active.tabId) stop(active);','if (active && tabId !== active.tabId) { trace("tab-changed"); stop(active); }'],
  ['if (flow.pending) stop(flow);','if (flow.pending) { trace("pending-navigation"); stop(flow); }'],
  ['    throw new Error("inactive");', '    trace(!tab.active ? "inactive-tab" : !win.focused ? "inactive-window" : "inactive-context"); throw new Error("inactive");'],
  ['    flow.document = page.documentId;', '    trace("watching"); flow.document = page.documentId;'],
  ['    flow.last = message.step;', '    trace("acknowledged"); flow.last = message.step;'],
  ['  const {step, email} = message;', '  trace("requested"); const {step, email} = message;'],
  ['  if (email !== null && !same(email, flow.email)) return stop(flow);','  if (email !== null && !same(email, flow.email)) { trace("mismatch"); return stop(flow); }'],
  ['  if (!pending) return stop(flow);', '  if (!pending) {trace("sequence"); return stop(flow);}'],
  ['  const current = await context(flow, sender, generation);', '  trace(reply?.ok ? "native-ready" : "native-unavailable"); const current = await context(flow, sender, generation);'],
  ['if (sender.documentId === flow.document) stop(flow);', 'if (sender.documentId === flow.document) {trace("content-stop"); stop(flow);}'],
  ['  stop(flow);\n});\n\nasync function context', '  trace("tab-url"); stop(flow);\n});\n\nasync function context'],
]);
edit('.github/ci/password-manager-edge.cjs', [
  ['https://chatgpt.com/*,https://auth.openai.com/*','http://127.0.0.1/*'],
  ['https://auth.openai.com/*','http://127.0.0.1/*'],
  ['const binary = [', 'fs.appendFileSync(process.env.GITHUB_ENV,"FIXTURE_PROFILE="+root+"\\n");\nconst binary = ['],
]);
const ticket = String.raw`^http://127\.0\.0\.1:145[57]/auth/edge/[0-9a-f]{32}/$`;
const validTicket = new RegExp(ticket);
for (const port of [1455,1457]) {
  const url = `http://127.0.0.1:${port}/auth/edge/${'a'.repeat(32)}/`;
  assert(validTicket.test(url));
  for (const bad of [url+'continue',url+'?',url+'#',url.replace('127.0.0.1','localhost'),
      url.replace('127.0.0.1','user@127.0.0.1'),url.replace(String(port),'1456'),url.slice(0,-2)+'/']) {
    assert(!validTicket.test(bad));
  }
}
// Provision only the fresh fixture profile that already saw the setup page.
// The desktop still selects Edge, creates the grant and launches the browser.
edit(mod+'authorization_browser.rs', [
  ['    command\n        .arg(url.as_str())', [
    '    {',
    `        let ticket = regex::Regex::new(r"${ticket}").map_err(|_| UNAVAILABLE)?;`,
    '        if id != "edge" || !ticket.is_match(url.as_str()) { return Err(UNAVAILABLE.into()); }',
    '        let profile = std::env::var("FIXTURE_PROFILE").map_err(|_| UNAVAILABLE)?;',
    '        let ext = std::env::var("FIXTURE_EXTENSION").map_err(|_| UNAVAILABLE)?;',
    '        command.args(["--no-first-run", "--disable-sync", "--no-proxy-server", "--disable-background-networking",',
    '            "--disable-default-apps", "--disable-component-update",',
    '            "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1"])',
    '            .arg(format!("--user-data-dir={profile}"));',
    '        if std::env::var("PREVIEW_FORM").as_deref() == Ok("missing") {',
    '            command.arg("--disable-extensions");',
    '        } else {',
    '            command.arg(format!("--disable-extensions-except={ext}")).arg(format!("--load-extension={ext}"));',
    '        }',
    '    }',
    '    command',
    '        .arg(url.as_str())',
  ].join('\n')],
]);
edit(src+'main.rs',[
  ['fn main() {', 'fn main() {\n    if std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted") || std::env::var("GITHUB_REF").as_deref() != Ok("refs/heads/codex/preview-flow-3be947fe") { std::process::exit(2); }'],
  ['    if let Some(code) = antigravity_cockpit_tools_lib::try_run_edge_host() {',
  '    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--verify-offline-store")) {\n        std::process::exit(antigravity_cockpit_tools_lib::verify_offline_store());\n    }\n    if let Some(code) = antigravity_cockpit_tools_lib::try_run_edge_host() {'],
]);
// A NEW process with no access to the GUI's memory must recover the same
// two synthetic records, including the precise ID that was chosen before.
const inspector = [
  'pub fn verify_offline_store() -> i32 {',
  '    use modules::codex_account::{is_pending_oauth_account, list_accounts_checked};',
  '    let Ok(rows) = list_accounts_checked() else { return 40; };',
  '    if rows.len() != 2 { return 41; }',
  '    let Some(a) = rows.iter().find(|r| r.email == "amber-ui@example.invalid") else { return 42; };',
  '    let Some(b) = rows.iter().find(|r| r.email == "birch-ui@example.invalid") else { return 43; };',
  '    if a.id == b.id || !is_pending_oauth_account(a) || !a.tokens.access_token.is_empty() ||',
  '        a.account_password.as_deref() != Some("offline-first-qa") || a.two_factor_secret.as_deref() != Some("JBSWY3DPEHPK3PXP") { return 44; }',
  '    if b.account_password.as_deref() != Some("offline-second-qa") || b.two_factor_secret.as_deref() != Some("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ") { return 45; }',
  '    let Ok(dir) = modules::account::get_data_dir() else { return 46; };',
  '    let marker = dir.join("offline-id-check");',
  '    let ids = format!("{}\\n{}", a.id, b.id);',
  '    if !marker.exists() {',
  '        if !is_pending_oauth_account(b) || !b.tokens.access_token.is_empty() || std::fs::write(marker, ids).is_err() { return 47; }',
  '        return 10;',
  '    }',
  '    if std::fs::read_to_string(marker).ok() != Some(ids) { return 48; }',
  '    if is_pending_oauth_account(b) || b.user_id.as_deref() != Some("offline-birch") ||',
  '        b.account_id.as_deref() != Some("offline-workspace") || b.tokens.access_token != "offline-noncredential-fixture" { return 49; }',
  '    0',
  '}',
].join('\n');
if (write) fs.appendFileSync(path.join(root,src+'lib.rs'),'\n'+inspector+'\n');
console.log('Checked the loopback-only fixture substitutions. No live accounts or external provider.');
