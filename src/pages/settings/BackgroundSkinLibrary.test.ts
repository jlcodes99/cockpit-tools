import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactElement, type ReactNode } from 'react';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import { DEFAULT_APP_BACKGROUND } from '../../utils/appBackground';

type View = {
  children?: ReactNode;
  className?: string;
  ref: { current: unknown };
  tabIndex?: number;
  onClick(): void;
  'data-quick'?: string;
  'data-quick-menu'?: boolean;
  onSubmit(event: { preventDefault(): void }): void;
  onRename(id: string, name: string): void;
  onDelete(id: string): void;
};

function findIn(node: ReactNode, matches: (element: ReactElement<View>) => boolean): View | undefined {
  if (!isValidElement<View>(node)) return undefined;
  if (matches(node)) return node.props;
  for (const child of Children.toArray(node.props.children)) {
    const found = findIn(child, matches);
    if (found) return found;
  }
}

const withClass = (name: string) => ({ props }: ReactElement<View>) => props.className?.split(' ').includes(name) === true;
const skin = { id: 'skin', name: 'Example', image: new Blob(), settings: DEFAULT_APP_BACKGROUND };

function skinHarness() {
  let focusDialog: object | undefined;
  let escapeDialog: object | undefined;
  let escape: (() => void) | undefined;
  const h = loadHookModule(new URL('./BackgroundSkinLibrary.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../components/AppBackground': { BackgroundSurface: () => null },
    '../../hooks/useEscClose': {
      useEscCloseTopmost(open: boolean, close: () => void, ref: object) {
        escapeDialog = open ? ref : undefined;
        escape = open ? close : undefined;
      },
    },
    '../../hooks/useModalFocusTrap': {
      useModalFocusTrap(ref: object, open: boolean) { focusDialog = open ? ref : undefined; },
    },
  }, {
    document: Object.assign(new EventTarget(), { body: {} }),
    URL: { createObjectURL: () => 'blob:fixture', revokeObjectURL() {} },
  });
  return { h, escape: () => escape?.(), getRefs: () => [focusDialog, escapeDialog] };
}

function libraryFixture() {
  const harness = skinHarness();
  const { h } = harness;
  const actions: string[] = [];
  const view = h.render(() => h.exports.BackgroundSkinLibrary({
    skins: [skin], activeSkinId: skin.id, disabled: false, onAdd() {}, onSelect() {}, onReplace() {},
    onRename(id: string, name: string) { actions.push(`rename:${id}:${name}`); },
    onDelete(id: string) { actions.push(`delete:${id}`); },
  }));
  view.props.ref.current = {
    querySelectorAll: () => [{ dataset: { skinManage: skin.id }, querySelector: () => ({ focus: () => actions.push('manage') }) }],
  };
  findIn(view, withClass('background-preset-upload'))!.ref.current = { focus: () => actions.push('add') };

  const card = findIn(view, (element) => element.type === h.exports.BackgroundSkinCard)!;
  const dialog = () => findIn(h.flush(), withClass('background-skin-dialog'));
  return { ...harness, actions, card, dialog };
}

test('skin dialogs share the focus trap and Escape handler and return focus on dismissal', () => {
  const { h, actions, card, dialog, escape, getRefs } = libraryFixture();
  for (const open of [() => card.onRename(skin.id, skin.name), () => card.onDelete(skin.id)]) {
    open();
    const form = dialog();
    assert.ok(form);
    assert.equal(form.tabIndex, -1);
    const [focusDialog, escapeDialog] = getRefs();
    assert.equal(focusDialog, form.ref);
    assert.equal(escapeDialog, form.ref);
    escape();
    assert.equal(dialog(), undefined);
  }
  assert.deepEqual(actions, ['manage', 'manage']);
  h.unmount();
});

test('renaming keeps focus on the skin while deleting moves it to Add skin', () => {
  const { h, actions, card, dialog } = libraryFixture();
  card.onRename(skin.id, 'New name');
  dialog()!.onSubmit({ preventDefault() {} });
  assert.equal(dialog(), undefined);
  card.onDelete(skin.id);
  dialog()!.onSubmit({ preventDefault() {} });
  assert.equal(dialog(), undefined);
  assert.deepEqual(actions, ['rename:skin:New name', 'manage', 'delete:skin', 'add']);
  h.unmount();
});

test('skin shortcuts act on their own skin and leave deletion in More by default', () => {
  const { h } = skinHarness();
  const actions: string[] = [];
  const view = h.render(() => h.exports.BackgroundSkinCard({
    skin, selected: true, disabled: false, onSelect() { actions.push('select'); },
    onReplace(id: string) { actions.push('replace ' + id); },
    onRename(id: string) { actions.push('rename ' + id); },
    onDelete(id: string) { actions.push('delete ' + id); },
  }));
  for (const id of ['replace', 'rename', 'delete']) {
    const item = findIn(view, element => element.props['data-quick'] === id);
    assert.ok(item);
    assert.equal(Boolean(item['data-quick-menu']), id === 'delete');
    item.onClick();
  }
  assert.deepEqual(actions, ['replace skin', 'rename skin', 'delete skin']);
  h.unmount();
});
