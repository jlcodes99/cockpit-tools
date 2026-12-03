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

// 构建前置护栏：crates/cockpit-core/src/modules 与 src-tauri/src/modules 下的同名模块各有一份、
// 且两份都参与编译时，任一份单方面改动就是「app 编本地副本、core 编自己那份」的漂移。
// 历史上安全修复只改到 core 那份、用户机器上没生效，因此打包前先跑 scripts/check-duplicate-modules.cjs，
// 失败即中断构建。只对打包类子命令生效，`tauri dev` 的快速迭代不受影响。
function assertNoDuplicateModuleDrift() {
  const command = process.argv[2];
  if (command !== 'build' && command !== 'bundle') return;
  run(process.execPath, ['scripts/check-duplicate-modules.cjs']);
}

function runTauriDirect() {
  assertNoDuplicateModuleDrift();
  run('npm.cmd', ['run', 'sync-version'], { shell: process.platform === 'win32' });
  runFinal('npx.cmd', ['tauri', ...process.argv.slice(2)], { shell: process.platform === 'win32' });
}

if (process.platform !== 'win32') {
  assertNoDuplicateModuleDrift();
  run('npm', ['run', 'sync-version']);
  runFinal('npx', ['tauri', ...process.argv.slice(2)]);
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
  runTauriDirect();
}

const tempScriptPath = path.join(os.tmpdir(), `cockpit-tools-tauri-${process.pid}.cmd`);
const tauriCliPath = path.join(repoRoot, 'node_modules', '.bin', 'tauri.cmd');
const tauriArgs = process.argv.slice(2);

if (!fs.existsSync(tauriCliPath)) {
  console.warn('Local tauri CLI not found, falling back to the existing shell environment.');
  runTauriDirect();
}

const quotedArgs = tauriArgs.map((arg) => {
  if (/[\s"]/u.test(arg)) {
    return `"${arg.replace(/"/g, '""')}"`;
  }
  return arg;
});
const duplicateModuleGuardLine = ['build', 'bundle'].includes(tauriArgs[0])
  ? [`call "${process.execPath}" "scripts\\check-duplicate-modules.cjs"`, 'if errorlevel 1 exit /b %errorlevel%']
  : [];
const scriptBody = [
  '@echo off',
  `set "PATH=${cargoBinPath};%PATH%"`,
  `call "${vcvars64Path}"`,
  'if errorlevel 1 exit /b %errorlevel%',
  ...duplicateModuleGuardLine,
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
