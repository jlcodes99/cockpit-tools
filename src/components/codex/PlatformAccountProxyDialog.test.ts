import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { AntigravityProxyView } from '../../services/antigravityProxyService';
import type { ProxyCatalog } from '../../services/codexProxyCatalogService';

const emptyCatalog: ProxyCatalog = { sources: [] };
const saved = { legacyBound: true } as AntigravityProxyView;
const cleared = { legacyBound: false } as AntigravityProxyView;

type Element = { type: unknown; props: Record<string, any> };

function elements(tree: unknown): Element[] {
  if (Array.isArray(tree)) return tree.flatMap(elements);
  if (!tree || typeof tree !== 'object' || !('props' in tree)) return [];
  const element = tree as Element;
  return [element, ...elements(element.props.children)];
}

function makeDialog(getCatalog: () => Promise<ProxyCatalog>) {
  const calls: string[] = [];
  const harness = loadHookModule(new URL('./PlatformAccountProxyDialog.tsx', import.meta.url), {
    'react-dom': { createPortal: (tree: unknown) => tree },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../ModalErrorMessage': { ModalErrorMessage: 'modal-error' },
    '../SingleSelectDropdown': { SingleSelectDropdown: 'source-select' },
    '../codex/CodexProxyPicker': { CodexProxyPicker: 'proxy-picker' },
    '../codex/CodexProxyResources': { CodexProxyResources: 'proxy-resources' },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../services/codexProxyCatalogService': {
      getProxyCatalog: getCatalog,
      catalogErrorKey: () => 'common.error',
    },
    '../codex/useProxyLatency': { useProxyLatency: () => ({ running: false, cancel() {} }) },
  }, { document: { body: {} } });
  const options = {
    accountId: 'account-1',
    accountName: 'Test account',
    api: {
      get: async () => { calls.push('get'); return saved; },
      clear: async (id: string) => { calls.push(`clear:${id}`); return cleared; },
      bind: async () => assert.fail('No independent exit was chosen'),
    },
    onSaved() {},
    onClose() { calls.push('close'); },
  };
  harness.render(() => harness.exports.PlatformAccountProxyDialog(options));
  return { calls, harness };
}

for (const outcome of ['pending', 'failed'] as const) {
  test(`a ${outcome} proxy catalog still allows clearing an account binding`, async () => {
    const catalog = deferred<ProxyCatalog>();
    const { calls, harness } = makeDialog(() => catalog.promise);
    if (outcome === 'failed') catalog.reject(new Error('catalog unavailable'));
    await settlePromises();
    const radios = elements(harness.flush()).filter((element) => element.props.role === 'radio');
    assert.equal(radios.length, 2);
    assert.equal(radios[0].props.disabled, false);
    radios[0].props.onClick();
    const save = elements(harness.flush()).find((element) =>
      element.type === 'button' && Array.isArray(element.props.children) && element.props.children.includes('common.save'));
    assert.ok(save);
    assert.equal(save.props.disabled, false);
    save.props.onClick();
    await settlePromises();
    assert.deepEqual(calls, ['get', 'clear:account-1', 'close']);
    if (outcome === 'pending') catalog.resolve(emptyCatalog);
    harness.unmount();
  });
}

test('retrying the catalog keeps the loaded binding and the chosen mode', async (t) => {
  const retry = deferred<ProxyCatalog>();
  let reads = 0;
  const { calls, harness } = makeDialog(() => {
    reads += 1;
    return reads === 1 ? Promise.reject(new Error('catalog unavailable')) : retry.promise;
  });
  t.after(harness.unmount);
  await settlePromises();
  const retryButton = elements(harness.flush()).find((element) =>
    element.type === 'button' && element.props.children === 'common.retry');
  assert.ok(retryButton);
  retryButton.props.onClick();
  const follow = elements(harness.flush()).find((element) => element.props.role === 'radio');
  assert.ok(follow);
  follow.props.onClick();
  retry.resolve(emptyCatalog);
  await settlePromises();
  assert.equal(elements(harness.flush()).find((element) => element.props.role === 'radio')?.props['aria-checked'], true);
  assert.equal(reads, 2);
  assert.deepEqual(calls, ['get']);
});
