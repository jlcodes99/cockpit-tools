import test from 'node:test';
import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import type { UpdateAction } from '../src/types/updater';
import { debInstallCommand, linuxUpdateProgress } from '../src/utils/linuxUpdateProgress';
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
