import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

interface CheckboxProps {
  type: string;
  checked: boolean;
  'aria-label'?: string;
  ref?: (input: { indeterminate: boolean }) => void;
}

function findCheckbox(node: unknown): CheckboxProps | undefined {
  if (isValidElement<CheckboxProps>(node) && node.type === 'input' && node.props.type === 'checkbox') {
    return node.props;
  }
  if (!isValidElement<{ children?: ReactNode }>(node)) return;
  for (const child of Children.toArray(node.props.children)) {
    const checkbox = findCheckbox(child);
    if (checkbox) return checkbox;
  }
}

test('the select-all checkbox reflects only the selection within its scope', () => {
  const { exports } = loadHookModule(new URL('./AccountSelectionToolbar.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    './PlatformGroupTabs': {},
    './AccountGroupModal': {},
  });

  const input = { indeterminate: false };
  const cases = [
    { selectedCount: 0, hasSelectedInScope: false, allSelected: false, mixed: false },
    { selectedCount: 2, hasSelectedInScope: true, allSelected: false, mixed: true },
    { selectedCount: 2, hasSelectedInScope: false, allSelected: false, mixed: false },
    { selectedCount: 3, hasSelectedInScope: true, allSelected: true, mixed: false },
    { selectedCount: 1, hasSelectedInScope: true, allSelected: false, disabled: true, mixed: false },
  ];

  for (const { mixed, ...props } of cases) {
    const checkbox = findCheckbox(exports.AccountSelectionToolbar({
      ...props,
      onToggleSelectAll() {},
      onClearSelection() {},
    }));
    assert.ok(checkbox);
    assert.equal(checkbox['aria-label'], 'common.selectPage');
    checkbox.ref?.(input);
    assert.equal(checkbox.checked, props.allSelected);
    assert.equal(input.indeterminate, mixed);
  }

  const acrossPages = findCheckbox(exports.AccountSelectionToolbar({
    ...cases[1],
    filteredCount: 105,
    onToggleSelectAll() {},
    onClearSelection() {},
  }));
  assert.equal(acrossPages?.['aria-label'], 'messages.selectAllFilteredAccounts');
});
