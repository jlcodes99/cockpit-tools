import assert from 'node:assert/strict';
import test from 'node:test';
import { WakeupTaskGrid } from '../components/workspace/features/WakeupTaskGrid';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { AntigravityWakeupState, ScheduleConfig } from '../services/antigravityWakeupStateService';

const noop = () => {};
const replacement = { id: 'replacement', email: 'replacement@example.invalid', quota: { models: [] } };
const original = { id: 'original', email: 'original@example.invalid', quota: { models: [] } };
const selectedModels = ['gemini-3.8-flash-high', 'previous-model'];
const selectedAccounts = ['ORIGINAL@example.invalid', 'removed@example.invalid'];

function find(node: unknown, predicate: (props: Record<string, unknown>) => boolean): Record<string, any> | undefined {
  if (!isValidElement<{ children?: ReactNode }>(node)) return undefined;
  if (predicate(node.props)) return node.props;
  if (node.type === WakeupTaskGrid) {
    const { items, children } = node.props as unknown as { items: unknown[]; children: (item: unknown) => ReactNode };
    return items.map(item => find(children(item), predicate)).find(Boolean);
  }
  return Children.toArray(node.props.children).map((child) => find(child, predicate)).find(Boolean);
}

test('wakeup rules keep explicit targets across loading, refresh, and an unrelated edit', async () => {
  let accounts: typeof replacement[] = [];
  const schedule = { repeatMode: 'daily', selectedModels, selectedAccounts } as ScheduleConfig;
  let state: AntigravityWakeupState = {
    enabled: false,
    rulesRevision: 0,
    tasks: [{ id: 'example', name: 'Saved task', createdAt: 1, enabled: false, schedule }],
  };
  const writes: AntigravityWakeupState[] = [];
  const t = (key: string) => key;
  const fixture = loadHookModule(new URL('./WakeupTasksPage.tsx', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (command: string) => {
        assert.equal(command, 'fetch_available_models');
        return [{ id: selectedModels[0], displayName: 'Gemini' }];
      },
    },
    '@tauri-apps/plugin-dialog': {},
    '@tauri-apps/plugin-opener': {},
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
    '../components/DiagnosticDialog': { DiagnosticDialog: 'diagnostic-dialog' },
    '../components/antigravity/AntigravityErrorDialog': { AntigravityErrorActions: 'error-actions' },
    '../components/ResponsiveDisclosure': {},
    '../components/DialogSectionNav': {},
    '../components/workspace/features/WakeupTaskGrid': { WakeupTaskGrid },
    '../components/SingleSelectDropdown': {},
    '../components/MultiSelectFilterDropdown': {},
    '../components/ModalErrorMessage': { useModalErrorState: () => ({ clear: noop, report: noop }) },
    '../components/OverviewTabsHeader': {},
    '../hooks/useLocalHistory': { useLocalHistory: () => ({ records: [], refresh: noop, cleared: noop }) },
    '../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../components/codex/useWakeupTaskValidation': { useWakeupTaskValidation: () => ({
      dialog: { current: null }, clear: noop, report: noop, invalid: () => false, message: noop, description: noop,
    }) },
    '../hooks/useAntigravityRuntimeTarget': { useAntigravityRuntimeTarget: () => 'ide' },
    '../stores/useAccountStore': {
      useAccountStore: () => ({ accounts, currentAccountsByTarget: {}, fetchAccounts: noop, fetchCurrentAccount: noop }),
    },
    '../services/accountGroupService': { getAccountGroups: async () => [] },
    '../services/antigravityWakeupStateService': {
      WAKEUP_TASKS_UPDATED: 'wakeup-tasks-updated',
      loadAntigravityWakeupState: async () => state,
      saveAntigravityWakeupState: async (enabled: boolean, tasks: AntigravityWakeupState['tasks']) => {
        state = { enabled, tasks, rulesRevision: state.rulesRevision + 1 };
        writes.push(state);
        return state;
      },
    },
  }, { window: new EventTarget(), localStorage: { getItem: () => null } });

  const settle = async () => {
    await settlePromises();
    fixture.flush();
    await settlePromises();
    return fixture.flush();
  };
  fixture.render(() => fixture.exports.WakeupTasksPage({}));
  await settle();
  accounts = [replacement];
  await settle();
  assert.equal(writes.length, 0, 'a partial account or model list must not save new targets');
  accounts = [replacement, original];
  let page = await settle();
  assert.equal(writes.length, 0, 'restoring an account must not rewrite stored targets');

  find(page, (props) => props.title === 'wakeup.edit')!.onClick();
  page = await settle();
  const selectedModel = find(page, (props) => Array.isArray(props.children) && props.children.includes('wakeup.form.targetNotListed'));
  assert.ok(selectedModel, 'unlisted selections can be seen and explicitly removed');
  find(page, (props) => props.value === 'Saved task' && 'onChange' in props)!.onChange({ target: { value: 'Renamed task' } });
  page = await settle();
  await find(page, (props) => props.children === 'wakeup.form.saveTask')!.onClick();
  await settle();
  assert.equal(writes.length, 1);
  assert.equal(writes[0].tasks[0].name, 'Renamed task');
  assert.deepEqual(Array.from(writes[0].tasks[0].schedule.selectedAccounts), selectedAccounts);
  assert.deepEqual(Array.from(writes[0].tasks[0].schedule.selectedModels), selectedModels);
  fixture.unmount();
});
