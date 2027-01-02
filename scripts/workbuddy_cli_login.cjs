// Local preview. This launcher only opens Tencent's own interactive
// login. No token, desktop account file, or CLI conversation is read here.
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const comparable = p => process.platform === 'win32' ? p.toLowerCase() : p;
const physical = p => comparable(fs.realpathSync.native(p));

function prepare(config, slot) {
  const rows = config.profiles ?? [config];
  if (!Array.isArray(rows) || rows.length > 32 || !Number.isInteger(slot) || slot < 1 || slot > rows.length
      || (config.profiles && ('profileHome' in config || 'memberId' in config))
      || !path.isAbsolute(config.nodePath) || !path.isAbsolute(config.packageDir)
      || physical(config.nodePath) !== physical(process.execPath)) {
    throw new Error('Invalid slot or installation');
  }
  const entry = path.join(config.packageDir, 'bin', 'codebuddy');
  const manifest = JSON.parse(fs.readFileSync(path.join(config.packageDir, 'package.json'), 'utf8'));
  if (!fs.statSync(entry).isFile() || manifest.name !== '@tencent-ai/codebuddy-code'
      || manifest.version !== '2.192.0') throw new Error('Unsupported CLI');

  // Match the host's parse_config before opening the interactive login.
  const members = new Set(), paths = new Set();
  for (const row of rows) {
    if (typeof row.memberId !== 'string' || !/^workbuddy-oauth:[a-zA-Z0-9_.-]{1,180}$/.test(row.memberId)
        || row.memberId.includes('..') || !path.isAbsolute(row.profileHome)
        || row.profileHome.split(process.platform === 'win32' ? /[\\/]/ : '/').includes('..')) {
      throw new Error('Invalid member');
    }
    const member = row.memberId.toLowerCase();
    const home = physical(row.profileHome);
    const store = path.join(row.profileHome, '.codebuddy');
    const login = fs.existsSync(store) ? physical(store) : path.join(home, '.codebuddy');
    if (members.has(member) || home === login || paths.has(home) || paths.has(login)) {
      throw new Error('Overlapping profiles');
    }
    members.add(member);
    paths.add(home);
    paths.add(login);
  }
  const home = rows[slot - 1].profileHome;
  const cwd = path.join(home, 'empty');
  const temp = path.join(home, 'tmp');
  for (const dir of [cwd, temp]) {
    fs.mkdirSync(dir, { recursive: true });
    if (physical(dir) !== comparable(path.join(fs.realpathSync.native(home), path.basename(dir)))) {
      throw new Error('Unexpected directory redirection');
    }
  }
  const env = {
    HOME: home, USERPROFILE: home, CODEBUDDY_CONFIG_DIR: path.join(home, '.codebuddy'),
    APPDATA: path.join(home, 'AppData', 'Roaming'), LOCALAPPDATA: path.join(home, 'AppData', 'Local'),
    XDG_CONFIG_HOME: path.join(home, '.config'), XDG_CACHE_HOME: path.join(home, '.cache'),
    XDG_DATA_HOME: path.join(home, '.local', 'share'), TMP: temp, TEMP: temp, TMPDIR: temp,
    CODEBUDDY_INTERNET_ENVIRONMENT: 'internal', DISABLE_AUTOUPDATER: '1',
    CODEBUDDY_DISABLE_COMPILE_CACHE: '1',
    CODEBUDDY_DISABLE_CRON: '1', CODEBUDDY_DISABLE_PLUGIN_INSTALLS: '1',
    CODEBUDDY_DISABLE_EXTENDED_PLUGIN_HOOKS: '1', CODEBUDDY_PLUGIN_BACKGROUND_MANAGEMENT: '0',
    CODEBUDDY_CODE_DISABLE_BACKGROUND_TASKS: '1', CODEBUDDY_DISABLE_WORKFLOWS: '1',
    CODEBUDDY_DISABLE_FILE_LOGS: '1', DISABLE_TELEMETRY: 'true', DO_NOT_TRACK: '1',
  };
  for (const key of ['SystemRoot', 'WINDIR', 'COMSPEC', 'PATHEXT', 'TERM', 'COLORTERM', 'LANG']) {
    if (process.env[key]) env[key] = process.env[key];
  }
  const bin = path.dirname(process.execPath);
  env.PATH = env.SystemRoot ? [bin, path.join(env.SystemRoot, 'System32'), env.SystemRoot,
    path.join(env.SystemRoot, 'System32', 'WindowsPowerShell', 'v1.0')].join(path.delimiter)
    : [bin, '/usr/bin', '/bin'].join(path.delimiter);
  return { cwd, env, args: [entry, '--tools', '', '--strict-mcp-config', '--setting-sources', 'none'] };
}

if (require.main === module) {
  try {
    const file = path.resolve(__dirname, '..', 'workbuddy-cli.json');
    const slot = Number(process.argv[2]);
    const { cwd, env, args } = prepare(JSON.parse(fs.readFileSync(file, 'utf8')), slot);
    console.log('独立 CLI 账号 #' + slot + ' · 请选择 Chinese Site（中国站），核对登录的账号。');
    console.log('只信任本次空目录：' + cwd);
    console.log('登录成功后无需发消息，正常退出即可。请勿执行 /logout。');
    const child = spawnSync(process.execPath, args, { cwd, env, stdio: 'inherit', shell: false });
    process.exitCode = child.status ?? 1;
  } catch {
    console.error('无法打开独立登录窗口。请检查账号编号、独立目录、Node.js 与 CodeBuddy Code 2.192.0。');
    process.exitCode = 1;
  }
}
module.exports = { prepare };
