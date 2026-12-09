import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { AuthorizationBrowser } from '../../services/authorizationBrowserService';
import * as scrollbarContainment from '../../utils/scrollbarContainment';

function elements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...elements(node.props.children)];
}

test('the Browser menu loads on demand, takes Escape first, and does not open authorization on selection', async (t) => {
  let pending = deferred<AuthorizationBrowser[]>();
  const chrome = { id: 'chrome', name: 'Google Chrome' };
  let browser: AuthorizationBrowser | null = null;
  let loads = 0;
  let authorizations = 0;
  let focused = 0;
  let escape: (() => void) | undefined;
  class MenuNode {
    constructor(readonly parentNode: MenuNode | null = null) {}
    contains(target: MenuNode) { return target === this; }
    querySelector() { return null; }
  }
  const panelNode = new MenuNode();
  const buttonNode = Object.assign(new MenuNode(), {
    parentElement: null,
    getBoundingClientRect: () => ({ left: 405, width: 42, top: 452, bottom: 494 }),
    focus: () => { focused++; },
  });
  const window = Object.assign(new EventTarget(), {
    innerWidth: 480, innerHeight: 600, getComputedStyle: () => ({ zIndex: '10000' }),
    setTimeout, clearTimeout,
  });
  const document = Object.assign(new EventTarget(), { body: {} });
  const translate = (key: string) => key;
  const CustomBrowserEditor = () => null;
  const h = loadHookModule(new URL('./AuthorizationBrowserButton.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t: translate }) },
    '../../hooks/useEscClose': { useEscCloseTopmost(open: boolean, close: () => void) { escape = open ? close : undefined; } },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => null },
    '../../utils/durableUiSettings': { CUSTOM_BROWSERS_KEY: 'custom-browsers' },
    '../../utils/scrollbarContainment': scrollbarContainment,
    './CustomBrowserEditor': {
      CustomBrowserEditor: CustomBrowserEditor,
      parseCustomBrowsers: () => [],
    },
    '../../services/authorizationBrowserService': {
      listAuthorizationBrowsers() { loads++; return pending.promise; },
    },
  }, { window, document, Node: MenuNode });
  t.after(h.unmount);
  const render = () => {
    const view = h.exports.AuthorizationBrowserButton({
      label: 'Open', busy: false, browser, remember: false,
      onSelect: (next: AuthorizationBrowser | null) => { browser = next; },
      onRemember() {}, onOpenAuthorization() { authorizations++; },
    });
    const nodes = elements(view);
    nodes.find((node) => node.props['aria-haspopup'] === 'dialog')!.props.ref.current = buttonNode;
    const panel = nodes.find((node) => node.props.role === 'dialog');
    if (panel) panel.props.ref.current = panelNode;
    return view;
  };
  h.render(render);
  const find = (match: (node: ReactElement<Record<string, any>>) => boolean) => elements(h.flush()).find(match);
  const arrow = () => find((node) => node.props['aria-haspopup'] === 'dialog')!.props;
  const menu = () => find((node) => node.props.role === 'dialog');
  assert.equal(loads, 0);
  assert.equal(arrow()['aria-expanded'], false);

  arrow().onClick();
  assert.ok(menu());
  assert.equal(loads, 1);
  assert.ok(menu()!.props.style.bottom > 0, 'the narrow viewport places the menu above the button');
  pending.resolve([chrome]);
  await settlePromises();
  const radios = elements(menu()).filter((node) => node.props.type === 'radio');
  assert.equal(radios.length, 2);
  radios[1].props.onChange();
  assert.equal(browser, chrome);
  assert.equal(authorizations, 0);

  assert.ok(escape);
  escape();
  assert.equal(menu(), undefined);
  assert.equal(focused, 1);
  find((node) => typeof node.props.className === 'string' && node.props.className.includes('authorization-browser-submit'))!.props.onClick();
  assert.equal(authorizations, 1);

  pending = deferred<AuthorizationBrowser[]>();
  arrow().onClick();
  h.flush();
  pending.reject('AUTHORIZATION_BROWSER_LIST_FAILED');
  await settlePromises();
  const menuNodes = elements(menu());
  assert.equal(menuNodes.find((node) => node.props.role === 'alert')?.props.children,
    'common.shared.authorizationBrowser.loadFailed');
  assert.equal(menuNodes.filter((node) => node.props.type === 'radio').length, 1);
  assert.equal(authorizations, 1);
  find(node => node.props.children?.includes?.('common.shared.authorizationBrowser.custom'))!.props.onClick();
  const custom = { id: 'custom:/Applications/Portable.app', name: 'Portable' };
  const editor = find(node => node.type === CustomBrowserEditor);
  assert.ok(editor);
  editor.props.onSave(custom);
  assert.equal(browser, custom);
  assert.equal(authorizations, 1, 'saving a custom path only selects it');

  function press(target: MenuNode) {
    const event = new Event('pointerdown');
    Object.defineProperty(event, 'target', { value: target });
    document.dispatchEvent(event);
  }
  const scrollbarSlot = new MenuNode();
  scrollbarContainment.registerScrollbarOwner(scrollbarSlot as unknown as Node, panelNode as unknown as Node);
  press(new MenuNode(scrollbarSlot));
  assert.ok(menu(), 'pressing the detached scrollbar handle keeps its menu open');
  press(new MenuNode());
  assert.equal(menu(), undefined, 'a real outside press still dismisses the menu');
});
