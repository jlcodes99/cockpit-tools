const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '..');
const cargoBinPath = path.join(os.homedir(), '.cargo', 'bin');

function withToolchainPaths(options = {}) {
  const currentPath = process.env.PATH || '';
  const extraPaths = [cargoBinPath].filter((dir) => fs.existsSync(dir));
  const pathValue = extraPaths.length > 0
    ? `${extraPaths.join(path.delimiter)}${path.delimiter}${currentPath}`
    : currentPath;

  return {
    ...options,
    env: {
      ...process.env,
      ...options.env,
      PATH: pathValue,
    },
  };
}

function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: repoRoot,
    stdio: 'inherit',
    shell: false,
    ...withToolchainPaths(options),
  });

  if (result.error) {
    throw result.error;
  }

  if (result.status !== 0) {
    process.exit(typeof result.status === 'number' ? result.status : 1);
  }
}

function runFinal(command, args, options = {}) {
  const isMacBuild = process.platform === 'darwin' && ['build', 'bundle'].includes(process.argv[2]);
  const mounts = isMacBuild ? require('./release/dmg-mounts.cjs').createDmgMounts() : null;
  if (mounts) {
    mounts.watchBuildImages(path.resolve(repoRoot, process.env.CARGO_TARGET_DIR || 'target'));
    mounts.installExitHandlers();
  }
  let result;
  try {
    result = spawnSync(command, args, {
      cwd: repoRoot,
      stdio: 'inherit',
      shell: false,
      ...withToolchainPaths(options),
    });
  } finally {
    // Also clean Tauri's writable scratch image when the bundler fails.
    mounts?.cleanup();
  }

  if (result.error) {
    throw result.error;
  }

  process.exit(typeof result.status === 'number' ? result.status : 1);
}

function runTauriDirect(tauriArgs) {
  run('npm.cmd', ['run', 'sync-version'], { shell: process.platform === 'win32' });
  runFinal('npx.cmd', ['tauri', ...tauriArgs], { shell: process.platform === 'win32' });
}

if (process.platform !== 'win32') {
  run('npm', ['run', 'sync-version']);
  runFinal('npx', ['tauri', ...process.argv.slice(2)]);
}

const tauriArgs = process.argv.slice(2);
if (['build', 'bundle'].includes(tauriArgs[0]) && !tauriArgs.includes('--no-bundle')) {
  const { windowsCliConfigPath } = require('./release/prepare_windows_cli.cjs');
  const targetIndex = tauriArgs.indexOf('--target');
  let target = targetIndex >= 0 ? tauriArgs[targetIndex + 1]
    : tauriArgs.find((arg) => arg.startsWith('--target='))?.slice('--target='.length);
  if (!target) {
    const host = spawnSync('rustc', ['-vV'], withToolchainPaths({ encoding: 'utf8' }));
    if (host.error) throw host.error;
    if (host.status !== 0) throw new Error('Could not determine the Rust target');
    target = host.stdout.match(/^host:\s+(\S+)\s*$/mu)?.[1];
  }
  const config = windowsCliConfigPath(target);
  run(process.execPath, ['scripts/release/prepare_windows_cli.cjs', target]);
  tauriArgs.push('--config', config);
}

const vcvarsCandidates = [
  'C:\\Program Files\\Microsoft Visual Studio\\2022\\Professional\\VC\\Auxiliary\\Build\\vcvars64.bat',
  'C:\\Program Files\\Microsoft Visual Studio\\2022\\Enterprise\\VC\\Auxiliary\\Build\\vcvars64.bat',
  'C:\\Program Files\\Microsoft Visual Studio\\2022\\Community\\VC\\Auxiliary\\Build\\vcvars64.bat',
  'C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools\\VC\\Auxiliary\\Build\\vcvars64.bat',
];
const vcvars64Path = vcvarsCandidates.find((candidate) => fs.existsSync(candidate)) || '';

if (!vcvars64Path) {
  console.warn('vcvars64.bat not found, falling back to the existing shell environment.');
  runTauriDirect(tauriArgs);
}

const tempScriptPath = path.join(os.tmpdir(), `cockpit-tools-tauri-${process.pid}.cmd`);
const tauriCliPath = path.join(repoRoot, 'node_modules', '.bin', 'tauri.cmd');

if (!fs.existsSync(tauriCliPath)) {
  console.warn('Local tauri CLI not found, falling back to the existing shell environment.');
  runTauriDirect(tauriArgs);
}

const quotedArgs = tauriArgs.map((arg) => {
  if (/[\s"]/u.test(arg)) {
    return `"${arg.replace(/"/g, '""')}"`;
  }
  return arg;
});
const scriptBody = [
  '@echo off',
  `set "PATH=${cargoBinPath};%PATH%"`,
  `call "${vcvars64Path}"`,
  'if errorlevel 1 exit /b %errorlevel%',
  'call npm.cmd run sync-version',
  'if errorlevel 1 exit /b %errorlevel%',
  `call "${tauriCliPath}" ${quotedArgs.join(' ')}`.trim(),
].join('\r\n');

fs.writeFileSync(tempScriptPath, scriptBody);

try {
  runFinal('cmd.exe', ['/d', '/c', tempScriptPath]);
} finally {
  fs.rmSync(tempScriptPath, { force: true });
}
