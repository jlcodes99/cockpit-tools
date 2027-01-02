import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

type ButtonProps = {
  children?: ReactNode;
  className?: string;
  disabled?: boolean;
  onClick: () => void | Promise<void>;
};

function textContent(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(textContent).join('');
  if (!isValidElement<{ children?: ReactNode }>(node)) return '';
  return Children.toArray(node.props.children).map(textContent).join('');
}

function findButtons(node: ReactNode): ButtonProps[] {
  if (!isValidElement<ButtonProps>(node)) return [];
  const matches: ButtonProps[] = node.type === 'button' ? [node.props] : [];
  for (const child of Children.toArray(node.props.children)) {
    matches.push(...findButtons(child));
  }
  return matches;
}

function findButton(node: ReactNode, className: string): ButtonProps | undefined {
  return findButtons(node).find((button) => button.className === className);
}

function findButtonByText(node: ReactNode, text: string): ButtonProps | undefined {
  return findButtons(node).find((button) => textContent(button.children).includes(text));
}

type NotificationOptions = {
  actionState: 'available' | 'installing' | 'ready';
  requiresInstall?: boolean;
  manualDownloadOnly?: boolean;
  actionError?: string;
  actionErrorDetails?: string;
  downloadUrl?: string;
  onPrimaryAction?: () => Promise<void> | void;
  onRestartUpdate?: () => Promise<void | false>;
  onSkipUpdate?: () => Promise<void> | void;
};

function notification(optionsOrState: 'installing' | 'ready' | NotificationOptions) {
  const options: NotificationOptions = typeof optionsOrState === 'string'
    ? { actionState: optionsOrState }
    : optionsOrState;
  let closeCount = 0;
  const openedUrls: string[] = [];
  const icon = () => null;
  const component = loadHookModule(new URL('./UpdateNotification.tsx', import.meta.url), {
    'lucide-react': { X: icon, Download: icon, Sparkles: icon, RefreshCw: icon, Check: icon, XCircle: icon },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '@tauri-apps/api/core': {},
    '@tauri-apps/plugin-opener': {
      async openUrl(url: string) {
        openedUrls.push(url);
      },
    },
    '../utils/updaterReleaseNotes': { prependUpdaterReleaseHighlights: () => '' },
  });
  const props = {
    visible: true,
    actionState: options.actionState,
    actionVersion: '1.5.11',
    requiresInstall: options.requiresInstall,
    manualDownloadOnly: options.manualDownloadOnly,
    actionError: options.actionError,
    actionErrorDetails: options.actionErrorDetails,
    updateInfo: {
      latest_version: '1.5.11',
      current_version: '1.5.10',
      download_url: options.downloadUrl ?? 'https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.11',
    },
    onClose: () => { closeCount++; },
    onPrimaryAction: options.onPrimaryAction,
    onRestartUpdate: options.onRestartUpdate ?? (() => new Promise<void>(() => {})),
    onSkipUpdate: options.onSkipUpdate,
  };
  component.render(() => component.exports.UpdateNotification(props));

  return {
    button(className: string) {
      const button = findButton(component.flush(), className);
      assert.ok(button);
      return button;
    },
    buttonByText(text: string) {
      return findButtonByText(component.flush(), text);
    },
    escape() { component.flush()?.props.children.props.onDismiss?.(); },
    setVisible(visible: boolean) { props.visible = visible; return component.flush(); },
    showManualFallback(downloadUrl: string) {
      props.actionState = 'available';
      props.manualDownloadOnly = true;
      props.actionError = 'update_notification.installPathUnavailable';
      props.updateInfo.download_url = downloadUrl;
      component.flush();
    },
    closeCount: () => closeCount,
    openedUrls: () => openedUrls,
    unmount() { component.unmount(); },
  };
}

test('Escape keeps the update dialog open during installation', () => {
  const dialog = notification('installing');
  assert.equal(dialog.button('modal-close').disabled, true);
  dialog.escape();
  assert.equal(dialog.closeCount(), 0);
});

test('Escape closes the ready dialog until the user starts a restart', () => {
  const dialog = notification('ready');
  dialog.escape();
  assert.equal(dialog.closeCount(), 1);

  dialog.button('btn btn-primary').onClick();
  assert.equal(dialog.button('modal-close').disabled, true);
  dialog.escape();
  assert.equal(dialog.closeCount(), 1);
  dialog.unmount();
});

test('manualDownloadOnly opens the release URL and closes without invoking in-app update', async () => {
  let primaryActionCount = 0;
  let skipCount = 0;
  const dialog = notification({
    actionState: 'available',
    manualDownloadOnly: true,
    downloadUrl: 'https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.11',
    onPrimaryAction: () => { primaryActionCount++; },
    onSkipUpdate: () => { skipCount++; },
  });

  assert.equal(dialog.buttonByText('update_notification.updateNow'), undefined);
  assert.equal(dialog.buttonByText('update_notification.retryDownload'), undefined);

  const skipButton = dialog.buttonByText('update_notification.skipThisVersion');
  assert.ok(skipButton);
  await skipButton.onClick();
  assert.equal(skipCount, 1);

  const downloadButton = dialog.buttonByText('update_notification.action');
  assert.ok(downloadButton);
  await downloadButton.onClick();

  assert.deepEqual(dialog.openedUrls(), ['https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.11']);
  assert.equal(dialog.closeCount(), 1);
  assert.equal(primaryActionCount, 0);
  dialog.unmount();
});

test('declined Windows pre-install check unlocks the dialog and offers only the release page', async () => {
  const release = 'https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.11';
  const dialog = notification({
    actionState: 'ready',
    requiresInstall: true,
    downloadUrl: 'https://example.invalid/old-setup.exe',
    onRestartUpdate: async () => false as const,
  });
  await dialog.button('btn btn-primary').onClick();
  dialog.showManualFallback(release);
  assert.equal(dialog.button('modal-close').disabled, false);
  assert.equal(dialog.buttonByText('update_notification.restartNow'), undefined);
  assert.equal(dialog.buttonByText('update_notification.retryDownload'), undefined);
  const download = dialog.buttonByText('update_notification.action');
  assert.ok(download);
  await download.onClick();
  assert.deepEqual(dialog.openedUrls(), [release]);
  assert.equal(dialog.closeCount(), 1);
  dialog.unmount();
});

test('install failure exposes Retry Download and fallback Download Now with Escape enabled', async () => {
  let primaryActionCount = 0;
  const dialog = notification({
    actionState: 'available',
    requiresInstall: true,
    actionError: 'update_notification.installFailed',
    actionErrorDetails: 'os error 13',
    onPrimaryAction: () => { primaryActionCount++; },
  });

  assert.equal(dialog.button('modal-close').disabled, false);
  assert.equal(dialog.buttonByText('update_notification.restartNow'), undefined);
  const retryButton = dialog.buttonByText('update_notification.retryDownload');
  const fallbackButton = dialog.buttonByText('update_notification.action');
  assert.ok(retryButton);
  assert.ok(fallbackButton);

  retryButton.onClick();
  assert.equal(primaryActionCount, 1);

  await fallbackButton.onClick();
  assert.deepEqual(dialog.openedUrls(), ['https://github.com/jlcodes99/cockpit-tools/releases/tag/v1.5.11']);
  assert.equal(dialog.closeCount(), 1);
  dialog.escape();
  assert.equal(dialog.closeCount(), 2);
  dialog.unmount();
});

test('post-install relaunch failure keeps Restart CTA and unlocks Escape if retry rejects', async () => {
  let restartAttempts = 0;
  const dialog = notification({
    actionState: 'ready',
    requiresInstall: false,
    actionError: 'update_notification.restartRequiredAfterInstall',
    onRestartUpdate: async () => {
      restartAttempts++;
      throw new Error('relaunch failed');
    },
  });

  assert.equal(dialog.buttonByText('update_notification.retryDownload'), undefined);
  assert.equal(dialog.buttonByText('update_notification.action'), undefined);
  const restartButton = dialog.buttonByText('update_notification.restartNow');
  assert.ok(restartButton);

  await restartButton.onClick();
  await settlePromises();

  assert.equal(restartAttempts, 1);
  assert.equal(dialog.button('modal-close').disabled, false);
  dialog.escape();
  assert.equal(dialog.closeCount(), 1);
  dialog.unmount();
});

test('a hidden update retains its action state without leaving a keyboard or scroll barrier', () => {
  const dialog = notification('ready');
  assert.equal(dialog.setVisible(false), null);
  dialog.escape();
  assert.equal(dialog.closeCount(), 0);
  dialog.setVisible(true);
  assert.ok(dialog.buttonByText('update_notification.restartNow'));
  dialog.escape();
  assert.equal(dialog.closeCount(), 1);
  dialog.unmount();
});
