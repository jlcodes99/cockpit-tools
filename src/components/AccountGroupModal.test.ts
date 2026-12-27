import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { AccountGroup } from '../services/platformGroupService';

type ElementProps = {
  children?: ReactNode;
  className?: string;
  placeholder?: string;
  title?: string;
  value?: string;
  onClick?: () => void;
  onChange?: (event: { target: { value: string } }) => void;
  onKeyDown?: (event: {
    key: string;
    nativeEvent: { isComposing: boolean; keyCode: number };
    preventDefault: () => void;
    stopPropagation: () => void;
  }) => void;
};

function findProps(element: ReactNode, matches: (type: unknown, props: ElementProps) => boolean): ElementProps | undefined {
  if (!isValidElement<ElementProps>(element)) return undefined;
  if (matches(element.type, element.props)) return element.props;
  for (const child of Children.toArray(element.props.children)) {
    const found = findProps(child, matches);
    if (found) return found;
  }
}

async function mountGroupDialog(mode: 'manage' | 'add' = 'manage') {
  const existing: AccountGroup = { id: 'existing', name: 'Existing', accountIds: [], createdAt: 0 };
  const groups = [existing];
  const writes: string[][] = [];
  const accountIds = ['selected-account'];

  const t = (key: string) => key;
  const h = loadHookModule(new URL('./AccountGroupModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t }) },
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    './SingleSelectDropdown': { SingleSelectDropdown: () => null },
    '../services/platformGroupService': {
      normalizePlatform: (platform: string) => platform,
      getPlatformGroups: async () => [...groups],
      createPlatformGroup: async (platform: string, name: string) => {
        writes.push(['create', platform, name]);
        const group: AccountGroup = { id: 'created', name, accountIds: [], createdAt: 0 };
        groups.push(group);
        return group;
      },
      renamePlatformGroup: async (platform: string, id: string, name: string) => {
        writes.push(['rename', platform, id, name]);
        existing.name = name;
        return existing;
      },
      assignAccountsToPlatformGroup: async (platform: string, id: string, ids: string[]) => {
        writes.push(['assign', platform, id, ...ids]);
        return true;
      },
    },
  });
  h.render(() => mode === 'manage'
    ? h.exports.AccountGroupModal({ isOpen: true, platform: 'cursor', onClose() {}, onGroupsChanged() {} })
    : h.exports.AddToGroupModal({ isOpen: true, platform: 'cursor', accountIds, onClose() {}, onAdded() {} }));
  await settlePromises();

  const find = (matches: Parameters<typeof findProps>[1]) => findProps(h.flush(), matches);
  const renameField = () => find((type, props) => type === 'input' && props.className === 'group-rename-input');
  const nameField = () => renameField() ?? find((type, props) => type === 'input'
    && props.placeholder === (mode === 'manage' ? 'accounts.groups.newPlaceholder' : 'accounts.groups.createAndAdd'));
  return {
    writes,
    nameField,
    renameField,
    startRename() {
      const click = find((_type, props) => props.title === 'accounts.groups.rename')?.onClick;
      assert.ok(click);
      click();
    },
    type(value: string) {
      const change = nameField()?.onChange;
      assert.ok(change);
      change({ target: { value } });
    },
    key(key: 'Enter' | 'Escape', isComposing = false, keyCode = key === 'Enter' ? 13 : 27) {
      const handle = nameField()?.onKeyDown;
      assert.ok(handle);
      let consumed = false;
      const consume = () => { consumed = true; };
      handle({ key, nativeEvent: { isComposing, keyCode }, preventDefault: consume, stopPropagation: consume });
      return consumed;
    },
  };
}

test('confirming an IME candidate does not create a group', async () => {
  const dialog = await mountGroupDialog();
  dialog.type('beijing');
  assert.equal(dialog.key('Enter', true), false);
  assert.equal(dialog.key('Enter', false, 229), false);
  await settlePromises();
  assert.deepEqual(dialog.writes, []);
  assert.equal(dialog.nameField()?.value, 'beijing');

  dialog.type('北京');
  dialog.key('Enter');
  await settlePromises();
  assert.deepEqual(dialog.writes, [['create', 'cursor', '北京']]);
});

test('IME Enter and Escape keep group renaming open until a regular key is pressed', async () => {
  const dialog = await mountGroupDialog();
  dialog.startRename();
  dialog.type('beijing');
  assert.equal(dialog.key('Enter', true), false);
  assert.equal(dialog.key('Enter', false, 229), false);
  await settlePromises();
  assert.deepEqual(dialog.writes, []);
  assert.equal(dialog.key('Escape', true), false);
  assert.equal(dialog.key('Escape', false, 229), false);
  assert.equal(dialog.renameField()?.value, 'beijing');

  dialog.type('北京');
  dialog.key('Enter');
  await settlePromises();
  assert.deepEqual(dialog.writes, [['rename', 'cursor', 'existing', '北京']]);

  dialog.startRename();
  dialog.type('unused');
  assert.equal(dialog.key('Escape'), true);
  assert.equal(dialog.renameField(), undefined);
  assert.deepEqual(dialog.writes, [['rename', 'cursor', 'existing', '北京']]);
});

test('confirming an IME candidate does not create a group or assign the selected accounts', async () => {
  const dialog = await mountGroupDialog('add');
  dialog.type('beijing');
  assert.equal(dialog.key('Enter', true), false);
  assert.equal(dialog.key('Enter', false, 229), false);
  await settlePromises();
  assert.deepEqual(dialog.writes, []);
  assert.equal(dialog.nameField()?.value, 'beijing');

  dialog.type('北京');
  dialog.key('Enter');
  await settlePromises();
  assert.deepEqual(dialog.writes, [
    ['create', 'cursor', '北京'],
    ['assign', 'cursor', 'created', 'selected-account'],
  ]);
});
