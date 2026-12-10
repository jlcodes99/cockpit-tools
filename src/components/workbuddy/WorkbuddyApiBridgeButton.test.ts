import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function nodes(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(nodes);
  return value?.props ? [value, ...nodes(value.props.children)] : [];
}

function fixture() {
  let request = deferred<any[]>();
  const nextRequest = () => { request = deferred<any[]>(); return request; };
  let calls = 0;
  const Modal = () => null;
  const ErrorMessage = () => null;
  const h = loadHookModule(new URL('./WorkbuddyApiBridgeButton.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../services/workbuddyService': { listWorkbuddyAccounts: () => { calls++; return request.promise; } },
    '../ModalErrorMessage': { ModalErrorMessage: ErrorMessage },
    './WorkbuddyCodexNativeModal': { WorkbuddyCodexNativeModal: Modal },
  });
  const render = (disabled = false) => h.render(() => h.exports.WorkbuddyApiBridgeButton({ disabled }));
  const button = () => nodes(h.flush()).find(node => node.type === 'button');
  const modal = () => nodes(h.flush()).find(node => node.type === Modal);
  const error = () => nodes(h.flush()).find(node => node.type === ErrorMessage)?.props.message;
  return { h, request, nextRequest, render, button, modal, error, calls: () => calls };
}

test('opens the existing full ACP setup with fresh sources and coalesces double clicks', async () => {
  const f = fixture();
  f.render();
  assert.equal(f.calls(), 0);
  const click = f.button().props.onClick;
  click(); click();
  assert.equal(f.calls(), 1);
  assert.equal(f.button().props.disabled, true);
  assert.equal(f.modal(), undefined);
  f.request.resolve([{ id: 'fresh-source' }]);
  await settlePromises();
  assert.deepEqual(f.modal().props.accounts, [{ id: 'fresh-source' }]);
  assert.equal(f.button().props.disabled, false);
  f.modal().props.onClose();
  assert.equal(f.modal(), undefined);
  f.h.unmount();
});

test('an empty source list still allows existing profiles to be revoked', async () => {
  const f = fixture();
  f.render(); f.button().props.onClick();
  f.request.resolve([]); await settlePromises();
  assert.deepEqual(f.modal().props.accounts, []);
  f.h.unmount();
});

test('failed source reads show an error and never open stale sources', async () => {
  const f = fixture();
  f.render(); f.button().props.onClick();
  f.request.reject(new Error('read failed')); await settlePromises();
  assert.match(f.error(), /read failed/);
  assert.equal(f.modal(), undefined);
  assert.equal(f.button().props.disabled, false);
  const retry = f.nextRequest();
  f.button().props.onClick();
  assert.equal(f.error(), null);
  retry.resolve([{ id: 'recovered-source' }]);
  await settlePromises();
  assert.equal(f.calls(), 2);
  assert.deepEqual(f.modal().props.accounts, [{ id: 'recovered-source' }]);
  f.h.unmount();
});

test('a disabled service entry does not load sources', () => {
  const f = fixture();
  f.render(true); f.button().props.onClick();
  assert.equal(f.calls(), 0);
  f.h.unmount();
});

test('a source read resolving after unmount does not open a dialog', async () => {
  const f = fixture();
  f.render(); f.button().props.onClick(); f.h.unmount();
  f.request.resolve([{ id: 'late' }]); await settlePromises();
  assert.equal(f.modal(), undefined);
});
