import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

type ElementProps = Record<string, any>;

function findProps(element: ReactNode, matches: (type: unknown, props: ElementProps) => boolean): ElementProps | undefined {
  if (!isValidElement<ElementProps>(element)) return undefined;
  if (matches(element.type, element.props)) return element.props;
  for (const child of Children.toArray(element.props.children)) {
    const found = findProps(child, matches);
    if (found) return found;
  }
}

function tagEditor(initialTags: string[] = []) {
  const saves: string[][] = [];
  const renames: string[][] = [];
  const h = loadHookModule(new URL('./TagEditModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../utils/globalTagOperations': { globalRenameTag: async (...tags: string[]) => { renames.push(tags); } },
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../hooks/useEnterConfirm': { useEnterConfirm() {} },
    './ModalErrorMessage': { ModalErrorMessage: () => null },
  });
  h.render(() => h.exports.TagEditModal({
    isOpen: true, initialTags, availableTags: ['example'], onClose() {}, onSave(tags: string[]) { saves.push([...tags]); },
  }));

  const textInput = () => findProps(h.flush(), (type, props) => type === 'input' && props.type === 'text')!;
  return {
    renames,
    saves,
    save: () => findProps(h.flush(), (_type, props) => props.children === 'accounts.tagModal.save')!.onClick(),
    textInput,
    startRename() {
      findProps(h.flush(), (_type, props) => props.className === 'tag-suggestion-edit-btn')!.onClick({
        stopPropagation() {},
      });
    },
    type(value: string) {
      textInput().onChange({ target: { value } });
    },
    enter(isComposing: boolean, keyCode: number) {
      let prevented = false;
      textInput().onKeyDown({ key: 'Enter', nativeEvent: { isComposing, keyCode },
        preventDefault() { prevented = true; },
      });
      return prevented;
    },
  };
}

test('confirming an IME candidate does not add an unfinished tag', () => {
  const editor = tagEditor();
  editor.type('beijing');
  assert.equal(editor.enter(true, 13), false);
  assert.equal(editor.enter(false, 229), false);
  assert.equal(editor.textInput().value, 'beijing');
  editor.type('北京');
  assert.equal(editor.enter(false, 13), true);
  assert.equal(editor.textInput().value, '');
});

test('confirming an IME candidate does not rename a tag across accounts', async () => {
  const editor = tagEditor();
  editor.startRename();
  editor.type('beijing');
  assert.equal(editor.enter(true, 13), false);
  assert.equal(editor.enter(false, 229), false);
  assert.deepEqual(editor.renames, []);
  editor.type('北京');
  assert.equal(editor.enter(false, 13), true);
  await settlePromises();
  assert.deepEqual(editor.renames, [['example', '北京']]);
});

test('accounts accept more than ten tags via Enter and direct save', async () => {
  const tags = Array.from({ length: 10 }, (_, index) => `tag${index}`);
  const editor = tagEditor(tags);
  assert.ok(!editor.textInput().disabled);
  editor.type('eleven');
  editor.enter(false, 13);
  editor.type('x'.repeat(21));
  await editor.save();
  assert.deepEqual(editor.saves, []);
  editor.type('twelve');
  await editor.save();
  assert.deepEqual(editor.saves, [[...tags, 'eleven', 'twelve']]);
});
