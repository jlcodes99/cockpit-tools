import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

const quickCode = () => null;
const browserButton = () => null;
const copyButton = () => null;

function loadDialog() {
  const noop = () => {};
  return loadHookModule(new URL('./CodexAddAccountDialog.tsx', import.meta.url), {
    '../components/codex/CodexImportProxyPicker': { CodexImportProxyPicker: () => null },
    './CodexAccountApiKeyForm': {},
    '../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../components/authorization/OAuthCopyButton': { OAuthCopyButton: copyButton },
    'react-dom': { createPortal: (node: ReactNode) => node },
    '../components/authorization/AuthorizationBrowserButton': { AuthorizationBrowserButton: browserButton },
    '../components/ModalErrorMessage': { ModalErrorMessage: () => null },
    '../components/AuthorizationLinkField': {},
    '../utils/reducedMotion': {},
    '../components/MfaQuickCodeSelect': { MfaQuickCodeSelect: quickCode },
    '../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../hooks/useModalScrollLock': { useModalScrollLock: noop },
    '../services/codexTempLoginService': { CODEX_TEMP_LOGIN_STEPS: [] },
    '../utils/codexProviderPresets': { resolveOllamaLocalPlaceholderKey: () => '' },
    '../utils/codexAccountProxy': { canUseCodexOAuthAccountProxy: () => false },
  }, { document: { body: {} } });
}

test('both Codex sign-in tabs keep the active reauthorization context', t => {
  const view = loadDialog();
  t.after(view.unmount);
  let tab = 'tempLogin';
  const account = { id: 'target', email: 'target@example.test', two_factor_secret: 'code-fixture' };
  const read = () => {
    const dialog = view.render(() => view.exports.CodexAddAccountDialog({
      showAddModal: true,
      addStatus: 'idle',
      addTab: tab,
      importProxy: null, apiBaseUrlInput: '',
      apiKeyInput: '',
      oauthUrl: '',
      oauthSelectedBrowser: {},
      oauthCompletingRef: { current: false },
      oauthLoginIdRef: { current: null },
      renderAccountNoteButton: () => null,
      t: (key: string) => key,
      reauthTargetAccount: account,
      reauthTargetEmail: account.email,
      changeCodexSignInTab: (next: string) => { tab = next; },
      openCodexAddModal: () => assert.fail('switching sign-in tabs must not start a new add-account flow'),
    }));
    const tabButtons = new Map<string, () => void>();
    let targetEmail = '';
    let preferredName = '';
    interface NodeProps {
      className?: string;
      children?: ReactNode;
      onClick?: () => void;
      value?: string;
      preferredAccount?: { name: string };
      'aria-label'?: string;
    }
    const walk = (node: ReactNode) => Children.forEach(node, child => {
      if (!isValidElement<NodeProps>(child)) return;
      if (child.props.className?.includes('modal-tab') && child.type === 'button' && child.props.onClick) {
        const [, label] = Children.toArray(child.props.children);
        if (isValidElement<{ children?: ReactNode }>(label) && typeof label.props.children === 'string') {
          tabButtons.set(label.props.children, child.props.onClick);
        }
      }
      if (child.type === 'input' && child.props['aria-label'] === 'codex.oauth.reauthEmailLabel') {
        targetEmail = child.props.value ?? '';
      }
      if (child.type === quickCode) preferredName = child.props.preferredAccount?.name ?? '';
      walk(child.props.children);
    });
    walk(dialog);
    assert.equal(targetEmail, account.email);
    assert.equal(preferredName, account.email);
    return tabButtons;
  };

  read().get('common.shared.addModal.oauth')?.();
  assert.equal(tab, 'oauth');
  read().get('codex.tempLogin.tab')?.();
  assert.equal(tab, 'tempLogin');
  read();
});

test('dismissing a copied browser OAuth link lets it finish and resume with the same login', async t => {
  const view = loadDialog();
  t.after(view.unmount);
  let closed = 0;
  let copied = 0;
  const browserLaunches: unknown[][] = [];
  let copySucceeds = false;
  const loginId: { current: string | null } = { current: 'browser-session' };
  const render = ({ expired = false, visible = true, status = 'idle' } = {}) => view.render(() => view.exports.CodexAddAccountDialog({
    showAddModal: visible,
    addStatus: status,
    addMessage: status === 'success' ? 'OAuth complete' : '',
    addTab: 'oauth',
    importProxy: null, apiBaseUrlInput: '',
    apiKeyInput: '',
    isOauthTimeoutState: expired,
    oauthMethod: 'browser',
    oauthUrl: 'https://example.test/oauth',
    oauthCallbackInput: '',
    oauthSelectedBrowser: {},
    oauthCompletingRef: { current: false },
    oauthLoginIdRef: loginId,
    closeCodexAddModal: () => { closed++; },
    handleCopyOauthUrl: async () => { copied++; return copySucceeds; },
    handleOpenAuthorizationBrowser: async (...args: unknown[]) => { browserLaunches.push(args); },
    t: (key: string) => key,
  }));
  type Control = {
    onClick?: () => void;
    onCopy?: () => void;
    'aria-label'?: string;
    role?: string;
    value?: string;
    children?: ReactNode;
  };
  const find = (node: ReactNode, match: (props: Control, type: unknown) => boolean): Control => {
    let result: Control | undefined;
    const walk = (children: ReactNode) => Children.forEach(children, child => {
      if (result || !isValidElement<Control>(child)) return;
      if (match(child.props, child.type)) result = child.props;
      else walk(child.props.children);
    });
    walk(node);
    assert.ok(result);
    return result;
  };
  const close = (node: ReactNode, label: string) => find(node, props => props['aria-label'] === label).onClick?.();

  find(render(), (_, type) => type === copyButton).onCopy?.();
  await settlePromises();
  close(render(), 'common.close');
  assert.equal(closed, 1);
  copySucceeds = true;
  find(render(), (_, type) => type === copyButton).onCopy?.();
  await settlePromises();
  assert.equal(copied, 2);
  close(render(), 'codex.oauth.runInBackground');
  assert.equal(closed, 1);
  assert.equal(view.flush().props.className, 'codex-oauth-background');
  assert.equal(loginId.current, 'browser-session');
  assert.equal(find(render({ expired: true }), props => props.children === 'codex.oauth.browserMode.sessionInvalid').children,
    'codex.oauth.browserMode.sessionInvalid');
  find(render(), props => props.children === 'common.detail').onClick?.();
  assert.equal(find(view.flush(), props => props['aria-label'] === 'accounts.oauth.linkLabel').value, 'https://example.test/oauth');
  close(render(), 'codex.oauth.runInBackground');
  find(view.flush(), props => props.children === 'common.cancel').onClick?.();
  assert.equal(closed, 2);

  render({ visible: false });
  loginId.current = 'private-browser-session';
  find(render(), (props, type) =>
    type === 'button' && Children.toArray(props.children).includes('common.shared.oauth.incognitoWindow'),
  ).onClick?.();
  await settlePromises();
  assert.deepEqual(browserLaunches, [['oauth', true]]);
  close(render(), 'codex.oauth.runInBackground');
  loginId.current = null;
  assert.equal(find(render({ status: 'success' }), props => props.role === 'status').children, 'OAuth complete');
  render({ visible: false });
  assert.notEqual(render({ status: 'success' }).props.className, 'codex-oauth-background');
});
