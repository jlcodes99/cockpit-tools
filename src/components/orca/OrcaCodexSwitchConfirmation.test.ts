import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement } from 'react';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { OrcaCodexConfirmation } from './OrcaCodexSwitchConfirmation';

function elements(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(elements);
  return value?.props ? [value, ...elements(value.props.children)] : [];
}

function textOf(value: any): string {
  if (value === null || value === undefined || typeof value === 'boolean') return '';
  if (typeof value === 'string' || typeof value === 'number') return String(value);
  if (Array.isArray(value)) return value.map(textOf).join('');
  return value?.props ? textOf(value.props.children) : '';
}

function setup(props: Partial<OrcaCodexConfirmation> & Pick<OrcaCodexConfirmation, 'operation'>) {
  let canceled = 0;
  const confirmed: boolean[] = [];
  let h!: ReturnType<typeof loadHookModule>;
  h = loadHookModule(
    new URL('./OrcaCodexSwitchConfirmation.tsx', import.meta.url),
    {
      'react-dom': { createPortal: (view: unknown) => view },
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '../../hooks/useEscClose': { useEscCloseTopmost() {} },
      '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
      '../ModalErrorMessage': {
        ModalErrorMessage: 'ModalErrorMessage',
        useModalErrorState(initialMessage: string | null = null) {
          const [message, setMessage] = h.hooks.useState(initialMessage);
          const [scrollKey, setScrollKey] = h.hooks.useState(0);
          return {
            message,
            scrollKey,
            report(nextMessage: string) {
              setMessage(nextMessage);
              setScrollKey((prev: number) => prev + 1);
            },
            clear() {
              setMessage(null);
            },
          };
        },
      },
    },
    { document: { body: {} } },
  );

  const mergedProps: OrcaCodexConfirmation = {
    cancel: () => {
      canceled += 1;
    },
    confirm: async (remember) => {
      confirmed.push(remember);
    },
    ...props,
  };
  h.render(() => h.exports.OrcaCodexSwitchConfirmation(mergedProps));
  const tree = () => elements(h.flush());
  return {
    h,
    tree,
    canceled: () => canceled,
    confirmed,
  };
}

test('renders target Codex account with plan badge, config transition card, and non-dismissible backdrop', () => {
  const planBadge = createElement('span', { className: 'tier-badge' }, 'PRO');
  const d = setup({
    operation: 'add',
    accountLabel: 'dev.user@example.com',
    accountPlanBadge: planBadge,
  });

  const overlay = d.tree().find((node) => node.props.className?.includes('orca-modal-overlay'));
  assert.ok(overlay);
  assert.equal(overlay.props.onClick, undefined);

  const accountBar = d.tree().find((node) => node.props.className === 'orca-codex-consent-account');
  assert.ok(accountBar);
  const accountName = d.tree().find((node) => node.props.className === 'orca-codex-consent-account-name');
  assert.equal(accountName?.props.title, 'dev.user@example.com');
  assert.equal(textOf(accountName), 'dev.user@example.com');
  assert.ok(d.tree().some((node) => node.props.className === 'tier-badge' && textOf(node) === 'PRO'));

  const card = d.tree().find((node) => node.props.className === 'orca-codex-consent-card');
  assert.ok(card);
  assert.match(textOf(card), /~\/\.codex\/config\.toml/);
  assert.match(textOf(card), /model_provider/);
  assert.match(textOf(card), /OpenAI/);
  assert.match(textOf(card), /openai/);
  const footerButtons = d.tree().filter((node) => node.type === 'button' && node.props.className?.includes('btn'));
  assert.deepEqual(
    footerButtons.map((btn) => textOf(btn)),
    ['common.cancel', 'orca.codexNative.addAction'],
  );
  d.h.unmount();
});

test('sync confirmation can cancel or remember approval for future syncs', async () => {
  const d = setup({ operation: 'sync' });

  const footerButtons = d.tree().filter((node) => node.type === 'button' && node.props.className?.includes('btn'));
  assert.deepEqual(
    footerButtons.map((btn) => textOf(btn)),
    ['common.cancel', 'orca.codexNative.syncAction'],
  );

  footerButtons[0].props.onClick();
  assert.equal(d.canceled(), 1);

  const checkbox = d.tree().find((node) => node.type === 'input' && node.props.type === 'checkbox');
  assert.ok(checkbox);
  assert.equal(checkbox.props.checked, false);
  checkbox.props.onChange({ target: { checked: true } });
  d.h.flush();

  const form = d.tree().find((node) => node.type === 'form');
  assert.ok(form);
  form.props.onSubmit({ preventDefault() {} });
  await settlePromises();
  assert.deepEqual(d.confirmed, [true]);
  d.h.unmount();
});

test('prevents duplicate submit while busy, surfaces errors in modal, and clears error on retry', async () => {
  let attempt = 0;
  const firstAttempt = deferred<void>();
  const d = setup({
    operation: 'sync',
    confirm: async () => {
      attempt += 1;
      if (attempt === 1) {
        return firstAttempt.promise;
      }
    },
  });

  const form = () => d.tree().find((node) => node.type === 'form');
  form().props.onSubmit({ preventDefault() {} });
  d.h.flush();

  const submitButton = () => d.tree().find((node) => node.type === 'button' && node.props.type === 'submit');
  assert.equal(submitButton().props.disabled, true);
  assert.equal(submitButton().props['aria-busy'], true);

  // Duplicate submit while busy is ignored
  form().props.onSubmit({ preventDefault() {} });
  assert.equal(attempt, 1);

  firstAttempt.reject(new Error('Failed to write config.toml'));
  await settlePromises();
  d.h.flush();

  const errorBanner = () => d.tree().find((node) => node.type === 'ModalErrorMessage');
  assert.equal(errorBanner().props.message, 'Failed to write config.toml');
  assert.equal(submitButton().props.disabled, false);

  // Retry clears old error and completes
  form().props.onSubmit({ preventDefault() {} });
  await settlePromises();
  d.h.flush();
  assert.equal(attempt, 2);
  assert.equal(errorBanner().props.message, null);
  d.h.unmount();
});
