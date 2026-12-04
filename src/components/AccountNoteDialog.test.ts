import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('the editable Antigravity OAuth email uses the Google account placeholder in account notes', () => {
  const h = loadHookModule(new URL('./AccountNoteDialog.tsx', import.meta.url), {
    'react-dom': { createPortal: (view: unknown) => view },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../pages/antigravityAccountOverviewModel': { ANTIGRAVITY_ACCOUNT_NOTE_MAX_LENGTH: 500 },
    './ModalErrorMessage': { ModalErrorMessage: () => null },
  }, { document: { body: {} } });

  const view = h.render(() => h.exports.AccountNoteDialog({
    activeAccountNoteEmail: '',
    displayEmail: '',
    activeAccountNoteForm: {
      accountPassword: '',
      twoFactorSecret: '',
      mailUrl: '',
      phoneNumber: '',
      note: '',
    },
    accountNoteReadStatus: 'ready',
    savedMfaRecords: [],
    onEmailChange() {},
  }));
  const markup = renderToStaticMarkup(view);
  assert.match(markup, /<input[^>]*type="email"[^>]*placeholder="accounts\.oauth\.pendingEmailPlaceholder"/);
});
