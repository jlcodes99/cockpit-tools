import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('the close confirmation uses a named dialog and shares its ref between the keyboard handlers', () => {
  let escapeDialog: object | undefined;
  let focusDialog: object | undefined;
  let dismiss: (() => void) | undefined;
  let dismissed = false;
  const h = loadHookModule(new URL('./CloseConfirmDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../hooks/useEscClose': {
      useEscCloseTopmost(open: boolean, onClose: () => void, dialog: object) {
        if (open) {
          escapeDialog = dialog;
          dismiss = onClose;
        }
      },
    },
    '../hooks/useModalFocusTrap': {
      useModalFocusTrap(dialog: object, open: boolean) {
        if (open) focusDialog = dialog;
      },
    },
  });
  const view = h.render(() => h.exports.CloseConfirmDialog({
    trayVisible: true,
    onClose() { dismissed = true; },
  }));
  assert.ok(escapeDialog);
  assert.equal(focusDialog, escapeDialog);
  assert.equal(view.props.children.props.ref, focusDialog);
  assert.ok(dismiss);
  dismiss();
  assert.equal(dismissed, true);

  const markup = renderToStaticMarkup(view);
  assert.match(markup, /role="dialog" aria-modal="true"[^>]* tabIndex="-1"/i);
  const titleId = markup.match(/aria-labelledby="([^"]+)"/)?.[1];
  const descriptionId = markup.match(/aria-describedby="([^"]+)"/)?.[1];
  assert.ok(titleId);
  assert.ok(descriptionId);
  assert.ok(markup.includes(`<h2 id="${titleId}" class="close-dialog-title">closeDialog.title</h2>`));
  assert.ok(markup.includes(`<p id="${descriptionId}" class="close-dialog-desc">closeDialog.description</p>`));
});
