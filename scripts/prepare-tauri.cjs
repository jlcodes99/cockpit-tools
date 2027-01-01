const { spawnSync } = require('node:child_process');
const path = require('node:path');

if (process.platform !== 'win32') {
  process.exit(0);
}

const repoRoot = path.resolve(__dirname, '..');
const targetNames = ['cockpit-tools.exe', 'cockpit_tools.exe'];
const targetExes = targetNames.map((name) =>
  path.resolve(repoRoot, process.env.CARGO_TARGET_DIR || 'target', 'debug', name).replace(/'/g, "''").toLowerCase()
);
const processFilter = targetNames.map((name) => `Name = '${name}'`).join(' OR ');

const script = `
$ErrorActionPreference = 'Stop'
$targets = @(${targetExes.map((target) => `'${target}'`).join(', ')})
$processes = Get-CimInstance Win32_Process -Filter "${processFilter}" |
  Where-Object { $_.ExecutablePath -and ($targets -contains $_.ExecutablePath.ToLowerInvariant()) }
foreach ($process in $processes) {
  Stop-Process -Id $process.ProcessId -Force
  Write-Output ("Stopped stale Cockpit Tools debug process PID " + $process.ProcessId)
}
`;

const result = spawnSync(
  'powershell.exe',
  ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', script],
  {
    windowsHide: true,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  }
);

if (result.stdout) {
  process.stdout.write(result.stdout);
}

if (result.status !== 0) {
  if (result.stderr) {
    process.stderr.write(result.stderr);
  }
  process.exit(result.status ?? 1);
}
