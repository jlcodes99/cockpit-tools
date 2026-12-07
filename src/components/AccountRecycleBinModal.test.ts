import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

type ButtonProps = { children?: ReactNode; onClick(): void; autoFocus?: boolean };

function buttons(node: ReactNode): ReactElement<ButtonProps>[] {
  if (Array.isArray(node)) return node.flatMap(buttons);
  if (!isValidElement<ButtonProps>(node)) return [];
  return node.type === 'button' ? [node] : buttons(node.props.children);
}

test('the recycle bin traps focus on opening and focuses Cancel before clearing the bin', async () => {
  let focusRef: object | undefined;
  const t = (key: string) => key;
  const errorState = { clear() {}, report() {} };
  const h = loadHookModule(new URL('./AccountRecycleBinModal.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t }) },
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../hooks/useModalFocusTrap': {
      useModalFocusTrap(ref: object, open: boolean) { if (open) focusRef = ref; },
    },
    './ModalErrorMessage': { useModalErrorState: () => errorState },
    '../services/accountRecycleBinService': {
      listRecycledAccounts: async () => [{ id: 'recycled', email: 'user@example.test', deleted_at: 1 }],
    },
  }, { document: { body: {} } });

  const view = h.render(() => h.exports.AccountRecycleBinModal({
    platform: 'gemini_desktop', onClose() {}, onRestored: async () => {}, maskAccountText: (value: string) => value,
  }));
  const dialog = view.props.children;
  assert.equal(dialog.props.role, 'dialog');
  assert.ok(focusRef);
  assert.equal(focusRef, dialog.props.ref);
  assert.equal(dialog.props.tabIndex, -1);

  await settlePromises();
  const actions = buttons(h.flush());
  const emptyBin = actions.find((button) => Children.toArray(button.props.children).includes('common.recycleBin.emptyBin'));
  assert.ok(emptyBin);
  emptyBin.props.onClick();
  const confirmation = buttons(h.flush());
  const autoFocused = confirmation.filter((button) => button.props.autoFocus);
  assert.equal(autoFocused.length, 1);
  const [cancel] = autoFocused;
  assert.equal(cancel.props.children, 'common.cancel');
  // React only applies autoFocus on mount. Cancel must not reuse a list button.
  assert.ok(actions.every((button) => button.key !== cancel.key));
  let returnedToDialog = false;
  dialog.props.ref.current = { focus() { returnedToDialog = true; } };
  cancel.props.onClick();
  assert.equal(returnedToDialog, true);
  h.unmount();
});

test('opening the recycle bin by pointer gives the dialog a focus return target', () => {
  const h = loadHookModule(new URL('./AccountRecycleBinModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
  });
  const events: string[] = [];
  const button = h.render(() => h.exports.AccountRecycleBinButton({ onOpen: () => events.push('open') }));
  button.props.onClick({ currentTarget: { focus: () => events.push('focus') } });
  assert.deepEqual(events, ['focus', 'open']);
});
