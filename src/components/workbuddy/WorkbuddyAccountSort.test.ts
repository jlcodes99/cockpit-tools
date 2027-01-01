import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

test('custom mode opens its editor and a failed drag restores the last saved order', async () => {
  const saved = ['A', 'B', 'C'];
  const pending = deferred<void>();
  let active = '0';
  let submitted: string[] = [];
  let message = '';
  const harness = loadHookModule(new URL('./WorkbuddyAccountSort.tsx', import.meta.url), {
    '../../hooks/useEscClose': { useEscClose() {} },
    '../../utils/durableUiSettings': {
      readDurableUiSetting: () => active,
      saveDurableUiSetting: async (_key: string, value: string) => { active = value; },
    },
    '../../utils/userMemory': {
      USER_MEMORY_LISTS: { workbuddyCustomSort: 'workbuddy.accounts.custom_sort' },
      readUserMemoryList: () => saved,
      subscribeUserMemory() {},
      restoreUserMemoryList(key: string, order: string[]) {
        assert.equal(key, 'workbuddy.accounts.custom_sort');
        submitted = order;
        return pending.promise;
      },
    },
    '../SingleSelectFilterDropdown': { SingleSelectFilterDropdown: () => null },
    '../SortableLayoutList': { SortableLayoutList: () => null, SortableLayoutItem: () => null },
    '../ModalErrorMessage': { ModalErrorMessage: () => null },
  });
  const page = {
    sortBy: 'created_at', sortDirection: 'desc', t: (key: string) => key,
    maskAccountText: (text: string) => text,
    setSortBy: (field: string) => { page.sortBy = field; },
    setMessage: ({ text }: { text: string }) => { message = text; },
  };
  const rows = saved.map((id, created_at) => ({ id, email: id, created_at }));
  let state = harness.render(() => harness.exports.useWorkbuddySort(page, rows, 'C'));
  assert.equal(state.dragHandle, undefined);
  state.controls.props.children[0].props.onChange('custom');
  state = harness.flush();
  assert.ok(state.dialog);
  assert.equal(harness.exports.workbuddyDefaultSort(), 'custom');
  state.controls.props.children[0].props.onChange('credits');
  assert.equal(harness.exports.workbuddyDefaultSort(), 'created_at');
  state.controls.props.children[0].props.onChange('custom');
  const dialog = harness.flush().dialog.props.children;
  dialog.props.children[3].props.children[1].props.onClick();
  state = harness.flush();
  assert.equal(state.dialog, false);
  state.dragHandle('C', [rows[0], rows[2]]).props.onDropId('A');
  assert.deepEqual(submitted, ['C', 'B', 'A']);
  assert.equal(harness.flush().accounts[0].id, 'C');
  pending.reject(new Error('write failed'));
  await settlePromises();
  assert.equal(harness.flush().accounts[0].id, 'A');
  assert.match(message, /write failed/);
});

test('when the order succeeds and activation fails, retry only commits the activation', async () => {
  let attempts = 0;
  let saved = ['a','b'];
  let saves = 0;
  const harness = loadHookModule(new URL('./WorkbuddyAccountSort.tsx', import.meta.url), {
    '../../hooks/useEscClose': { useEscClose() {} },
    '../../utils/durableUiSettings': {
      readDurableUiSetting: () => '0',
      async saveDurableUiSetting() { if (++attempts === 1) throw new Error('write timeout'); },
    },
    '../../utils/userMemory': {
      USER_MEMORY_LISTS: { workbuddyCustomSort: 'workbuddy.accounts.custom_sort' },
      readUserMemoryList: () => saved,
      subscribeUserMemory() {},
      async restoreUserMemoryList(_key: string, order: string[]) { saves++; saved = order; },
    },
    '../SingleSelectFilterDropdown': { SingleSelectFilterDropdown: () => null },
    '../SortableLayoutList': { SortableLayoutList: () => null, SortableLayoutItem: () => null },
    '../ModalErrorMessage': { ModalErrorMessage: () => null },
  });
  const page = {
    sortBy: 'created_at', sortDirection: 'desc', t: (key: string) => key,
    maskAccountText: (text: string) => text, setMessage() {},
    setSortBy: (field: string) => { page.sortBy = field; },
  };
  const rows = saved.map((id, created_at) => ({ id, email: id, created_at }));
  let state = harness.render(() => harness.exports.useWorkbuddySort(page, rows, null));
  state.controls.props.children[0].props.onChange('custom');
  state = harness.flush();
  state.dragHandle('a', rows).props.onDropId('b');
  await settlePromises();
  const panel = harness.flush().dialog.props.children;
  assert.match(panel.props.children[2].props.message, /activationFailed/);
  panel.props.children[3].props.children[2].props.onClick();
  await settlePromises();
  assert.equal(attempts, 2);
  assert.equal(saves, 1);
  assert.equal(saved[0], 'b');
  assert.ok(!harness.flush().dialog.props.children.props.children[2].props.message);
});
