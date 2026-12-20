// Fork-only disposable build. No machine profile, credentials, published
// releases or production updater. Only prepare the runner's clean checkout.
const fs = require('node:fs');
const path = require('node:path');
const { createHash } = require('node:crypto');
const assert = require('node:assert/strict');
const root = path.resolve(__dirname, '../..');
const mode = process.argv[2];
const read = name => fs.readFileSync(path.resolve(root, name), 'utf8');
const hash = file => createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const cfg = JSON.parse(read('src-tauri/tauri.conf.json'));
const name = 'Cockpit Tools Preview';
const identifier = 'com.jlcodes.cockpit-tools.local-preview';
const env = process.env;
let source = env.GITHUB_SHA;
assert(['check', 'prepare', 'package'].includes(mode));
assert.equal(cfg.version, JSON.parse(read('package.json')).version);
assert.equal(cfg.identifier, 'com.jlcodes.cockpit-tools');
if (mode !== 'check') {
  assert.equal(env.GITHUB_ACTIONS, 'true');
  assert.equal(env.RUNNER_ENVIRONMENT, 'github-hosted');
  assert.equal(env.GITHUB_REPOSITORY, 'xydadada/cockpit-tools');
  if (env.GITHUB_REF === 'refs/heads/codex/preview-flow-3be947fe') {
    // The preview UI suite uses a fixed product revision. Only its CI files may differ.
    source = '3be947fe2886ecea0bb5a4aeefbb08bb115b5c78';
    const git = (...args) => require('node:child_process').execFileSync('git', args, {cwd:root,encoding:'utf8'}).trim();
    assert.equal(git('rev-parse', 'HEAD'), env.GITHUB_SHA);
    assert.equal(git('merge-base', source, 'HEAD'), source);
    const files = git('diff','--no-renames','--name-only',source,'HEAD').split(/\r?\n/);
    assert.deepEqual(files.sort(), [
      '.github/ci/loopback-build.cjs',
      '.github/ci/loopback-provider.cjs',
      '.github/ci/packaged-preview.ps1',
      '.github/ci/password-manager-edge.cjs',
      '.github/ci/password-manager-preview.cjs',
      '.github/ci/webview-flow/form.html',
      '.github/workflows/packaged-preview.yml',
    ]);
    if (mode === 'prepare') assert.equal(git('status','--porcelain','--untracked-files=no'), '');
    console.log('Verified product tree', source, 'CI revision', env.GITHUB_SHA);
  } else {
    assert.equal(env.GITHUB_REF, 'refs/heads/codex/password-manager-windows-ci');
  }
  assert.equal(env.GITHUB_EVENT_NAME, 'push');
  assert.equal(path.resolve(env.GITHUB_WORKSPACE), root);
  assert.match(env.GITHUB_SHA, /^[a-f0-9]{40}$/);
}

function change(file, edits) {
  let text = read(file).replaceAll('\r\n', '\n');
  for (const [before, after] of edits) {
    assert.equal(text.split(before).length, 2, 'Unexpected preview input ' + file);
    text = text.replace(before, after);
  }
  if (mode === 'prepare') fs.writeFileSync(path.join(root, file), text);
}
if (mode !== 'package') {
  const setup = [
    'fn main() {',
    '    let Some(parent) = std::env::var_os("LOCALAPPDATA") else { std::process::exit(2); };',
    '    let profile = std::path::PathBuf::from(parent).join("Cockpit Tools Preview").join("Data");',
    '    if !profile.is_absolute() { std::process::exit(2); }',
    '    std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");',
    '    std::env::remove_var("COCKPIT_TEST_DATA_DIR");',
    '    std::env::remove_var("CODEX_ELECTRON_USER_DATA_PATH");',
    '    std::env::set_var("COCKPIT_TOOLS_PROFILE", "dev");',
    '    std::env::set_var("COCKPIT_TOOLS_DATA_DIR", &profile);',
    '    std::env::set_var("COCKPIT_TOOLS_API_PORT", "1456");',
    '    std::env::set_var("CODEX_HOME", profile.join("codex"));',
  ].join('\n');
  change('src-tauri/src/main.rs', [['fn main() {', setup]]);
  change('src-tauri/src/modules/edge_host.rs', [
    ['"tools.cockpit.edge"', '"tools.cockpit.preview"'],
    ['"tools.cockpit.edge.json"', '"tools.cockpit.preview.json"'],
    ['.join("Cockpit Tools")', '.join("Cockpit Tools Preview")'],
  ]);
  for (const n of ['auth-worker.mjs', 'setup.js']) {
    change('extensions/edge/' + n, [['tools.cockpit.edge', 'tools.cockpit.preview']]);
  }
  change('src-tauri/src/modules/codex_auth_diagnostic.rs', [
    ['if !crate::modules::account::is_dev_profile() {', 'if true {'],
  ]);
  change('src-tauri/src/modules/update_checker.rs', [[
    'dirs::data_local_dir()\n        .map(|d| d.join("cockpit-tools"))\n        .ok_or_else(|| "Failed to get data directory".to_string())',
    'crate::modules::account::get_data_dir().map(|d| d.join("preview-updates"))',
  ]]);
  const config = {
    productName: name, identifier,
    plugins: { 'deep-link': {desktop: {schemes: []}}, updater: {endpoints: []} },
    app: { windows: cfg.app.windows.map(w => ({...w, title: name})) },
  };
  if (mode === 'prepare') fs.appendFileSync(env.GITHUB_ENV, 'TAURI_CONFIG=' + JSON.stringify(config) + '\n');
  console.log('Checked preview settings and isolated resources for', cfg.version);
  process.exit(0);
}

assert.equal(JSON.parse(env.TAURI_CONFIG).identifier, identifier);
const receipts = JSON.parse(fs.readFileSync(path.join(env.RUNNER_TEMP,'edge-receipts/edge-diagnostic.json')));
assert(receipts.checked && receipts.autofill === 'on' && receipts.nativeVersion === cfg.version);
assert(read('src-tauri/src/main.rs').includes('join("Cockpit Tools Preview").join("Data")'));
const out = path.join(env.RUNNER_TEMP, 'isolated-preview');
fs.mkdirSync(out);
const files = {};
function copy(file, dest) {
  const src = path.resolve(root, file);
  assert(src.startsWith(root + path.sep) && fs.lstatSync(src).isFile());
  assert.match(dest, /^[a-z0-9_./-]+$/i);
  assert(dest.split('/').every(x => x && x !== '.' && x !== '..'));
  assert(!Object.hasOwn(files, dest));
  const target = path.join(out, dest);
  fs.mkdirSync(path.dirname(target), {recursive:true});
  fs.copyFileSync(src, target, fs.constants.COPYFILE_EXCL);
  files[dest] = hash(target);
  assert.equal(files[dest], hash(src));
}
copy('target/ci/cockpit-tools.exe', 'cockpit-tools.exe');
copy('target/ci/cockpit-cli.exe', 'cockpit-cli-bundled.exe');
assert.equal(files['cockpit-tools.exe'], env.CHECKED_EXE_SHA.toLowerCase());
if (fs.existsSync('target/ci/WebView2Loader.dll')) copy('target/ci/WebView2Loader.dll', 'WebView2Loader.dll');
assert(!cfg.bundle.externalBin);
for (const [source, dest] of Object.entries(cfg.bundle.resources)) copy('src-tauri/' + source, dest);
assert.equal(Object.keys(files).filter(n => n.startsWith('resources/cockpit-edge/')).length, 8);
assert(read('extensions/edge/setup.js').includes('tools.cockpit.preview'));
assert(read('extensions/edge/auth-worker.mjs').includes('tools.cockpit.preview'));
const record = {
  name, version: cfg.version, identifier, unsigned: true,
  source, buildRevision: env.GITHUB_SHA, files, testOnly: true,
  upstream: 'https://github.com/jlcodes99/cockpit-tools',
  sourceUrl: 'https://github.com/' + env.GITHUB_REPOSITORY + '/tree/' + source,
  license: 'CC-BY-NC-SA-4.0', licenseUrl: 'https://creativecommons.org/licenses/by-nc-sa/4.0/',
  changes: 'Test build with account management, sign-in helpers and isolated preview paths. No updater.',
};
fs.writeFileSync(path.join(out,'preview.json'), JSON.stringify(record,null,2) + '\n');
console.log('Packaged the exact checked preview executable', files['cockpit-tools.exe']);
