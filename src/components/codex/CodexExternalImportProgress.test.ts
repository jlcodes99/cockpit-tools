import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function elements(node: ReactNode): Record<string, unknown>[] {
  return Children.toArray(node).flatMap(child => {
    if (!isValidElement<{ children?: ReactNode }>(child)) return [];
    return [child.props, ...elements(child.props.children)];
  });
}

test('one group read per saved batch, even with replay and a background result', async () => {
  const noop = () => {};
  const h = loadHookModule(new URL('./CodexExternalImportProgress.tsx', import.meta.url), {
    '../../hooks/useProviderAccountsPage': { isExternalImportRunning: (state: string) => state === 'importing' },
    'react-i18next': { useTranslation: () => ({ t: (key: string, options?: { error?: string }) =>
      options?.error ? key + ' ' + options.error : key }) },
    '../../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../../hooks/useClipboardFeedback': {},
    '../ModalErrorMessage': { ModalErrorMessage: noop },
  }, { queueMicrotask });
  let reads = 0;
  const reloadGroups = async () => { if (++reads === 1) throw Error('group file busy'); };
  let progress = {
    status: 'importing', progress: 40, success: 1, failed: 0, total: 12,
    message: 'saving', failures: [], steps: ['receiving', 'parsing', 'importing'],
    providerSyncError: '', syncError: '',
  };
  h.render(() => h.exports.CodexExternalImportProgress({ progress, reloadGroups }));
  const find = (label: string) => elements(h.flush()).find(({ children }) =>
    Children.toArray(children as ReactNode).includes(label));
  const click = (label: string) => {
    const button = find(label);
    assert.ok(button && typeof button.onClick === 'function', label);
    button.onClick();
    h.flush();
  };
  click('codex.batchImport.runInBackground');
  await settlePromises();
  assert.equal(reads, 0);
  progress = { ...progress, status: 'success', success: 12, message: 'saved', steps: [...progress.steps, 'refreshing'] };
  h.flush();
  h.replayEffects();
  await settlePromises();
  assert.equal(reads, 1);
  assert.ok(find('group file busy'));
  click('common.detail');
  assert.ok(find('group file busy'));
  assert.equal(elements(h.flush()).filter(e => e.children === 12).length, 2, 'both total and saved count stay visible');
  click('common.retry');
  await settlePromises();
  assert.equal(reads, 2);
  assert.equal(find('group file busy'), undefined);
  assert.equal(progress.success, 12);
  progress = { ...progress, providerSyncError: 'provider write failed', syncError: 'pool offline' };
  h.flush();
  await settlePromises();
  assert.ok(find('common.shared.externalImport.statusPartial'));
  assert.equal(elements(h.flush()).filter(e => e.message ===
    'provider write failed\ncodex.importApiService.syncFailed pool offline').length, 1);
  assert.equal(elements(h.flush()).filter(e => e.children === 12).length, 2);
  progress = { ...progress, status: 'error', success: 0, failed: 12, providerSyncError: '', syncError: '' };
  h.flush();
  await settlePromises();
  assert.equal(reads, 3, 'nothing saved means there are no new groups to load');
  h.unmount();
});
