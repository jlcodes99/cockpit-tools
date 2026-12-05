import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { AuthorizationBrowser } from '../../services/authorizationBrowserService';

function elements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...elements(node.props.children)];
}

test('custom browsers validate, persist and select only after Save', async (t) => {
  const path = '/Applications/Portable Browser.app';
  const browser = { id: `custom:${path}`, name: 'Portable Browser' };
  const selected: AuthorizationBrowser[] = [];
  const validations: string[] = [];
  const writes: string[] = [];
  const h = loadHookModule(new URL('./CustomBrowserEditor.tsx', import.meta.url), {
    '@tauri-apps/plugin-dialog': { open: async () => path },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../services/authorizationBrowserService': {
      async validateCustomBrowser(value: string) {
        validations.push(value);
        if (value !== path) throw 'AUTHORIZATION_BROWSER_INVALID_PROGRAM';
        return browser;
      },
    },
    '../../utils/durableUiSettings': {
      CUSTOM_BROWSERS_KEY: 'custom-browsers',
      async hydrateDurableUiSettings() {},
      readDurableUiSetting: () => writes[writes.length - 1] ?? null,
      async saveDurableUiSetting(key: string, value: string) {
        assert.equal(key, 'custom-browsers');
        writes.push(value);
      },
    },
  });
  t.after(h.unmount);
  h.render(() => h.exports.CustomBrowserEditor({
    onSave: (value: AuthorizationBrowser) => selected.push(value),
    onBack() {},
  }));
  const find = (predicate: (node: ReactElement<Record<string, any>>) => boolean) =>
    elements(h.flush()).find(predicate)!;
  const input = () => find(node => node.type === 'input');
  const clickSave = async () => {
    find(node => node.type === 'button' && node.props.children === 'common.save').props.onClick();
    await settlePromises();
  };

  input().props.onChange({ currentTarget: { value: `${path} --bad-argument` } });
  await clickSave();
  assert.equal(input().props['aria-invalid'], true);
  assert.equal(writes.length, 0);

  find(node => node.props['aria-label'] === 'common.shared.authorizationBrowser.chooseProgram').props.onClick();
  await settlePromises();
  assert.equal(input().props.value, path);
  assert.equal(validations.length, 1);
  assert.deepEqual(selected, []);
  await clickSave();
  assert.deepEqual(JSON.parse(writes[0]), [browser]);
  assert.deepEqual(selected, [browser]);
  await clickSave();
  assert.equal(writes.length, 1, 'reopening the same path does not add a duplicate');
});
