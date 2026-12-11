import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

class RowActionButton {
  closest(selector: string) {
    return selector === 'button' ? this : null;
  }
}

const cases = [
  { name: 'returns focus to the row trigger after choosing an action', actionMovesFocus: false, triggerConnected: true },
  { name: 'keeps the focus chosen by a row action', actionMovesFocus: true, triggerConnected: true },
  { name: 'does not focus a detached row trigger', actionMovesFocus: false, triggerConnected: false },
];

for (const { name, actionMovesFocus, triggerConnected } of cases) {
  test(name, () => {
    const action = new RowActionButton();
    const otherControl = {};
    const document = {
      activeElement: actionMovesFocus ? otherControl : action,
      addEventListener() {},
      removeEventListener() {},
    };
    const trigger = {
      isConnected: triggerConnected,
      focus() { document.activeElement = trigger; },
      getBoundingClientRect: () => ({ top: 60, right: 420, bottom: 100 }),
    };
    const react = { useContext: () => null };
    const harness = loadHookModule(new URL('./ResponsiveDisclosure.tsx', import.meta.url), {
      react,
      'react-dom': { createPortal: (element: unknown) => element },
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '../hooks/useEscClose': { useEscCloseTopmost() {} },
      '../utils/scrollbarContainment': {},
      './AccountOverviewToolbar': {},
    }, {
      document,
      Element: RowActionButton,
      window: { innerWidth: 620, innerHeight: 400, addEventListener() {}, removeEventListener() {} },
    });
    Object.assign(react, harness.hooks);

    const [triggerElement] = harness.render(() => harness.exports.ResponsiveDisclosure({
      variant: 'row',
      children: null,
    })).props.children;
    triggerElement.props.ref.current = trigger;
    triggerElement.props.onClick({ currentTarget: trigger });
    const [, panel] = harness.flush().props.children;
    assert.equal(panel.props['data-open'], true);

    panel.props.onClick({
      target: action,
      currentTarget: { contains: (node: unknown) => node === action },
      stopPropagation() {},
    });

    const [closedTrigger] = harness.flush().props.children;
    assert.equal(closedTrigger.props['aria-expanded'], false);
    const expectedFocus = actionMovesFocus ? otherControl : triggerConnected ? trigger : action;
    assert.equal(document.activeElement, expectedFocus);
  });
}
