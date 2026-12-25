import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { Children, isValidElement } from 'react';
import type { ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

test('opens a named dialog for the dedicated Antigravity service', () => {
  const harness = loadHookModule(new URL('./AntigravityApiServiceDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '@tauri-apps/api/core': { invoke: async () => ({}) },
    '@tauri-apps/plugin-clipboard-manager': { writeText: async () => {} },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
  });
  const markup = renderToStaticMarkup(harness.render(() => harness.exports.AntigravityApiServiceDialog({
    onClose() {},
    onOpenGateway() {},
  })));
  assert.match(markup, /role="dialog" aria-modal="true" aria-labelledby="[^"]+"/);
  assert.match(markup, /antigravity\.apiService\.description/);
  assert.match(markup, /antigravity\.apiService\.openGateway/);
  assert.doesNotMatch(markup, /antigravity\.apiService\.copyKey/);
});

test('copies the dedicated secret without rendering it and confirms revocation first', async () => {
  const actions: string[] = [];
  const copied: string[] = [];
  const fixture = 'fixture-antigravity-key';
  const harness = loadHookModule(new URL('./AntigravityApiServiceDialog.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '@tauri-apps/api/core': {
      invoke: async (command: string, { action }: { action: string }) => {
        assert.equal(command, 'antigravity_api_service');
        actions.push(action);
        return {
          configured: action !== 'revoke',
          requiresLocalhost: false,
          baseUrl: 'http://127.0.0.1:1455/v1',
          apiKey: action === 'revoke' ? null : fixture,
          modelIds: ['antigravity/fixture-model'],
        };
      },
    },
    '@tauri-apps/plugin-clipboard-manager': { writeText: async (value: string) => { copied.push(value); } },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
  });
  harness.render(() => harness.exports.AntigravityApiServiceDialog({ onClose() {}, onOpenGateway() {} }));
  await settlePromises();

  function findClick(node: ReactNode, label: string): (() => void) | undefined {
    if (!isValidElement<{ children?: ReactNode; onClick?: () => void }>(node)) return;
    if (node.type === 'button' && node.props.children === label) return node.props.onClick;
    return Children.toArray(node.props.children)
      .map((child) => findClick(child, label))
      .find(Boolean);
  }

  let view = harness.flush();
  assert.match(renderToStaticMarkup(view), /antigravity\/fixture-model/);
  assert.ok(!renderToStaticMarkup(view).includes(fixture));
  const copy = findClick(view, 'antigravity.apiService.copyKey');
  assert.ok(copy);
  copy();
  await settlePromises();
  assert.deepEqual(copied, [fixture]);

  const revoke = findClick(view, 'antigravity.apiService.revoke');
  assert.ok(revoke);
  revoke();
  assert.deepEqual(actions, ['status']);
  view = harness.flush();
  const confirm = findClick(view, 'antigravity.apiService.confirmRevoke');
  assert.ok(confirm);
  confirm();
  await settlePromises();
  assert.deepEqual(actions, ['status', 'revoke']);
  assert.equal(findClick(harness.flush(), 'antigravity.apiService.copyKey'), undefined);
});
