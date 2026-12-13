import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { AntigravityCliInstallStatus } from '../../services/antigravityCliInstallService';

function elements(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(elements);
  return value?.props ? [value, ...elements(value.props.children)] : [];
}

function makeStatus(overrides: Partial<AntigravityCliInstallStatus> = {}): AntigravityCliInstallStatus {
  return {
    supported: true,
    minimumVersion: '1.5.22',
    ready: false,
    state: 'missing',
    resolvedPath: null,
    configuredPath: null,
    usesConfiguredPath: false,
    defaultInstallPath: '/Users/demo/.local/bin/agy',
    installCommand: 'curl -fsSL https://antigravity.google/cli/install.sh | bash',
    guideUrl: 'https://antigravity.google/download#antigravity-cli',
    installedVersion: null,
    targetVersion: null,
    jobId: null,
    phase: 'idle',
    receivedBytes: 0,
    totalBytes: null,
    error: null,
    ...overrides,
  };
}

test('agy distinguishes an oversized binary from an invalid archive or manifest', () => {
  const { resolveAntigravityCliInstallError } = loadHookModule(
    new URL('../../services/antigravityCliInstallService.ts', import.meta.url),
    { '@tauri-apps/api/core': {} },
  ).exports;
  const t = (key: string) => key;
  for (const prefix of ['', 'Error: ']) {
    assert.equal(
      resolveAntigravityCliInstallError(`${prefix}ANTIGRAVITY_CLI_ARCHIVE_TOO_LARGE`, t),
      'accounts.agyQuota.install.errors.archiveTooLarge',
    );
  }
  for (const code of ['ANTIGRAVITY_CLI_ARCHIVE_INVALID', 'ANTIGRAVITY_CLI_MANIFEST_INVALID']) {
    assert.equal(
      resolveAntigravityCliInstallError(code, t),
      'accounts.agyQuota.install.errors.invalidPackage',
    );
  }
});

test('antigravityCliInstallService deduplicates concurrent status probes and blocks duplicate install starts', async () => {
  const calls: Array<[string, unknown]> = [];
  const statusDeferred = deferred<AntigravityCliInstallStatus>();
  const startDeferred = deferred<AntigravityCliInstallStatus>();

  const serviceHarness = loadHookModule(
    new URL('../../services/antigravityCliInstallService.ts', import.meta.url),
    {
      '@tauri-apps/api/core': {
        invoke: (cmd: string, args?: unknown) => {
          calls.push([cmd, args]);
          if (cmd === 'antigravity_cli_install_status') return statusDeferred.promise;
          if (cmd === 'antigravity_cli_install_start') return startDeferred.promise;
          return Promise.resolve(makeStatus());
        },
      },
    },
  );
  const svc = serviceHarness.exports;
  svc.resetAntigravityCliInstallServiceForTests();

  const [probeA, probeB] = [
    svc.fetchAntigravityCliInstallStatus(false),
    svc.fetchAntigravityCliInstallStatus(false),
  ];
  assert.equal(calls.length, 1);
  statusDeferred.resolve(makeStatus());
  const [resA, resB] = await Promise.all([probeA, probeB]);
  assert.equal(resA.state, 'missing');
  assert.equal(resB.state, 'missing');

  // Rapid double-click on install issues only a single start IPC call.
  const [startA, startB] = [svc.startAntigravityCliInstall(), svc.startAntigravityCliInstall()];
  assert.equal(
    calls.filter(([cmd]) => cmd === 'antigravity_cli_install_start').length,
    1,
  );
  const runningSnapshot = makeStatus({
    jobId: 'job-123',
    phase: 'downloading',
    receivedBytes: 512 * 1024,
    totalBytes: 2 * 1024 * 1024,
  });
  startDeferred.resolve(runningSnapshot);
  const [startedA, startedB] = await Promise.all([startA, startB]);
  assert.equal(startedA.jobId, 'job-123');
  assert.equal(startedB.jobId, 'job-123');

  // While phase is busy ('downloading'), calling start again returns the active job immediately
  // without invoking Tauri again.
  const joined = await svc.startAntigravityCliInstall();
  assert.equal(joined.jobId, 'job-123');
  assert.equal(
    calls.filter(([cmd]) => cmd === 'antigravity_cli_install_start').length,
    1,
  );
  svc.resetAntigravityCliInstallServiceForTests();
});

test('banner hides when agy becomes ready and modal prevents backdrop click-to-close while surfacing errors', async () => {
  let currentStatus = makeStatus({ state: 'outdated', installedVersion: '1.5.21' });
  let startCount = 0;
  const reportedErrors: string[] = [];
  const listeners = new Set<(next: AntigravityCliInstallStatus) => void>();

  const makeImports = () => ({
    '@tauri-apps/plugin-opener': { openUrl: async () => {} },
    '@tauri-apps/plugin-clipboard-manager': { writeText: async () => {} },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../services/antigravityCliInstallService': {
      getCachedAntigravityCliInstallStatus: () => currentStatus,
      fetchAntigravityCliInstallStatus: async () => currentStatus,
      startAntigravityCliInstall: async () => {
        startCount += 1;
        currentStatus = makeStatus({ phase: 'failed', error: 'ANTIGRAVITY_CLI_INSTALL_TIMEOUT' });
        for (const fn of listeners) fn(currentStatus);
        return currentStatus;
      },
      cancelAntigravityCliInstall: async () => currentStatus,
      subscribeAntigravityCliInstallStatus: (fn: (next: AntigravityCliInstallStatus) => void) => {
        listeners.add(fn);
        return () => listeners.delete(fn);
      },
      isAntigravityCliInstallBusy: (phase?: string) =>
        phase === 'checking' || phase === 'downloading' || phase === 'verifying' || phase === 'installing',
      formatInstallBytes: (b: number) => `${b} B`,
      resolveAntigravityCliInstallError: (code: string) => `mapped:${code}`,
    },
    '../ModalErrorMessage': {
      ModalErrorMessage: 'ModalErrorMessage',
      useModalErrorState: () => ({
        message: reportedErrors[reportedErrors.length - 1] ?? '',
        scrollKey: reportedErrors.length,
        report: (msg: string) => reportedErrors.push(msg),
        clear: () => {
          reportedErrors.length = 0;
        },
      }),
    },
    '../PlatformLaunchPathField': { PlatformLaunchPathField: 'PlatformLaunchPathField' },
  });

  const bannerHarness = loadHookModule(
    new URL('./AntigravityCliInstallGuide.tsx', import.meta.url),
    makeImports(),
  );

  // Outdated state shows upgrade banner.
  bannerHarness.render(() => bannerHarness.exports.AntigravityCliGuideBanner({ onOpenModal: () => {} }));
  const bannerNodes = elements(bannerHarness.flush());
  assert.ok(
    bannerNodes.some(
      (node) =>
        node.type === 'span' && node.props.children === 'accounts.agyQuota.install.upgradeAction',
    ),
  );

  // Live transition to ready state hides banner automatically.
  currentStatus = makeStatus({ ready: true, state: 'ready', installedVersion: '1.5.24', phase: 'installed' });
  for (const fn of listeners) fn(currentStatus);
  assert.equal(bannerHarness.flush(), null);

  // Modal never binds onClick on modal-overlay and maps install failure inside modal.
  currentStatus = makeStatus({ state: 'missing' });
  const modalHarness = loadHookModule(
    new URL('./AntigravityCliInstallGuide.tsx', import.meta.url),
    makeImports(),
  );
  modalHarness.render(() =>
    modalHarness.exports.AntigravityCliInstallModal({
      onClose: () => {},
      onRefreshAllQuota: () => {},
    }),
  );
  const modalTree = elements(modalHarness.flush());
  const overlay = modalTree.find((node) => node.props.className === 'modal-overlay');
  assert.ok(overlay);
  assert.equal(overlay.props.onClick, undefined);

  const installBtn = modalTree.find(
    (node) => node.type === 'button' && node.props.className === 'btn btn-primary',
  );
  assert.ok(installBtn);
  installBtn.props.onClick();
  await settlePromises();
  modalHarness.flush();
  assert.equal(startCount, 1);
  assert.deepEqual(reportedErrors, ['mapped:ANTIGRAVITY_CLI_INSTALL_TIMEOUT']);
});
