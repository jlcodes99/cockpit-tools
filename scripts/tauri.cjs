const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { prepareCockpitCliBundle } = require('./cockpit-cli-bundle.cjs');

const repoRoot = path.resolve(__dirname, '..');
const cargoBinPath = path.join(os.homedir(), '.cargo', 'bin');

function withToolchainPaths(options = {}) {
  const currentPath = process.env.PATH || '';
  const extraPaths = [cargoBinPath].filter((dir) => fs.existsSync(dir));
  const pathValue = extraPaths.length > 0
    ? `${extraPaths.join(path.delimiter)}${path.delimiter}${currentPath}`
    : currentPath;

  return {
    windowsHide: true,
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

const tauriArgs = process.env.COCKPIT_TAURI_VCVARS_READY && process.env.COCKPIT_TAURI_ARGS_JSON
  ? JSON.parse(process.env.COCKPIT_TAURI_ARGS_JSON)
  : process.argv.slice(2);
const windows = process.platform === 'win32';

function runTauriDirect() {
  const extension = windows ? '.cmd' : '';
  run(`npm${extension}`, ['run', 'sync-version'], { shell: windows });
  const args = prepareCockpitCliBundle({
    args: tauriArgs, platform: process.platform, repoRoot, run, toolchainOptions: withToolchainPaths(),
  });
  runFinal(process.execPath, [path.join(repoRoot, 'node_modules', '@tauri-apps', 'cli', 'tauri.js'), ...args]);
}

if (!windows || process.env.CI || process.env.COCKPIT_TAURI_VCVARS_READY) runTauriDirect();

const vcvarsCandidates = [
  'C:\\Program Files\\Microsoft Visual Studio\\2022\\Professional\\VC\\Auxiliary\\Build\\vcvars64.bat',
  'C:\\Program Files\\Microsoft Visual Studio\\2022\\Enterprise\\VC\\Auxiliary\\Build\\vcvars64.bat',
  'C:\\Program Files\\Microsoft Visual Studio\\2022\\Community\\VC\\Auxiliary\\Build\\vcvars64.bat',
  'C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools\\VC\\Auxiliary\\Build\\vcvars64.bat',
];
const vcvars64Path = vcvarsCandidates.find((candidate) => fs.existsSync(candidate)) || '';

if (!vcvars64Path) {
  console.warn('vcvars64.bat not found, falling back to the existing shell environment.');
  runTauriDirect();
}

const tempScriptPath = path.join(os.tmpdir(), `cockpit-tools-tauri-${process.pid}.cmd`);
const tauriCliPath = path.join(repoRoot, 'node_modules', '.bin', 'tauri.cmd');

if (!fs.existsSync(tauriCliPath)) {
  console.warn('Local tauri CLI not found, falling back to the existing shell environment.');
  runTauriDirect();
}

const scriptBody = [
  '@echo off',
  `set "PATH=${cargoBinPath};%PATH%"`,
  `call "${vcvars64Path}"`,
  'if errorlevel 1 exit /b %errorlevel%',
  'set "COCKPIT_TAURI_VCVARS_READY=1"',
  `"${process.execPath}" "${__filename}"`,
].join('\r\n');

fs.writeFileSync(tempScriptPath, scriptBody);

let result;
try {
  result = spawnSync('cmd.exe', ['/d', '/c', tempScriptPath], {
    cwd: repoRoot,
    stdio: 'inherit',
    ...withToolchainPaths({
      env: {
        COCKPIT_TAURI_ARGS_JSON: JSON.stringify(tauriArgs),
      },
    }),
  });
} finally {
  fs.rmSync(tempScriptPath, { force: true });
}
if (result.error) throw result.error;
process.exit(result.status ?? 1);
