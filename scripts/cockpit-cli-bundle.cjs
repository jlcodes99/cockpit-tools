const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const macTargets = ['aarch64-apple-darwin', 'x86_64-apple-darwin'];
// Tauri copies external binaries into Cargo's output directory. Keep its copy
// separate from the executable Cargo just built in the same directory.
const bundledName = 'cockpit-cli-bundled';

function prepareCockpitCliBundle({ args, platform, repoRoot, run, toolchainOptions }) {
  const separator = args.indexOf('--');
  const tauriArgs = separator === -1 ? args : args.slice(0, separator);
  const [action] = tauriArgs;
  if (!['darwin', 'win32'].includes(platform) || !['build', 'bundle'].includes(action) ||
      tauriArgs.some((arg) => ['--no-bundle', '--help', '-h', '--version', '-V'].includes(arg))) {
    return args;
  }

  const targetIndex = tauriArgs.findIndex((arg) => arg === '--target' || arg === '-t');
  const explicitTarget = targetIndex >= 0
    ? tauriArgs[targetIndex + 1]
    : tauriArgs.find((arg) => arg.startsWith('--target='))?.slice('--target='.length);
  const buildTarget = explicitTarget || process.env.CARGO_BUILD_TARGET;
  const target = buildTarget || /^host: (.+)$/m.exec(execFileSync('rustc', ['-vV'], {
    cwd: repoRoot, encoding: 'utf8', ...toolchainOptions,
  }))[1].trim();
  if (!target.endsWith('-apple-darwin') && !target.endsWith('-pc-windows-msvc')) return args;

  const debug = tauriArgs.includes('--debug') || tauriArgs.includes('-d');
  const profile = debug ? 'debug' : 'release';
  const targetDir = path.resolve(repoRoot, process.env.CARGO_TARGET_DIR || 'target');
  const executable = target.endsWith('-pc-windows-msvc') ? 'cockpit-cli.exe' : 'cockpit-cli';
  const binary = (triple) => path.join(targetDir, triple || '', profile, executable);
  const build = (triple) => run('cargo', [
    'build', '--locked', '--package', 'cockpit-cli',
    ...(debug ? [] : ['--release']), ...(triple ? ['--target', triple] : []),
  ]);

  const directory = path.join(repoRoot, '.tmp', 'cockpit-cli', profile);
  const extension = path.extname(executable);
  fs.mkdirSync(directory, { recursive: true });
  const stage = (sourceTarget, targetTriple) => {
    fs.copyFileSync(binary(sourceTarget), path.join(directory, `${bundledName}-${targetTriple}${extension}`));
  };

  const prebuilt = action === 'bundle' && platform === 'darwin' && macTargets.includes(target)
    && toolchainOptions?.env?.COCKPIT_PREBUILT_MAC_CLI === '1';
  if (!prebuilt && (action === 'build' || target !== 'universal-apple-darwin')) {
    if (target === 'universal-apple-darwin') {
      for (const triple of macTargets) {
        build(triple);
        stage(triple, triple);
      }
      fs.mkdirSync(path.dirname(binary(target)), { recursive: true });
      run('lipo', ['-create', ...macTargets.map(binary), '-output', binary(target)]);
    } else {
      build(buildTarget);
    }
  }

  stage(buildTarget, target);
  const configPath = path.join(directory, `tauri.${target}.conf.json`);
  const source = path.relative(path.join(repoRoot, 'src-tauri'), path.join(directory, bundledName));
  fs.writeFileSync(configPath, JSON.stringify({ bundle: { externalBin: [source.split(path.sep).join('/')] } }));
  return [...tauriArgs, '--config', path.relative(repoRoot, configPath), ...args.slice(tauriArgs.length)];
}

module.exports = { prepareCockpitCliBundle };
