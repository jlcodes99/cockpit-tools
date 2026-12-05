import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function elements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...elements(node.props.children)];
}

test('the account dialog opens the homepage or pasted link in the bound browser on explicit click', async (t) => {
  const BrowserButton = () => null;
  const ModalErrorMessage = () => null;
  const opened: Array<[string | null, string]> = [];
  const h = loadHookModule(new URL('./CodexAccountBrowserDialog.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../../hooks/useCodexBrowserPreference': {
      useCodexBrowserPreference: (_active: boolean, accountId: string) => {
        assert.equal(accountId, 'selected-account');
        return { browser: { id: 'edge', name: 'Microsoft Edge' }, remember: true, select() {}, setRemember() {} };
      },
    },
    '../../services/codexService': {
      async openCodexBrowserLink(id: string | null, link: string) {
        if (link === 'invalid') throw new Error('CODEX_BROWSER_INVALID_LINK');
        opened.push([id, link]);
      },
      codexBrowserErrorKey: () => 'codex.oauth.browser.invalidLink',
    },
    '../ModalErrorMessage': { ModalErrorMessage, useModalErrorState: () => ({ clear() {}, report() {} }) },
    './CodexAuthorizationBrowserButton': { CodexAuthorizationBrowserButton: BrowserButton },
  }, { document: { body: {} } });
  t.after(h.unmount);
  h.render(() => h.exports.CodexAccountBrowserDialog({
    accountId: 'selected-account', accountLabel: 'Selected account', onClose() {},
  }));
  const find = (predicate: (node: ReactElement<Record<string, any>>) => boolean) =>
    elements(h.flush()).find(predicate)!;
  const click = () => find(node => node.type === BrowserButton).props.onOpenAuthorization();

  assert.deepEqual(opened, []);
  click();
  await settlePromises();
  assert.deepEqual(opened, [['edge', 'https://chatgpt.com/']]);
  find(node => node.type === 'input').props.onChange({ currentTarget: { value: ' https://example.com/oauth?state=fixture ' } });
  assert.equal(opened.length, 1);
  click();
  await settlePromises();
  assert.deepEqual(opened[1], ['edge', 'https://example.com/oauth?state=fixture']);
  find(node => node.type === 'input').props.onChange({ currentTarget: { value: 'invalid' } });
  click();
  await settlePromises();
  assert.equal(opened.length, 2);
  assert.equal(find(node => node.type === 'input').props['aria-invalid'], true);
  assert.equal(find(node => node.props.role === 'alert').props.children, 'codex.oauth.browser.invalidLink');
});
