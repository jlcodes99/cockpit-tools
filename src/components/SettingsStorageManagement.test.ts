import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { formatStorageSize } from '../utils/storageSize';

type Invoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

function loadSection(file: string, invoke: Invoke) {
  const harness = loadHookModule(new URL(file, import.meta.url), {
    '@tauri-apps/api/core': { invoke },
    'react-i18next': { useTranslation: () => ({
      t: (key: string, vars?: { clients?: string }) => vars?.clients ? `${key} ${vars.clients}` : key,
      i18n: { language: 'en-US' },
    }) },
    './SettingsStorageDialog': { SettingsStorageDialog: 'StorageDialog' },
    './SettingsAcpStorageSection': { SettingsAcpStorageSection: 'AcpSection' },
    './SettingsInstanceCleanupSection': { SettingsInstanceCleanupSection: 'CleanupSection' },
    '../utils/storageSize': { formatStorageSize },
    './ModalErrorMessage': {
      ModalErrorMessage: 'ModalErrorMessage',
      useModalErrorState() {
        const [message, setMessage] = harness.hooks.useState(null);
        const clear = harness.hooks.useCallback(() => setMessage(null), []);
        const report = harness.hooks.useCallback((nextMessage: string) => setMessage(nextMessage), []);
        return { message, scrollKey: 0, clear, report };
      },
    },
  });
  return harness;
}

function elements(node: any): any[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!node?.props) return [];
  return [node, ...elements(node.props.children), ...elements(node.props.actions), ...elements(node.props.notice)];
}

function button(tree: any, label: string) {
  return elements(tree).find((node) => node.type === 'button' && node.props.children === label);
}

test('the main page opens independent storage details, instance cleanup, and ACP cleanup dialogs', async () => {
  const scan = deferred<null>();
  const path = 'C:\\Cockpit\\instances\\codex\\profile';
  const commands: string[] = [];
  const harness = loadSection('./SettingsStorageOverviewSection.tsx', async (command) => {
    commands.push(command);
    if (command === 'refresh_storage_overview') return scan.promise;
    if (command === 'cancel_storage_overview_scan') {
      scan.resolve(null);
      return;
    }
    return {
      rootPath: 'C:\\Cockpit',
      scannedAtMs: 0,
      availableBytes: null,
      estimatedBytes: 1024,
      incomplete: true,
      locations: [{ path, platform: 'codex', incomplete: true,
        sizes: { worktrees: 1024, sessions: 0, runtimes: 0, caches: 0, other: 0 } }],
    };
  });
  let active = true;
  harness.render(() => harness.exports.SettingsStorageOverviewSection({ active }));
  await settlePromises();

  assert.equal(elements(harness.flush()).some((node) => node.type === 'details'), false);
  button(harness.flush(), 'common.detail').props.onClick();
  const dialog = elements(harness.flush()).find((node) => node.type === 'StorageDialog');
  assert.equal(dialog.props.title, 'settings.storageOverview.estimated');
  const location = elements(dialog).find((node) => node.type === 'details');
  assert.ok(elements(location).some((node) => node.type === 'code' && node.props.title === path));
  assert.ok(elements(location).some((node) => node.type === 'dt' && node.props.children === 'settings.storageOverview.worktrees'));
  button(dialog, 'common.cancel').props.onClick();
  await settlePromises();
  assert.ok(button(harness.flush(), 'common.refresh'));
  assert.deepEqual(commands, ['read_cached_storage_overview', 'refresh_storage_overview', 'cancel_storage_overview_scan']);

  dialog.props.onClose();
  button(harness.flush(), 'common.open').props.onClick();
  assert.equal(elements(harness.flush()).find((node) => node.type === 'CleanupSection').props.open, true);

  const acp = elements(harness.flush()).find((node) => node.type === 'AcpSection');
  assert.equal(acp.props.open, false);
  elements(harness.flush()).filter((node) => node.type === 'button' && node.props.children === 'common.open')[1].props.onClick();
  assert.equal(elements(harness.flush()).find((node) => node.type === 'AcpSection').props.open, true);
  active = false;
  assert.equal(elements(harness.flush()).find((node) => node.type === 'CleanupSection').props.open, false);
  harness.unmount();
});

test('cleanup keeps its preview in the dialog and requires confirmation before deleting scanned paths', async () => {
  const first = '/cockpit/instances/codex/.cleanup-first';
  const second = '/cockpit/instances/claude/.cleanup-second';
  const third = '/cockpit/instances/codex/.cleanup-third';
  const scan = deferred<unknown>();
  const pendingDelete = deferred<unknown>();
  const commands: string[] = [];
  let submittedPaths: unknown = null;
  let refreshes = 0;
  const harness = loadSection('./SettingsInstanceCleanupSection.tsx', async (command, args) => {
    commands.push(command);
    if (command === 'scan_orphan_instance_dirs') return scan.promise;
    submittedPaths = args?.paths;
    return pendingDelete.promise;
  });
  let open = false;
  const onClose = () => { open = false; };
  harness.render(() => harness.exports.SettingsInstanceCleanupSection({
    open, onClose, onCleanup: () => { refreshes += 1; },
  }));

  assert.equal(harness.flush(), null);
  open = true;
  button(harness.flush(), 'settings.instanceCleanup.scan').props.onClick();
  assert.equal(button(harness.flush(), 'settings.instanceCleanup.scanning').props.disabled, true);
  scan.resolve({ directories: [
    { path: first, platform: 'codex', bytes: 100 },
    { path: second, platform: 'claude', bytes: null, sizeError: 'permission denied' },
    { path: third, platform: 'codex', bytes: 20 },
  ], skippedClients: ['WorkBuddy'] });
  await settlePromises();

  const groups = elements(harness.flush()).filter((node) => node.props.className === 'storage-cleanup-group');
  assert.ok(elements(harness.flush()).some((node) => node.props.children === 'settings.instanceCleanup.skippedClients WorkBuddy'));
  assert.equal(groups.length, 2);
  assert.deepEqual(elements(groups[0]).filter((node) => node.type === 'code').map((node) => node.props.title), [first, third]);
  button(harness.flush(), 'settings.instanceCleanup.remove').props.onClick();
  button(harness.flush(), 'settings.instanceCleanup.cancel').props.onClick();
  assert.deepEqual(commands, ['scan_orphan_instance_dirs']);

  button(harness.flush(), 'settings.instanceCleanup.remove').props.onClick();
  button(harness.flush(), 'common.close').props.onClick();
  assert.equal(harness.flush(), null);
  open = true;
  assert.equal(button(harness.flush(), 'settings.instanceCleanup.confirmRemove'), undefined);

  button(harness.flush(), 'settings.instanceCleanup.remove').props.onClick();
  const confirm = button(harness.flush(), 'settings.instanceCleanup.confirmRemove');
  confirm.props.onClick();
  confirm.props.onClick();
  assert.equal(button(harness.flush(), 'settings.instanceCleanup.removing').props.disabled, true);
  assert.deepEqual(commands, ['scan_orphan_instance_dirs', 'delete_orphan_instance_dirs']);
  assert.deepEqual(Array.from(submittedPaths as string[]), [first, second, third]);

  pendingDelete.resolve({ deleted: [first], failed: [{ path: second, error: 'file in use' }],
    freeSpaceChangeBytes: 100, skippedClients: ['Claude', 'WorkBuddy'] });
  await settlePromises();
  const dialog = harness.flush();
  assert.ok(elements(dialog).some((node) => node.props.children === 'settings.instanceCleanup.skippedClients Claude, WorkBuddy'));
  assert.match(elements(dialog).find((node) => node.type === 'ModalErrorMessage').props.message, /file in use/);
  assert.ok(button(dialog, 'settings.instanceCleanup.scan'));
  assert.equal(button(dialog, 'settings.instanceCleanup.remove'), undefined);
  assert.equal(refreshes, 1);
  harness.unmount();
});

test('an incomplete scan with no safe candidates offers a rescan without claiming all folders are clean', async () => {
  let skippedClients = ['WorkBuddy'];
  const harness = loadSection('./SettingsInstanceCleanupSection.tsx', async () => ({ directories: [], skippedClients }));
  harness.render(() => harness.exports.SettingsInstanceCleanupSection({ open: true, onClose() {}, onCleanup() {} }));
  const has = (text: string) => elements(harness.flush()).some((node) => node.props.children === text);
  button(harness.flush(), 'settings.instanceCleanup.scan').props.onClick();
  await settlePromises();
  assert.ok(has('settings.instanceCleanup.skippedClients WorkBuddy'));
  assert.equal(has('settings.instanceCleanup.empty'), false);
  assert.equal(button(harness.flush(), 'settings.instanceCleanup.remove'), undefined);

  skippedClients = [];
  button(harness.flush(), 'settings.instanceCleanup.scan').props.onClick();
  await settlePromises();
  assert.equal(has('settings.instanceCleanup.skippedClients WorkBuddy'), false);
  assert.ok(has('settings.instanceCleanup.empty'));
  harness.unmount();
});

test('ACP protection and both cleanup scopes are previewed before submitting a one-use ID', async () => {
  const preview = { id: 'opaque', totalBytes: 6144, runtimeBytes: 3072, recoveryBytes: 1024, activeBytes: 2048, more: false };
  const requests: Record<string, unknown>[] = [];
  let refreshes = 0;
  const harness = loadSection('./SettingsAcpStorageSection.tsx', async (command, args) => {
    if (command === 'scan_acp_storage') return preview;
    assert.equal(command, 'clear_acp_storage');
    requests.push({ ...args });
    return { bytes: 3072, skipped: true };
  });
  harness.render(() => harness.exports.SettingsAcpStorageSection({
    open: true, onClose() {}, onCleanup() { refreshes += 1; },
  }));
  await settlePromises();
  assert.deepEqual(elements(harness.flush()).filter((node) => node.type === 'dd').map((node) => node.props.children),
    ['6 KiB', '2 KiB', '3 KiB', '1 KiB']);
  button(harness.flush(), 'settings.acpStorage.clearAll').props.onClick();
  button(harness.flush(), 'common.cancel').props.onClick();
  assert.equal(requests.length, 0);
  button(harness.flush(), 'settings.acpStorage.clearRuntime').props.onClick();
  const confirm = button(harness.flush(), 'settings.instanceCleanup.confirmRemove');
  confirm.props.onClick();
  confirm.props.onClick();
  await settlePromises();
  assert.deepEqual(requests, [{ previewId: 'opaque', includeRecovery: false }]);
  assert.equal(refreshes, 1);
  assert.ok(elements(harness.flush()).some((node) => node.props.children === 'settings.acpStorage.skipped'));
  assert.equal(button(harness.flush(), 'settings.acpStorage.clearAll'), undefined);

  button(harness.flush(), 'common.refresh').props.onClick();
  await settlePromises();
  button(harness.flush(), 'settings.acpStorage.clearAll').props.onClick();
  button(harness.flush(), 'settings.instanceCleanup.confirmRemove').props.onClick();
  await settlePromises();
  assert.deepEqual(requests[1], { previewId: 'opaque', includeRecovery: true });
  harness.unmount();
});

test('ACP scan can be cancelled and retried and never offers to delete an active session', async () => {
  const pending = deferred<unknown>();
  let attempts = 0;
  const harness = loadSection('./SettingsAcpStorageSection.tsx', async (command) => {
    if (command === 'cancel_acp_storage_scan') {
      pending.reject('ACP_SCAN_CANCELLED');
      return;
    }
    assert.equal(command, 'scan_acp_storage');
    if (++attempts === 1) return pending.promise;
    if (attempts === 2) throw new Error('denied');
    return { id: 'active', totalBytes: 100, activeBytes: 100, runtimeBytes: 0, recoveryBytes: 0, more: false };
  });
  harness.render(() => harness.exports.SettingsAcpStorageSection({ open: true, onClose() {}, onCleanup() {} }));
  button(harness.flush(), 'common.cancel').props.onClick();
  await settlePromises();
  const error = () => elements(harness.flush()).find((node) => node.type === 'ModalErrorMessage').props.message;
  assert.equal(error(), null);
  button(harness.flush(), 'common.refresh').props.onClick();
  await settlePromises();
  assert.match(error(), /denied/);
  button(harness.flush(), 'common.refresh').props.onClick();
  await settlePromises();
  assert.equal(error(), null);
  assert.equal(button(harness.flush(), 'settings.acpStorage.clearRuntime'), undefined);
  assert.equal(button(harness.flush(), 'settings.acpStorage.clearAll'), undefined);
  harness.unmount();
});

test('cleanup during an overview scan queues just one refresh of the disk estimate', async () => {
  const initial = deferred<null>();
  let scans = 0;
  const harness = loadSection('./SettingsStorageOverviewSection.tsx', async (command) => {
    if (command !== 'refresh_storage_overview') return null;
    return ++scans === 1 ? initial.promise : { estimatedBytes: 4096, incomplete: false, locations: [] };
  });
  harness.render(() => harness.exports.SettingsStorageOverviewSection({ active: true }));
  await settlePromises();
  const dialog = elements(harness.flush()).find((node) => node.type === 'AcpSection');
  dialog.props.onCleanup();
  dialog.props.onCleanup();
  assert.equal(scans, 1);
  initial.resolve(null);
  await settlePromises();
  assert.equal(scans, 2);
  assert.ok(elements(harness.flush()).some((node) => node.props.children === '4 KiB'));
  harness.unmount();
});

test('a fresh complete overview is reused and runtime packages are an included breakdown only', async () => {
  const commands: string[] = [];
  const packagePath = 'C:\\Cockpit\\official-codex-runtime\\bundle-previous';
  const harness = loadSection('./SettingsStorageOverviewSection.tsx', async (command) => {
    commands.push(command);
    return {
      rootPath: 'C:\\Cockpit', scannedAtMs: Date.now(), availableBytes: null,
      estimatedBytes: 2048, incomplete: false,
      locations: [], runtimePackages: [{ path: packagePath, bytes: 2048, referenced: false }],
    };
  });
  let active = false;
  harness.render(() => harness.exports.SettingsStorageOverviewSection({ active }));
  await settlePromises();
  assert.deepEqual(commands, []);
  active = true;
  harness.flush();
  await settlePromises();
  assert.deepEqual(commands, ['read_cached_storage_overview']);
  button(harness.flush(), 'common.detail').props.onClick();
  const view = elements(harness.flush());
  assert.ok(view.some(node => node.type === 'code' && node.props.title === packagePath));
  assert.ok(view.some(node => node.props.children === 'settings.storageOverview.unconfirmed'));
  button(harness.flush(), 'common.refresh').props.onClick();
  await settlePromises();
  assert.deepEqual(commands, ['read_cached_storage_overview', 'refresh_storage_overview']);
  harness.unmount();
});

test('the storage bar groups locations without counting package details twice and labels partial scans', async () => {
  const harness = loadSection('./SettingsStorageOverviewSection.tsx', async command => {
    if (command === 'refresh_storage_overview') return null;
    return {
      rootPath: '/app', estimatedBytes: 4096, incomplete: true, scannedAtMs: Date.now(),
      locations: [
        { path: '/app', incomplete: false, sizes: { worktrees: 0, sessions: 1024, runtimes: 2048, caches: 0, other: 0 } },
        { path: '/app/instances/a', incomplete: true, sizes: { worktrees: 0, sessions: 1024, runtimes: 0, caches: 0, other: 0 } },
      ],
      runtimePackages: [{ path: '/app/runtime/example', bytes: 2048, referenced: true }],
    };
  });
  harness.render(() => harness.exports.SettingsStorageOverviewSection({ active: true }));
  await settlePromises();
  const view = elements(harness.flush());
  assert.deepEqual(view.filter(node => node.type === 'span' && node.props['data-kind'])
    .map(node => [node.props['data-kind'], node.props.style.flexGrow]), [['sessions', 0.5], ['runtimes', 0.5]]);
  assert.deepEqual(view.filter(node => node.type === 'dd').map(node => node.props.children), ['≥ 2 KiB', '≥ 2 KiB']);
  assert.ok(view.some(node => node.props.children === 'settings.storageOverview.partial'));
  harness.unmount();
});
