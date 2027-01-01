import test from 'node:test';
import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import type { UpdateAction } from '../src/types/updater';
import {
  canInstallUpdateInAppForRuntime,
  debInstallCommand,
  isInAppUpdateSupported,
  linuxUpdateProgress,
} from '../src/utils/linuxUpdateProgress';
import { resolveUpdaterDownloadUrl } from '../src/utils/updaterReleaseNotes';
import { loadHookModule } from './helpers/reactHookHarness';

const version = '1.5.10';
const downloaded = '/home/app/.local/share/cockpit-tools/updates/1.5.10/Cockpit Tools.deb';
const initial: UpdateAction = { version, state: 'downloading', progress: 0, requiresInstall: false };

test('download and authorization cannot advance to installing before the installer signal', () => {
  const complete = linuxUpdateProgress(initial, { version, phase: 'downloaded' });
  assert.equal(complete.state, 'downloading');
  assert.equal(complete.progress, 100);
  const waiting = linuxUpdateProgress(complete, { version, phase: 'auth_required', package_path: downloaded });
  assert.equal(waiting.state, 'authorizing');
  assert.equal(waiting.debPackagePath, downloaded);
  const active = linuxUpdateProgress(waiting, { version, phase: 'installing', package_path: downloaded });
  assert.equal(active.state, 'installing');
  const done = linuxUpdateProgress(active, { version, phase: 'completed' });
  assert.equal(done.state, 'ready');
  assert.equal(done.debPackagePath, undefined);
  assert.equal(linuxUpdateProgress(waiting, { version, phase: 'completed' }).state, 'ready');
});

test('late Linux progress does not revive a failed or completed attempt or overwrite another version', () => {
  for (const state of ['available', 'ready', 'hidden'] as const) {
    const previous = { ...initial, state };
    assert.equal(linuxUpdateProgress(previous, { version, phase: 'auth_required' }), previous);
  }
  assert.equal(linuxUpdateProgress(initial, { version: 'another', phase: 'installing' }), initial);
});

test('manual install command quotes the verified absolute path as one argument', () => {
  assert.equal(debInstallCommand("/home/O'Neil/a $(date) & b.deb"), "sudo apt install '/home/O'\\''Neil/a $(date) & b.deb'");
  for (const path of [undefined, 'relative.deb', '/path/file.rpm', '/bad\nname.deb', '/bad\u0000name.deb']) {
    assert.equal(debInstallCommand(path), undefined);
  }
});

test('authorization can be hidden and shows guidance after 30 seconds without enabling another install', () => {
  let delayed: (() => void) | null = null;
  let ms = 0;
  const harness = loadHookModule(new URL('../src/components/UpdateNotification.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ i18n: { language: 'en' }, t: (key: string) => key }) },
    '../hooks/useEscClose': { useEscClose: () => {} },
    '../utils/updaterReleaseNotes': { prependUpdaterReleaseHighlights: () => '' },
    '../utils/linuxUpdateProgress': { debInstallCommand },
    '@tauri-apps/api/core': {},
    '@tauri-apps/plugin-opener': {},
  }, {
    setTimeout(fn: () => void, timeout: number) { delayed = fn; ms = timeout; return 1; },
    clearTimeout() { delayed = null; },
  });
  const props = {
    updateInfo: { latest_version: version, current_version: '1.5.9', release_notes: '', release_notes_zh: '' },
    actionVersion: version,
    actionState: 'authorizing',
    debPackagePath: downloaded,
    actionError: '',
    onPrimaryAction() { assert.fail('unexpected install'); },
    onClose() {},
    onSkipUpdate() {},
  };
  const render = () => renderToStaticMarkup(harness.render(() => harness.exports.UpdateNotification(props)));
  const waiting = render();
  assert.match(waiting, /update_notification.authorizing/);
  assert.match(waiting, /debAuthorizationHint/);
  assert.match(waiting, /sudo apt install/);
  assert.match(waiting, /update_notification.later/);
  assert.doesNotMatch(waiting, /installing|updateNow|skipThisVersion|retryDownload|cancelDownload/);
  assert.equal(ms, 30_000);
  assert.ok(delayed);
  (delayed as () => void)();
  const prolonged = render();
  assert.match(prolonged, /debAuthorizationDelayed/);
  assert.doesNotMatch(prolonged, /updateNow|installing|retryDownload/);
  props.actionState = 'installing';
  const installing = render();
  assert.equal(delayed, null);
  assert.match(installing, /update_notification.installing/);
  assert.doesNotMatch(installing, /authorizing|debManualInstall|sudo apt/);
  props.actionState = 'available';
  props.actionError = 'Update canceled.';
  const cancelled = render();
  assert.match(cancelled, /Update canceled/);
  assert.match(cancelled, /sudo apt install/);
  assert.doesNotMatch(cancelled, /debAuthorizationHint|debAuthorizationDelayed/);
  props.actionVersion = 'another';
  assert.doesNotMatch(render(), /sudo apt/);
  harness.unmount();
});

test('isInAppUpdateSupported gates out Linux unknown installs while keeping supported platforms enabled', () => {
  assert.equal(isInAppUpdateSupported(null), true);
  assert.equal(isInAppUpdateSupported(undefined), true);
  assert.equal(
    isInAppUpdateSupported({
      platform: 'macos',
      linux_install_kind: 'unknown',
      linux_managed_install_supported: false,
      updater_target: 'darwin-aarch64-app',
      macos_translocated: false,
    }),
    true,
  );
  assert.equal(
    isInAppUpdateSupported({
      platform: 'windows',
      linux_install_kind: 'unknown',
      linux_managed_install_supported: false,
      updater_target: 'windows-x86_64-nsis',
      windows_update_path_safe: false,
    }),
    false,
  );
  assert.equal(
    isInAppUpdateSupported({
      platform: 'windows',
      linux_install_kind: 'unknown',
      linux_managed_install_supported: false,
      updater_target: 'windows-x86_64-nsis',
      windows_update_path_safe: true,
      macos_translocated: false,
    }),
    true,
  );
  assert.equal(
    isInAppUpdateSupported({
      platform: 'linux',
      linux_install_kind: 'deb',
      linux_managed_install_supported: true,
      updater_target: 'linux-x86_64-deb',
      macos_translocated: false,
    }),
    true,
  );
  assert.equal(
    isInAppUpdateSupported({
      platform: 'linux',
      linux_install_kind: 'rpm',
      linux_managed_install_supported: true,
      updater_target: 'linux-x86_64-rpm',
      macos_translocated: false,
    }),
    true,
  );
  assert.equal(
    isInAppUpdateSupported({
      platform: 'linux',
      linux_install_kind: 'appimage',
      linux_managed_install_supported: false,
      updater_target: 'linux-x86_64-appimage',
      macos_translocated: false,
    }),
    true,
  );
  assert.equal(
    isInAppUpdateSupported({
      platform: 'linux',
      linux_install_kind: 'unknown',
      linux_managed_install_supported: false,
      updater_target: null,
      macos_translocated: false,
    }),
    false,
  );
  assert.equal(
    isInAppUpdateSupported({
      platform: 'linux',
      linux_install_kind: 'deb',
      linux_managed_install_supported: false,
      updater_target: null,
      macos_translocated: false,
    }),
    false,
  );
  // Startup / IPC failure fail-closed check: wait for install detection on hosts with manual-only distributions.
  assert.equal(canInstallUpdateInAppForRuntime(null, true), false);
  assert.equal(canInstallUpdateInAppForRuntime(undefined, true), false);
  assert.equal(canInstallUpdateInAppForRuntime(null, false), true);
  assert.equal(
    canInstallUpdateInAppForRuntime(
      {
        platform: 'linux',
        linux_install_kind: 'appimage',
        linux_managed_install_supported: false,
        updater_target: 'linux-x86_64-appimage',
        macos_translocated: false,
      },
      true,
    ),
    true,
  );
  assert.equal(
    canInstallUpdateInAppForRuntime(
      {
        platform: 'linux',
        linux_install_kind: 'unknown',
        linux_managed_install_supported: false,
        updater_target: null,
        macos_translocated: false,
      },
      true,
    ),
    false,
  );
});

test('Windows portable updates always point to the matching ZIP, even when metadata contains an installer', () => {
  const windows = {
    platform: 'windows', linux_install_kind: 'unknown', linux_managed_install_supported: false,
    updater_target: 'windows-x86_64-nsis', windows_update_path_safe: true,
  };
  assert.equal(canInstallUpdateInAppForRuntime({ ...windows, windows_update_path_safe: undefined }, true), false);
  assert.equal(canInstallUpdateInAppForRuntime({ ...windows, updater_target: ' ' }, true), false);
  const raw = { url: 'https://example.invalid/installer.exe' };
  const portable = { ...windows, windows_portable: true };
  assert.equal(canInstallUpdateInAppForRuntime(portable, true), false);
  for (const release of ['1.6.4', 'v1.6.4']) {
    assert.equal(resolveUpdaterDownloadUrl(release, raw, portable.windows_portable),
      'https://github.com/jlcodes99/cockpit-tools/releases/download/v1.6.4/Cockpit.Tools_1.6.4_x64-portable.zip');
  }
  for (const updater_target of ['windows-x86_64-nsis', 'windows-aarch64-nsis', 'windows-x86_64-msi']) {
    const installed = { ...windows, updater_target, windows_portable: false };
    assert.equal(canInstallUpdateInAppForRuntime(installed, true), true);
    assert.equal(resolveUpdaterDownloadUrl('1.6.4', raw, installed.windows_portable), raw.url);
  }
});

test('UpdateNotification renders manual download CTA when manualDownloadOnly is true', () => {
  const harness = loadHookModule(new URL('../src/components/UpdateNotification.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ i18n: { language: 'en' }, t: (key: string) => key }) },
    '../hooks/useEscClose': { useEscClose: () => {} },
    '../utils/updaterReleaseNotes': { prependUpdaterReleaseHighlights: () => '' },
    '../utils/linuxUpdateProgress': { debInstallCommand },
    '@tauri-apps/api/core': {},
    '@tauri-apps/plugin-opener': {},
  });
  const baseProps = {
    updateInfo: {
      latest_version: version,
      current_version: '1.5.9',
      download_url: 'https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.10',
      release_notes: '',
      release_notes_zh: '',
    },
    actionVersion: version,
    actionState: 'available' as const,
    manualDownloadOnly: true,
    checking: false,
    actionError: '',
    onPrimaryAction() { assert.fail('manualDownloadOnly should not trigger in-app update'); },
    onClose() {},
    onSkipUpdate() {},
  };

  const manualOnlyHtml = renderToStaticMarkup(
    harness.render(() => harness.exports.UpdateNotification(baseProps)),
  );
  assert.match(manualOnlyHtml, /update_notification\.action/);
  assert.match(manualOnlyHtml, /update_notification\.skipThisVersion/);
  assert.match(manualOnlyHtml, /common\.cancel/);
  assert.doesNotMatch(manualOnlyHtml, /update_notification\.updateNow|update_notification\.retryDownload/);

  const checkingHtml = renderToStaticMarkup(
    harness.render(() => harness.exports.UpdateNotification({ ...baseProps, checking: true })),
  );
  assert.doesNotMatch(checkingHtml, /update_notification\.action|update_notification\.updateNow/);

  const manualErrorHtml = renderToStaticMarkup(
    harness.render(() => harness.exports.UpdateNotification({ ...baseProps, actionError: 'update_notification.installFailed' })),
  );
  assert.match(manualErrorHtml, /update-status-error/);
  assert.match(manualErrorHtml, /update_notification\.action/);
  assert.doesNotMatch(manualErrorHtml, /update_notification\.retryDownload|update_notification\.updateNow/);

  const standardHtml = renderToStaticMarkup(
    harness.render(() => harness.exports.UpdateNotification({ ...baseProps, manualDownloadOnly: false })),
  );
  assert.match(standardHtml, /update_notification\.updateNow/);
  assert.match(standardHtml, /update_notification\.skipThisVersion/);
  assert.match(standardHtml, /common\.cancel/);

  harness.unmount();
});

test('UpdateNotification keeps ready and error banners strictly mutually exclusive across failure stages', () => {
  const harness = loadHookModule(new URL('../src/components/UpdateNotification.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ i18n: { language: 'en' }, t: (key: string) => key }) },
    '../hooks/useEscClose': { useEscClose: () => {} },
    '../utils/updaterReleaseNotes': { prependUpdaterReleaseHighlights: () => '' },
    '../utils/linuxUpdateProgress': { debInstallCommand },
    '@tauri-apps/api/core': {},
    '@tauri-apps/plugin-opener': {},
  });
  const updateInfo = {
    latest_version: version,
    current_version: '1.5.9',
    download_url: 'https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.10',
    release_notes: '',
    release_notes_zh: '',
  };
  const renderWith = (overrides: Record<string, unknown>) =>
    renderToStaticMarkup(
      harness.render(() =>
        harness.exports.UpdateNotification({
          updateInfo,
          actionVersion: version,
          onClose() {},
          onPrimaryAction() {},
          onSkipUpdate() {},
          ...overrides,
        }),
      ),
    );

  // Install failed after state reset to available: error banner + Retry Download + Download Now, never silentReady/restartNow.
  const installFailedReset = renderWith({
    actionState: 'available',
    requiresInstall: true,
    actionError: 'update_notification.installFailed',
    actionErrorDetails: 'os error 13',
  });
  assert.match(installFailedReset, /update-status-error/);
  assert.match(installFailedReset, /update_notification\.installFailed/);
  assert.match(installFailedReset, /update_notification\.showErrorDetails/);
  assert.match(installFailedReset, /update_notification\.retryDownload/);
  assert.match(installFailedReset, /update_notification\.action/);
  assert.match(installFailedReset, /common\.cancel/);
  assert.doesNotMatch(installFailedReset, /update-status-success|update_notification\.silentReady|update_notification\.restartNow|update_notification\.later/);

  // Defense-in-depth: even if actionState were still ready with requiresInstall=true and actionError, suppress ready banner & Restart CTA.
  const installFailedStaleReady = renderWith({
    actionState: 'ready',
    requiresInstall: true,
    actionError: 'update_notification.installFailed',
    actionErrorDetails: 'os error 13',
  });
  assert.match(installFailedStaleReady, /update-status-error/);
  assert.match(installFailedStaleReady, /update_notification\.retryDownload/);
  assert.match(installFailedStaleReady, /update_notification\.action/);
  assert.match(installFailedStaleReady, /common\.cancel/);
  assert.doesNotMatch(installFailedStaleReady, /update-status-success|update_notification\.silentReady|update_notification\.restartNow|update_notification\.later/);

  // Post-install relaunch failure (requiresInstall=false): error banner ONLY (no dual green banner), footer keeps Later + Restart.
  const relaunchFailed = renderWith({
    actionState: 'ready',
    requiresInstall: false,
    actionError: 'update_notification.restartRequiredAfterInstall',
    actionErrorDetails: 'failed to spawn process',
  });
  assert.match(relaunchFailed, /update-status-error/);
  assert.match(relaunchFailed, /update_notification\.restartRequiredAfterInstall/);
  assert.match(relaunchFailed, /update_notification\.later/);
  assert.match(relaunchFailed, /update_notification\.restartNow/);
  assert.doesNotMatch(relaunchFailed, /update-status-success|update_notification\.silentReady|update_notification\.retryDownload|update_notification\.action/);

  // Normal ready state (no error): green silentReady banner + Later + Skip + Restart unchanged.
  const normalReady = renderWith({
    actionState: 'ready',
    requiresInstall: true,
    actionError: '',
  });
  assert.match(normalReady, /update-status-success/);
  assert.match(normalReady, /update_notification\.silentReady/);
  assert.match(normalReady, /update_notification\.later/);
  assert.match(normalReady, /update_notification\.skipThisVersion/);
  assert.match(normalReady, /update_notification\.restartNow/);
  assert.doesNotMatch(normalReady, /update-status-error|update_notification\.retryDownload/);

  harness.unmount();
});
