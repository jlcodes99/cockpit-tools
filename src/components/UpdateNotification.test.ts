import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

type ButtonProps = {
  children?: ReactNode;
  className?: string;
  disabled?: boolean;
  onClick: () => void;
};

function findButton(node: ReactNode, className: string): ButtonProps | undefined {
  if (!isValidElement<ButtonProps>(node)) return undefined;
  if (node.type === 'button' && node.props.className === className) return node.props;
  for (const child of Children.toArray(node.props.children)) {
    const button = findButton(child, className);
    if (button) return button;
  }
}

function notification(actionState: 'installing' | 'ready') {
  let closeCount = 0;
  let pressEscape: (() => void) | undefined;
  const icon = () => null;
  const component = loadHookModule(new URL('./UpdateNotification.tsx', import.meta.url), {
    'lucide-react': { X: icon, Download: icon, Sparkles: icon, RefreshCw: icon, Check: icon, XCircle: icon },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '@tauri-apps/api/core': {},
    '@tauri-apps/plugin-opener': {},
    '../hooks/useEscClose': {
      useEscClose(visible: boolean, onClose: () => void) {
        pressEscape = visible ? onClose : undefined;
      },
    },
    '../utils/updaterReleaseNotes': { prependUpdaterReleaseHighlights: () => '' },
  });
  component.render(() => component.exports.UpdateNotification({
    actionState,
    actionVersion: '1.5.11',
    updateInfo: { latest_version: '1.5.11', current_version: '1.5.10' },
    onClose: () => { closeCount++; },
    onRestartUpdate: () => new Promise<void>(() => {}),
  }));

  return {
    button(className: string) {
      const button = findButton(component.flush(), className);
      assert.ok(button);
      return button;
    },
    escape() { pressEscape?.(); },
    closeCount: () => closeCount,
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
});
