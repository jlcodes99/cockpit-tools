import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

interface ElementProps {
  children?: unknown;
  className?: string;
  ref?: { current: unknown };
  'aria-expanded'?: boolean;
  disabled?: boolean;
  onClick?: (event: { currentTarget: object }) => void;
  onBlur?: (event: { currentTarget: { contains: (node: object) => boolean }; relatedTarget: object }) => void;
}

function findElement(tree: unknown, className: string): ReactElement<ElementProps> | undefined {
  if (Array.isArray(tree)) {
    for (const child of tree) {
      const match = findElement(child, className);
      if (match) return match;
    }
  } else if (isValidElement<ElementProps>(tree)) {
    if (tree.props.className?.split(' ').includes(className)) return tree;
    return findElement(tree.props.children, className);
  }
  return undefined;
}

function renderFilter(kind: 'tag' | 'multi', onClear?: () => void) {
  const name = kind === 'tag' ? 'AccountTagFilterDropdown' : 'MultiSelectFilterDropdown';
  const document = Object.assign(new EventTarget(), { activeElement: {} });
  const trigger = { focus() { document.activeElement = trigger; } };
  const otherControl = {};
  let selected = ['one'];
  const clear = () => { selected = []; onClear?.(); };
  const toggle = (value: string) => {
    selected = selected.includes(value) ? selected.filter(item => item !== value) : [...selected, value];
  };
  const harness = loadHookModule(new URL(`./${name}.tsx`, import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../hooks/useDropdownPanelPlacement': {
      useDropdownPanelPlacement: () => ({ panelPlacement: 'bottom' }),
    },
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
  }, { document, window: { setTimeout: () => 1, clearTimeout() {} } });
  const render = () => harness.exports[name](kind === 'tag'
    ? { availableTags: ['one', 'two'], selectedTags: selected, onToggleTag: toggle, onClear: clear }
    : {
      options: [{ label: 'One', value: 'one' }], selectedValues: selected, onToggleValue: toggle,
      allLabel: 'All', filterLabel: 'Plan', clearLabel: 'Clear', emptyLabel: 'Empty', ariaLabel: 'Filter',
      onClear: clear,
    });
  const toggleButton = findElement(harness.render(render), 'tag-filter-btn')!;
  assert.equal(toggleButton.props['aria-expanded'], false);
  toggleButton.props.ref!.current = trigger;
  toggleButton.props.onClick!({ currentTarget: trigger });
  assert.equal(findElement(harness.flush(), 'tag-filter-btn')?.props['aria-expanded'], true);
  return { harness, document, trigger, otherControl };
}

for (const kind of ['tag', 'multi'] as const) {
  test(`${kind} filter keeps focus in the app when clearing and closes when focus leaves`, () => {
    const { harness, document, trigger, otherControl } = renderFilter(kind);
    const clear = findElement(harness.flush(), 'tag-filter-clear')!;
    document.activeElement = clear;
    clear.props.onClick!({ currentTarget: clear });
    assert.equal(document.activeElement, trigger);
    assert.equal(findElement(harness.flush(), 'tag-filter-clear'), undefined);

    const checkbox = {};
    const currentTarget = { contains: (node: object) => node === checkbox };
    harness.flush().props.onBlur({ currentTarget, relatedTarget: checkbox });
    assert.ok(findElement(harness.flush(), 'tag-filter-panel'));
    harness.flush().props.onBlur({ currentTarget, relatedTarget: otherControl });
    assert.equal(findElement(harness.flush(), 'tag-filter-panel'), undefined);
    assert.equal(findElement(harness.flush(), 'tag-filter-btn')?.props['aria-expanded'], false);
  });

  test(`${kind} filter preserves focus moved by the clear callback`, () => {
    const { harness, document, otherControl } = renderFilter(kind, () => {
      document.activeElement = otherControl;
    });
    const clear = findElement(harness.flush(), 'tag-filter-clear')!;
    document.activeElement = clear;
    clear.props.onClick!({ currentTarget: clear });
    assert.equal(document.activeElement, otherControl);
  });
}

test('selecting all tags restores focus before its button becomes disabled', () => {
  const { harness, document, trigger } = renderFilter('tag');
  const select = findElement(harness.flush(), 'tag-filter-action-btn')!;
  assert.equal(select.props.disabled, false);
  document.activeElement = select;
  select.props.onClick!({ currentTarget: select });
  assert.equal(document.activeElement, trigger);
  assert.equal(findElement(harness.flush(), 'tag-filter-action-btn')?.props.disabled, true);
});
