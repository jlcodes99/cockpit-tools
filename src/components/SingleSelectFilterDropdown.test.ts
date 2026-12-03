import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

type Button = {
  type: 'button';
  props: {
    'aria-label'?: string;
    'aria-expanded'?: boolean;
    onClick: () => void;
    ref?: { current: unknown };
  };
};

function buttons(tree: unknown): Button[] {
  if (Array.isArray(tree)) return tree.flatMap(buttons);
  if (!tree || typeof tree !== 'object' || !('props' in tree)) return [];
  const element = tree as { type: unknown; props: { children?: unknown } };
  return element.type === 'button' ? [element as Button] : buttons(element.props.children);
}

for (const onChangeMovesFocus of [false, true]) {
  test(onChangeMovesFocus
    ? 'keeps the focus set by the change callback'
    : 'returns focus to the filter trigger when selecting an option', () => {
    const optionNode = {};
    const otherControl = {};
    const panelRef = { current: { contains: (node: unknown) => node === optionNode } };
    const documentMock = {
      activeElement: optionNode,
      removeEventListener() {},
    };
    const triggerNode = { focus() { documentMock.activeElement = triggerNode; } };
    const calls: string[] = [];
    const harness = loadHookModule(new URL('./SingleSelectFilterDropdown.tsx', import.meta.url), {
      '../hooks/useDropdownPanelPlacement': {
        useDropdownPanelPlacement: () => ({ panelPlacement: 'bottom', panelRef }),
      },
      '../hooks/useEscClose': { useEscCloseTopmost() {} },
    }, {
      document: documentMock,
      window: { setTimeout: () => 1, clearTimeout() {} },
    });

    const render = () => harness.exports.SingleSelectFilterDropdown({
      value: '20',
      options: [{ value: '50', label: '50 / page' }],
      ariaLabel: '20 / page',
      onChange(value: string) {
        calls.push(value);
        if (onChangeMovesFocus) documentMock.activeElement = otherControl;
      },
    });
    const [trigger] = buttons(harness.render(render));
    assert.ok(trigger);
    if (trigger.props.ref) trigger.props.ref.current = triggerNode;
    trigger.props.onClick();
    const [, option] = buttons(harness.flush());
    assert.ok(option);

    option.props.onClick();

    assert.deepEqual(calls, ['50']);
    assert.equal(buttons(harness.flush())[0]?.props['aria-expanded'], false);
    assert.equal(documentMock.activeElement, onChangeMovesFocus ? otherControl : triggerNode);
  });
}
