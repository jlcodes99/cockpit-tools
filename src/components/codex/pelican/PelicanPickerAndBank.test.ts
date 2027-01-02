import test from 'node:test';
import assert from 'node:assert/strict';
import { isValidElement, type ReactElement } from 'react';
import { deferred, loadHookModule, settlePromises } from '../../../../tests/helpers/reactHookHarness';

function elements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...elements(node.props.children)];
}

const translation = { useTranslation: () => ({ t: (key: string) => key }) };

test('the shared account panel masks identities, displays quota summaries, and toggles only visible search results', ctx => {
  const h = loadHookModule(new URL('./PelicanAccountPicker.tsx', import.meta.url), {
    '../../../services/codexAccountGroupService': { getCodexAccountGroups: async () => [] },
    '../../SingleSelectDropdown': { SingleSelectDropdown: 'filter' },
    'react-i18next': translation, './PelicanAccountSummary': { PelicanAccountSummary: 'summary' },
  });
  ctx.after(h.unmount);
  const accounts = [
    { id: 'a', email: 'same@example.invalid', account_name: 'first-space', tags: ['red'] },
    { id: 'b', email: 'same@example.invalid', account_name: 'second-space', tags: ['blue'] },
    { id: 'c', email: 'other@example.invalid', account_name: 'team', tags: ['blue'] },
  ];
  let masked = true;
  let selected = new Set(['a']);
  h.render(() => h.exports.PelicanAccountPicker({
    accounts, selected, busy: false, mask: (value: string) => masked ? '***' : value, onChange: (next: Set<string>) => { selected = next; },
  }));
  const controls = () => elements(h.flush());
  const search = (value: string) => controls().find(n => n.props.type === 'search')!.props.onChange({ target: { value } });
  const toggle = () => controls().find(n => n.props.type === 'button')!.props.onClick();
  assert.equal(controls().filter(n => n.type === 'summary').length, 3);
  const labels = controls().filter(n => n.props.className === 'pelican-account-identity');
  assert.doesNotMatch(JSON.stringify(labels), /example.invalid|first-space|second-space/);
  assert.doesNotMatch(JSON.stringify(labels), /blue/);
  masked = false;
  search('BLUE');
  assert.equal(controls().filter(n => n.props.type === 'checkbox').length, 2);
  toggle();
  assert.deepEqual([...selected], ['a', 'b', 'c']);
  search('second-space');
  toggle();
  assert.deepEqual([...selected], ['a', 'c']);
  search('missing');
  assert.equal(controls().find(n => n.props.type === 'button')!.props.disabled, true);
  assert.ok(controls().some(n => n.props.children === 'pelicanMonitor.hiddenSelected'));
  controls().find(n => n.props.children === 'accounts.clearFilter')!.props.onClick();
  assert.deepEqual(controls().filter(n => n.props.type === 'checkbox').map(n => n.props.checked), [true, false, true]);
});

test('Dubias checks are local and explicit refresh cannot be overwritten by an old result', async ctx => {
  const stale = deferred<unknown>();
  let checks = 0;
  let downloads = 0;
  let enabled = false;
  let revision = 0;
  const ids = ['model-a', 'model-b'];
  const h = loadHookModule(new URL('./PelicanFingerprintBank.tsx', import.meta.url), {
    'react-i18next': translation, './pelicanUtils': { pelicanError: String },
    '../../../services/codexPelicanService': {
      fingerprintDataStatusPelican(models: string[]) {
        assert.equal(models, ids);
        checks++;
        if (checks === 1) return stale.promise;
        if (checks === 3) return Promise.reject('unavailable');
        return Promise.resolve({ ready: false, supportedModels: [] });
      },
      async fingerprintDataRefreshPelican(force: boolean, models: string[]) {
        assert.equal(force, true);
        assert.equal(models, ids);
        downloads++;
        return { ready: true, calibrated: true, supportedModels: ['model-a'] };
      },
    },
  });
  ctx.after(h.unmount);
  h.render(() => h.exports.usePelicanFingerprintBank(enabled, ids, revision));
  assert.equal(checks, 0);
  enabled = true;
  assert.equal(h.flush().pending, 'check');
  revision++;
  h.flush();
  await settlePromises();
  assert.equal(h.flush().ready, false);
  assert.equal(downloads, 0);
  h.flush().refresh();
  assert.equal(h.flush().ready, false);
  await settlePromises();
  stale.resolve({ ready: false });
  await settlePromises();
  assert.equal(h.flush().ready, true);
  assert.deepEqual(h.flush().status.supportedModels, ['model-a']);
  assert.equal(downloads, 1);
  h.flush().check();
  await settlePromises();
  assert.equal(h.flush().ready, false);
  assert.equal(h.flush().status, null);
  assert.equal(h.flush().error, 'unavailable');
  assert.equal(downloads, 1);
});
