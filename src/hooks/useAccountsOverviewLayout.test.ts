import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

for (const platform of ['antigravity', 'codex'] as const) {
  test(`${platform} keeps the newest layout on stale updates and supports retry after a failed write`, async (t) => {
    const key = platform === 'codex' ? 'agtools.codex.accounts.overview_layout_mode'
      : 'agtools.antigravity.accounts_overview_filters.view_mode';
    const encode = (mode: string) => platform === 'codex' ? mode : JSON.stringify(mode);
    let stored = encode('compact');
    let message: { text: string } | null = null;
    const pending: ReturnType<typeof deferred<void>>[] = [];
    const values: string[] = [];
    const hook = loadHookModule(new URL('./useAccountsOverviewLayout.ts', import.meta.url), {
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      './useDurableUiSetting': { useDurableUiSetting: (field: string) => {
        assert.equal(field, key);
        return stored;
      } },
      '../utils/durableUiSettings': { saveDurableUiSetting: (field: string, value: string) => {
        assert.equal(field, key);
        const write = deferred<void>();
        pending.push(write);
        values.push(value);
        return write.promise.then(() => { stored = value; });
      } },
    }, { console: { warn() {} } });
    t.after(hook.unmount);
    hook.render(() => hook.exports.useAccountsOverviewLayout(
      platform, message, (next: typeof message) => { message = next; },
    ));
    assert.equal(hook.flush()[0], 'compact');
    hook.flush()[1]('list');
    assert.equal(hook.flush()[0], 'list');
    hook.flush()[1]('grid');
    pending[0].resolve();
    await settlePromises();
    assert.equal(hook.flush()[0], 'grid');
    pending[1].reject(new Error('ui_preference_revision_conflict'));
    await settlePromises();
    assert.equal(hook.flush()[0], 'grid');
    assert.equal((message as { text: string } | null)?.text, 'accounts.view.saveFailed');
    hook.flush()[1]('grid');
    pending[2].resolve();
    await settlePromises();
    assert.equal(message, null);
    assert.deepEqual(values, ['list', 'grid', 'grid'].map(encode));
    assert.equal(stored, encode('grid'));
    stored = encode('list');
    assert.equal(hook.flush()[0], 'list');
  });
}
