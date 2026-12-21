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
    unifiedMinimumVersion: '1.5.28',
    unifiedReady: false,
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

test('an oversized CLI binary is distinguished from a corrupt archive or manifest', () => {
  const { resolveAntigravityCliInstallError } = loadHookModule(
    new URL('../../services/antigravityCliInstallService.ts', import.meta.url),
    { '@tauri-apps/api/core': { invoke: async () => {} } },
  ).exports;
  const translate = (key: string) => key;
  assert.equal(
    resolveAntigravityCliInstallError('Error: ANTIGRAVITY_CLI_ARCHIVE_TOO_LARGE', translate),
    'accounts.agyQuota.install.errors.archiveTooLarge',
  );
  for (const code of ['ANTIGRAVITY_CLI_ARCHIVE_INVALID', 'ANTIGRAVITY_CLI_MANIFEST_INVALID']) {
    assert.equal(resolveAntigravityCliInstallError(code, translate), 'accounts.agyQuota.install.errors.invalidPackage');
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
    '../DiagnosticDialog': { OperationErrorDialog: () => null },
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

  // A CLI capable of quota queries still needs a unified-login upgrade.
  currentStatus = makeStatus({ ready: true, state: 'ready', installedVersion: '1.5.24', phase: 'installed' });
  for (const fn of listeners) fn(currentStatus);
  assert.ok(elements(bannerHarness.flush()).some(node =>
    node.props.children === 'accounts.agyQuota.install.upgradeAction'));
  currentStatus = makeStatus({ ready: true, unifiedReady: true, state: 'ready', installedVersion: '1.5.28', phase: 'installed' });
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

function upgradeFixture(globals: Record<string, unknown> = {}) {
  let status = makeStatus({ installedVersion: '1.5.25', ready: true, state: 'ready' });
  const listeners = new Set<(update: AntigravityCliInstallStatus) => void>();
  const publish = (change: Partial<AntigravityCliInstallStatus>) => {
    status = { ...status, ...change };
    for (const listener of listeners) listener(status);
    return status;
  };
  const fixture = loadHookModule(new URL('./AntigravityCliInstallGuide.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      t: (key: string, args?: { version?: string }) => args?.version ? `${key} ${args.version}` : key,
    }) },
    '../DiagnosticDialog': { OperationErrorDialog: () => null },
    '../ModalErrorMessage': {},
    '../PlatformLaunchPathField': {},
    '../../services/antigravityCliInstallService': {
      getCachedAntigravityCliInstallStatus: () => status,
      fetchAntigravityCliInstallStatus: async () => status,
      subscribeAntigravityCliInstallStatus: (listener: (update: AntigravityCliInstallStatus) => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      isAntigravityCliInstallBusy: (phase: string) => phase === 'downloading',
      startAntigravityCliInstall: async () => publish({ jobId: 'upgrade', phase: 'downloading' }),
      cancelAntigravityCliInstall: async () => publish({ phase: 'cancelled' }),
      resolveAntigravityCliInstallError: (code: string) => code,
    },
  }, globals);
  return { ...fixture, publish };
}

test('a snoozed upgrade prompt survives remount and reappears after 24 hours', (t) => {
  let now = 1000;
  let saved = '';
  const globals = {
    Date: { now: () => now },
    localStorage: {
      getItem: () => saved,
      setItem: (_key: string, value: string) => { saved = value; },
      removeItem: () => { saved = ''; },
    },
  };
  const fixture = upgradeFixture(globals);
  const banner = fixture.render(() => fixture.exports.AntigravityCliGuideBanner({ onOpenModal() {} }));
  elements(banner).find(n => n.props.children === 'accounts.agyQuota.install.dismissAction').props.onClick();
  assert.equal(fixture.flush(), null);
  fixture.unmount();
  assert.equal(Number(saved), now + 86400000);
  now += 86399999;
  const next = upgradeFixture(globals);
  assert.equal(next.render(() => next.exports.AntigravityCliGuideBanner({ onOpenModal() {} })), null);
  next.unmount();
  now++;
  const last = upgradeFixture(globals);
  t.after(last.unmount);
  assert.ok(last.render(() => last.exports.AntigravityCliGuideBanner({ onOpenModal() {} })));
});

test('OAuth setup separates the installed and required versions, progress and path configuration', async (t) => {
  const fixture = upgradeFixture();
  t.after(fixture.unmount);
  let configured = false;
  fixture.render(() => fixture.exports.AntigravityCliUpgradeAction({
    onReady() {},
    setup: { outdated: true, onConfigure() { configured = true; } },
  }));
  await settlePromises();
  const nodes = () => elements(fixture.flush());
  const buttons = () => nodes().filter(node => node.type === 'button');
  assert.equal(nodes().find(node => node.type === 'strong').props.children, 'accounts.agyQuota.install.statusOutdated 1.5.25');
  assert.ok(nodes().some(node => node.props.children === 'accounts.agyQuota.install.bannerDesc 1.5.28'));
  assert.deepEqual(buttons().map(node => node.props.children), [
    'accounts.agyQuota.install.upgradeAction', 'accounts.agyQuota.install.configureAction',
  ]);
  buttons()[0].props.onClick();
  await settlePromises();
  fixture.publish({ receivedBytes: 50, totalBytes: 100 });
  assert.ok(nodes().find(node => node.props.role === 'status').props.children.includes('50%'));
  assert.equal(buttons()[0].props.children, 'common.cancel');
  fixture.publish({ phase: 'failed', error: 'timeout' });
  fixture.flush();
  const failure = nodes().find(node => node.props.message === 'timeout');
  assert.ok(failure);
  assert.ok(!nodes().some(node => node.props.children === 'timeout'));
  failure.props.onClose();
  assert.ok(!nodes().some(node => node.props.message === 'timeout'));
  buttons()[1].props.onClick();
  assert.equal(configured, true);
});

test('an inline upgrade resumes once after verification and never after cancellation or a different job', async (t) => {
  for (const outcome of ['success', 'failed', 'cancelled', 'different']) {
    const fixture = upgradeFixture();
    t.after(fixture.unmount);
    let calls = 0;
    fixture.render(() => fixture.exports.AntigravityCliUpgradeAction({ onReady() { calls++; } }));
    await settlePromises();
    const click = () => elements(fixture.flush()).find(node => node.type === 'button').props.onClick();
    click();
    await settlePromises();
    fixture.flush();
    if (outcome === 'cancelled') click();
    if (outcome === 'failed') fixture.publish({ phase: 'failed', error: 'timeout' });
    await settlePromises();
    fixture.flush();
    assert.equal(calls, 0);
    fixture.publish({ phase: 'installed', unifiedReady: true, jobId: outcome === 'different' ? 'other' : 'upgrade' });
    fixture.flush();
    fixture.flush();
    assert.equal(calls, outcome === 'success' ? 1 : 0);
  }
});

test('a version probe started before an upgrade cannot replace the running job', async () => {
  const old = deferred<AntigravityCliInstallStatus>();
  const harness = loadHookModule(new URL('../../services/antigravityCliInstallService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: (cmd: string) => cmd === 'antigravity_cli_install_status'
        ? old.promise : Promise.resolve(makeStatus({ jobId: 'new', phase: 'checking' })),
    },
  });
  const service = harness.exports;
  const probe = service.fetchAntigravityCliInstallStatus();
  await service.startAntigravityCliInstall();
  old.resolve(makeStatus({ ready: true, installedVersion: '1.5.25' }));
  assert.equal((await probe).jobId, 'new');
  assert.equal(service.getCachedAntigravityCliInstallStatus().phase, 'checking');
});
