import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('table captions describe the time actually shown and an unavailable preference never produces a false date', t => {
  const state = {
    timeDisplayMode: 'switch',
    cardTimeModes: new Map<string, string>(),
    setCardTimeMode: (key: string, mode: string) => state.cardTimeModes.set(key, mode),
  };
  const view = loadHookModule(new URL('./AccountLastUsed.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../stores/useUiConfigStore': { useUiConfigStore: (fn: (value: typeof state) => unknown) => fn(state) },
    './SingleSelectDropdown': { SingleSelectDropdown: () => null },
  });
  t.after(view.unmount);
  const row = (lastSwitchedAt?: number, refreshAt?: number) =>
    view.render(() => view.exports.AccountLastUsed({
      table: true, accountId: 'one', createdAt: 50, lastSwitchedAt, refreshAt,
      formatDate: (x: number) => 'date-' + x,
    })).props.children[1].props;
  assert.equal(row().children, 'common.none');
  assert.equal(row(0, 100).triggerLabel, 'accounts.refreshTime\ndate-100');
  assert.equal(row(0, 100).options[1].disabled, true);
  const both = row(120, 150);
  assert.equal(both.triggerLabel, 'accounts.lastSwitchTime\ndate-120');
  both.onChange('refresh');
  assert.equal(row(120, 150).triggerLabel, 'accounts.refreshTime\ndate-150');
  assert.equal(row(120, 0).triggerLabel, 'accounts.lastSwitchTime\ndate-120');
  assert.equal(row(120, 0).options[0].disabled, true);
  assert.equal(state.timeDisplayMode, 'switch');
});
