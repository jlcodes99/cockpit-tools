import { invoke } from '@tauri-apps/api/core';
import type { TFunction } from 'i18next';

export type AntigravityCliInstallPhase =
  | 'idle'
  | 'checking'
  | 'downloading'
  | 'verifying'
  | 'installing'
  | 'installed'
  | 'cancelled'
  | 'failed';

export type AntigravityCliLocalState = 'ready' | 'missing' | 'outdated' | 'probe_failed';

export interface AntigravityCliInstallStatus {
  supported: boolean;
  minimumVersion: string;
  unifiedMinimumVersion: string;
  unifiedReady: boolean;
  ready: boolean;
  state: AntigravityCliLocalState;
  resolvedPath: string | null;
  configuredPath: string | null;
  usesConfiguredPath: boolean;
  defaultInstallPath: string | null;
  installCommand: string;
  guideUrl: string;
  installedVersion: string | null;
  targetVersion: string | null;
  jobId: string | null;
  phase: AntigravityCliInstallPhase;
  receivedBytes: number;
  totalBytes: number | null;
  error: string | null;
}

const CHANGE_EVENT = 'antigravity-cli-install-status-changed';
const POLL_INTERVAL_MS = 450;

let latestSnapshot: AntigravityCliInstallStatus | null = null;
let inflightStatus: Promise<AntigravityCliInstallStatus> | null = null;
let inflightForceStatus: Promise<AntigravityCliInstallStatus> | null = null;
let inflightStart: Promise<AntigravityCliInstallStatus> | null = null;
let pollTimer: ReturnType<typeof setTimeout> | null = null;
let subscriberCount = 0;

export function isAntigravityCliInstallBusy(phase: string | undefined): boolean {
  return (
    phase === 'checking' ||
    phase === 'downloading' ||
    phase === 'verifying' ||
    phase === 'installing'
  );
}

function publishSnapshot(next: AntigravityCliInstallStatus): AntigravityCliInstallStatus {
  const becameReady = (!latestSnapshot?.ready && next.ready)
    || (!latestSnapshot?.unifiedReady && next.unifiedReady);
  latestSnapshot = next;
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent(CHANGE_EVENT, { detail: next }));
    if (becameReady) {
      window.dispatchEvent(
        new CustomEvent('config-updated', { detail: { launchPathTarget: 'antigravity_cli' } }),
      );
    }
  }
  syncPollingLoop();
  return next;
}

function stopPollingLoop() {
  if (pollTimer !== null) {
    clearTimeout(pollTimer);
    pollTimer = null;
  }
}

function syncPollingLoop() {
  if (subscriberCount <= 0 || !isAntigravityCliInstallBusy(latestSnapshot?.phase)) {
    stopPollingLoop();
    return;
  }
  if (pollTimer !== null) return;
  pollTimer = setTimeout(() => {
    pollTimer = null;
    const running = latestSnapshot;
    void fetchAntigravityCliInstallStatus(false).catch((cause) => {
      if (running && running === latestSnapshot && isAntigravityCliInstallBusy(running.phase)) {
        publishSnapshot({ ...running, phase: 'failed', error: String(cause) });
      }
    });
  }, POLL_INTERVAL_MS);
}

export function getCachedAntigravityCliInstallStatus(): AntigravityCliInstallStatus | null {
  return latestSnapshot;
}

export function fetchAntigravityCliInstallStatus(
  force = false,
): Promise<AntigravityCliInstallStatus> {
  // An earlier version probe must not stop polling a newer installation.
  const previous = latestSnapshot;
  const publishProbe = (next: AntigravityCliInstallStatus) =>
    latestSnapshot && latestSnapshot !== previous && (latestSnapshot.jobId !== previous?.jobId
      || isAntigravityCliInstallBusy(latestSnapshot.phase)) ? latestSnapshot : publishSnapshot(next);
  if (force) {
    if (inflightForceStatus) return inflightForceStatus;
    const req = invoke<AntigravityCliInstallStatus>('antigravity_cli_install_status', {
      force: true,
    }).then(publishProbe);
    inflightForceStatus = req;
    const clear = () => {
      if (inflightForceStatus === req) inflightForceStatus = null;
    };
    void req.then(clear, clear);
    return req;
  }

  if (inflightForceStatus) return inflightForceStatus;
  if (inflightStatus) return inflightStatus;
  const req = invoke<AntigravityCliInstallStatus>('antigravity_cli_install_status', {
    force: false,
  }).then(publishProbe);
  inflightStatus = req;
  const clear = () => {
    if (inflightStatus === req) inflightStatus = null;
  };
  void req.then(clear, clear);
  return req;
}

export function startAntigravityCliInstall(): Promise<AntigravityCliInstallStatus> {
  // Frontend single-flight guard: rapid multi-clicks or simultaneous triggers from banner
  // and modal reuse the same in-flight start request or active running job.
  if (inflightStart) return inflightStart;
  if (latestSnapshot && isAntigravityCliInstallBusy(latestSnapshot.phase)) {
    return Promise.resolve(latestSnapshot);
  }
  const req = invoke<AntigravityCliInstallStatus>('antigravity_cli_install_start').then(
    publishSnapshot,
  );
  inflightStart = req;
  const clear = () => {
    if (inflightStart === req) inflightStart = null;
  };
  void req.then(clear, clear);
  return req;
}

export function cancelAntigravityCliInstall(): Promise<AntigravityCliInstallStatus> {
  return invoke<AntigravityCliInstallStatus>('antigravity_cli_install_cancel').then(
    publishSnapshot,
  );
}

export function subscribeAntigravityCliInstallStatus(
  listener: (status: AntigravityCliInstallStatus) => void,
): () => void {
  subscriberCount += 1;
  syncPollingLoop();

  if (typeof window === 'undefined') {
    return () => {
      subscriberCount = Math.max(0, subscriberCount - 1);
      syncPollingLoop();
    };
  }

  const onStatus = (event: Event) => {
    const detail = (event as CustomEvent<AntigravityCliInstallStatus>).detail;
    if (detail) listener(detail);
  };
  const onConfigUpdated = (event: Event) => {
    const target = (event as CustomEvent<{ launchPathTarget?: string }>).detail?.launchPathTarget;
    if (!target || target === 'antigravity_cli') {
      if (!isAntigravityCliInstallBusy(latestSnapshot?.phase)) {
        void fetchAntigravityCliInstallStatus(true).catch(() => undefined);
      }
    }
  };

  window.addEventListener(CHANGE_EVENT, onStatus);
  window.addEventListener('config-updated', onConfigUpdated);
  return () => {
    subscriberCount = Math.max(0, subscriberCount - 1);
    window.removeEventListener(CHANGE_EVENT, onStatus);
    window.removeEventListener('config-updated', onConfigUpdated);
    syncPollingLoop();
  };
}

export function formatInstallBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function resolveAntigravityCliInstallError(code: string | null | undefined, t: TFunction): string {
  const normalized = (code ?? '').replace(/^Error:\s*/, '').trim();
  switch (normalized) {
    case '':
      return '';
    case 'ANTIGRAVITY_CLI_INSTALL_BUSY':
      return t('accounts.agyQuota.install.errors.busy');
    case 'ANTIGRAVITY_CLI_PROBE_TIMEOUT':
      return t('accounts.oauth.cliProbeTimeout');
    case 'ANTIGRAVITY_CLI_INSTALL_TIMEOUT':
      return t('accounts.agyQuota.install.errors.timeout');
    case 'ANTIGRAVITY_CLI_MANIFEST_DOWNLOAD_FAILED':
    case 'ANTIGRAVITY_CLI_DOWNLOAD_FAILED':
    case 'ANTIGRAVITY_CLI_HTTP_INIT_FAILED':
    case 'PROXY_INVALID_URL':
      return t('accounts.agyQuota.install.errors.network');
    case 'ANTIGRAVITY_CLI_CHECKSUM_MISMATCH':
      return t('accounts.agyQuota.install.errors.checksum');
    case 'ANTIGRAVITY_CLI_PERMISSION_DENIED':
      return t('accounts.agyQuota.install.errors.permission');
    case 'ANTIGRAVITY_CLI_UNSUPPORTED_PLATFORM':
      return t('accounts.agyQuota.install.errors.unsupportedPlatform');
    case 'ANTIGRAVITY_CLI_ARCHIVE_TOO_LARGE':
      return t('accounts.agyQuota.install.errors.archiveTooLarge');
    case 'ANTIGRAVITY_CLI_ARCHIVE_INVALID':
    case 'ANTIGRAVITY_CLI_ARCHIVE_BINARY_MISSING':
    case 'ANTIGRAVITY_CLI_MANIFEST_INVALID':
    case 'ANTIGRAVITY_CLI_MANIFEST_OUTDATED':
    case 'ANTIGRAVITY_CLI_UNTRUSTED_DOWNLOAD_HOST':
      return t('accounts.agyQuota.install.errors.invalidPackage');
    case 'ANTIGRAVITY_CLI_ACTIVE_PATH_OUTDATED':
      return t('accounts.oauth.unifiedCliOutdated');
    case 'ANTIGRAVITY_CLI_PROBE_FAILED':
    case 'ANTIGRAVITY_CLI_PROBE_INVALID_VERSION':
    case 'ANTIGRAVITY_CLI_VERIFY_OUTDATED':
      return t('accounts.agyQuota.install.errors.verifyFailed');
    default:
      return t('accounts.agyQuota.install.errors.generic', { error: normalized });
  }
}

export function resetAntigravityCliInstallServiceForTests() {
  stopPollingLoop();
  latestSnapshot = null;
  inflightStatus = null;
  inflightForceStatus = null;
  inflightStart = null;
  subscriberCount = 0;
}
