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
    const rtl = !actionMovesFocus;
    const popup = {
      dir: '', style: {} as Record<string, string>, scrollHeight: 210,
      getBoundingClientRect: () => ({ width: 224.5 }),
      querySelector: () => null,
    };
    const trigger = {
      isConnected: triggerConnected,
      focus() { document.activeElement = trigger; },
      getBoundingClientRect: () => rtl ? { top: 60, left: 88, right: 120, bottom: 100 }
        : { top: 300, left: 584, right: 616, bottom: 340 },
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
      getComputedStyle: () => ({ direction: rtl ? 'rtl' : 'ltr' }),
      window: { innerWidth: 620, innerHeight: 400, addEventListener() {}, removeEventListener() {} },
    });
    Object.assign(react, harness.hooks);

    const [triggerElement] = harness.render(() => {
      const view = harness.exports.ResponsiveDisclosure({ variant: 'row', children: null });
      view.props.children[1].props.ref.current = popup;
      return view;
    }).props.children;
    triggerElement.props.ref.current = trigger;
    triggerElement.props.onClick({ currentTarget: trigger });
    const [, panel] = harness.flush().props.children;
    assert.equal(panel.props['data-open'], true);
    assert.equal(popup.dir, rtl ? 'rtl' : 'ltr');
    assert.equal(popup.style.left, rtl ? '88px' : '387.5px');
    assert.equal(popup.style.top, rtl ? '106px' : 'auto');
    assert.equal(popup.style.bottom, rtl ? 'auto' : '106px');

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

test('settings popovers stay open by default and may opt in to closing after an action', () => {
  for (const closeOnAction of [false, true]) {
    const action = new RowActionButton();
    const document = { activeElement: action as unknown, addEventListener() {}, removeEventListener() {} };
    const trigger = { isConnected: true, focus() { document.activeElement = trigger; } };
    const react = { useContext: () => null };
    const harness = loadHookModule(new URL('./ResponsiveDisclosure.tsx', import.meta.url), {
      react,
      'react-dom': {},
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '../hooks/useEscClose': { useEscCloseTopmost() {} },
      '../utils/scrollbarContainment': {},
      './AccountOverviewToolbar': {},
    }, { document, Element: RowActionButton });
    Object.assign(react, harness.hooks);
    const view = harness.render(() => harness.exports.ResponsiveDisclosure({
      variant: 'settings', children: null, ...(closeOnAction ? { closeOnAction } : {}),
    }));
    const [toggle] = view.props.children;
    toggle.props.ref.current = trigger;
    toggle.props.onClick();
    const [, panel] = harness.flush().props.children;
    assert.equal(panel.props['data-open'], true);
    const dispatch = (target: unknown) => panel.props.onClick?.({
      target, currentTarget: { contains: (node: unknown) => node === action }, stopPropagation() {},
    });
    dispatch({});
    assert.equal(harness.flush().props.children[0].props['aria-expanded'], true);
    dispatch(action);
    assert.equal(harness.flush().props.children[0].props['aria-expanded'], !closeOnAction);
    assert.equal(document.activeElement, closeOnAction ? trigger : action);
    harness.unmount();
  }
});
