const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, '../..');
const tauriDir = path.join(root, 'src-tauri');

function windowsCliConfigPath(target) {
  if (!/^(?:i686|x86_64|aarch64)-pc-windows-(?:msvc|gnu|gnullvm)$/.test(target || '')) {
    throw new Error(`Expected a Windows target triple, received ${target || '(empty)'}`);
  }
  return `src-tauri/windows/generated-cli/${target}/tauri.conf.json`;
}

function prepareWindowsCli(target) {
  const configPath = windowsCliConfigPath(target);
  const input = spawnSync('cargo', [
    'build', '--locked', '--release', '--package', 'cockpit-cli-launcher',
    '--target', target, '--message-format=json',
  ], { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 16 * 1024 * 1024 });
  if (input.error) throw input.error;
  if (input.status !== 0) throw new Error(`CLI launcher build failed (${input.status ?? input.signal})`);

  const artifacts = input.stdout.trim().split(/\r?\n/u).map(JSON.parse);
  const executable = artifacts.find((artifact) => artifact.reason === 'compiler-artifact'
    && artifact.target.name === 'cockpit-cli-launcher' && artifact.executable)?.executable;
  if (!executable) throw new Error('Cargo did not report the CLI launcher executable');

  const config = path.join(root, configPath);
  const stage = path.dirname(config);
  const launcher = path.join(stage, 'cockpit-cli.exe');
  fs.mkdirSync(stage, { recursive: true });
  fs.copyFileSync(executable, launcher);
  const resource = path.relative(tauriDir, launcher).replaceAll('\\', '/');
  fs.writeFileSync(config, JSON.stringify({ bundle: {
    resources: { [resource]: 'bin/cockpit-cli.exe' },
    windows: { wix: {
      fragmentPaths: ['windows/cli-path.wxs'],
      componentRefs: ['CockpitCliShellPath'],
    } },
  } }, null, 2));
  return configPath;
}

if (require.main === module) console.log(prepareWindowsCli(process.argv[2]));

module.exports = { windowsCliConfigPath };
