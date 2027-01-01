import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('both Codex sign-in tabs keep the active reauthorization context', t => {
  const noop = () => {};
  const quickCode = () => null;
  const view = loadHookModule(new URL('./CodexAddAccountDialog.tsx', import.meta.url), {
    './CodexAccountApiKeyForm': {},
    '../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../components/authorization/OAuthCopyButton': {},
    'react-dom': { createPortal: (node: ReactNode) => node },
    '../components/authorization/AuthorizationBrowserButton': {},
    '../components/ModalErrorMessage': {},
    '../components/AuthorizationLinkField': {},
    '../utils/reducedMotion': {},
    '../components/MfaQuickCodeSelect': { MfaQuickCodeSelect: quickCode },
    '../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../hooks/useModalScrollLock': { useModalScrollLock: noop },
    '../services/codexTempLoginService': { CODEX_TEMP_LOGIN_STEPS: [] },
    '../utils/codexProviderPresets': { resolveOllamaLocalPlaceholderKey: () => '' },
    '../utils/codexAccountProxy': { canUseCodexOAuthAccountProxy: () => false },
  }, { document: { body: {} } });
  t.after(view.unmount);
  let tab = 'tempLogin';
  const account = { id: 'target', email: 'target@example.test', two_factor_secret: 'code-fixture' };
  const read = () => {
    const dialog = view.render(() => view.exports.CodexAddAccountDialog({
      showAddModal: true,
      addStatus: 'idle',
      addTab: tab,
      apiBaseUrlInput: '',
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
