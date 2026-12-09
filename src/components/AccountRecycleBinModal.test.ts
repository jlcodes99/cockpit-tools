import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

type ButtonProps = { children?: ReactNode; onClick(): void; autoFocus?: boolean };

function elements<Props extends { children?: ReactNode }>(node: ReactNode, type: string): ReactElement<Props>[] {
  if (Array.isArray(node)) return node.flatMap((child) => elements<Props>(child, type));
  if (!isValidElement<Props>(node)) return [];
  return node.type === type ? [node] : elements<Props>(node.props.children, type);
}

function buttons(node: ReactNode) {
  return elements<ButtonProps>(node, 'button');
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

test('search combines with plan filtering while export and clear still target the entire bin', async () => {
  const t = (key: string, options?: Record<string, number>) => options ? `${key} ${Object.values(options).join('/')}` : key;
  const errorState = { clear() {}, report() {} };
  const records = [
    { id: 'one', account_id: 'a1', email: 'one@example.test', account_name: 'Studio', plan_type: 'PLUS', deleted_at: 3 },
    { id: 'two', account_id: 'a2', email: 'two@example.test', account_name: 'Studio', plan_type: 'FREE', deleted_at: 2 },
    { id: 'three', account_id: 'a3', email: 'three@example.test', plan_type: null, deleted_at: 1 },
  ];
  let exportedIds: string[] = [];
  let deletedIds: string[] = [];
  const h = loadHookModule(new URL('./AccountRecycleBinModal.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t }) },
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    './ModalErrorMessage': { useModalErrorState: () => errorState },
    '../services/accountRecycleBinService': {
      listRecycledAccounts: async () => records,
      saveRecycledAccounts: async (_platform: string, ids: string[]) => {
        exportedIds = [...ids];
        return true;
      },
      deleteRecycledAccounts: async (_platform: string, ids: string[], empty: boolean) => {
        assert.equal(empty, true);
        deletedIds = [...ids];
      },
    },
  }, { document: { body: {} } });
  h.render(() => h.exports.AccountRecycleBinModal({
    onClose() {}, onRestored: async () => {}, maskAccountText: (value: string) => value,
  }));
  await settlePromises();

  type ControlProps = { children?: ReactNode; onChange(event: { target: { value: string } }): void };
  const change = (type: string, value: string) => {
    const [control] = elements<ControlProps>(h.flush(), type);
    control.props.onChange({ target: { value } });
  };
  const click = (label: string) => {
    const button = buttons(h.flush()).find((item) => Children.toArray(item.props.children).includes(label));
    assert.ok(button);
    button.props.onClick();
  };
  const rows = () => Array.from(elements(h.flush(), 'li'), ({ key }) => key);

  assert.deepEqual(rows(), ['one', 'two', 'three']);
  change('select', 'plan:');
  assert.deepEqual(rows(), ['three']);
  change('select', 'plan:PLUS');
  change('input', '  STUDIO  ');
  assert.deepEqual(rows(), ['one']);
  change('input', 'two@example.test');
  assert.deepEqual(rows(), []);
  assert.ok(elements(h.flush(), 'p').some(({ props }) => props.children === 'accounts.noMatch.title'));
  click('accounts.clearFilter');
  assert.deepEqual(rows(), ['one', 'two', 'three']);
  change('input', 'TWO@EXAMPLE.TEST');
  assert.deepEqual(rows(), ['two']);
  assert.ok(elements(h.flush(), 'span').some(({ props }) => props.children === 'common.recycleBin.matchCount 1/3'));

  click('common.recycleBin.exportAll');
  await settlePromises();
  assert.deepEqual(exportedIds, ['one', 'two', 'three']);
  click('common.recycleBin.emptyBin');
  click('common.recycleBin.emptyBin');
  await settlePromises();
  assert.deepEqual(deletedIds, ['one', 'two', 'three']);
  h.unmount();
});
