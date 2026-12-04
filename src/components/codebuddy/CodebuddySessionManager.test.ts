import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactElement } from 'react';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { CodebuddySessionOverview } from '../../services/codebuddySessionService';

function elements(node: unknown): ReactElement<Record<string, any>>[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  if (!isValidElement<Record<string, any>>(node)) return [];
  return [node, ...elements(node.props.children)];
}

test('session search stays editable during a lookup and ignores superseded results', async (t) => {
  const requests: { keyword?: string; status?: string; result: ReturnType<typeof deferred<CodebuddySessionOverview>> }[] = [];
  const Dropdown = () => null;
  let debounce: () => void = () => assert.fail('expected a pending search');
  const h = loadHookModule(new URL('./CodebuddySessionManager.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      i18n: { language: 'en' },
      t: (key: string, options?: { error?: string }) => options?.error ?? key,
    }) },
    '../SingleSelectDropdown': { SingleSelectDropdown: Dropdown },
    '../../services/codebuddySessionService': {
      codebuddyListSessionOverview(_: string, query: { keyword?: string; status?: string }) {
        const result = deferred<CodebuddySessionOverview>();
        requests.push({ ...query, result });
        return result.promise;
      },
    },
  }, { setTimeout: (callback: () => void) => { debounce = callback; return 1; }, clearTimeout() {} });
  t.after(h.unmount);
  h.render(() => h.exports.CodebuddySessionManager({ platform: 'cn' }));
  function control(type: unknown, className?: string) {
    const node = elements(h.flush()).find((item) =>
      item.type === type && (!className || item.props.className?.includes(className)));
    assert.ok(node);
    return node.props;
  }
  requests[0].result.resolve({ sessions: [], warnings: [] });
  await settlePromises();
  control('input').onChange({ target: { value: 'design' } });
  debounce();
  assert.ok(!control('input').disabled);
  assert.equal(requests[1].keyword, 'design');
  const clear = control('button', 'search-button');
  assert.ok(!clear.disabled);
  clear.onClick();
  const filter = control(Dropdown);
  assert.ok(!filter.disabled);
  filter.onChange('Completed');
  assert.equal(control('input').value, '');
  const latest = requests[requests.length - 1];
  assert.equal(latest.keyword, undefined);
  assert.equal(latest.status, 'Completed');

  latest.result.resolve({ sessions: [], warnings: ['latest'] });
  await settlePromises();
  requests[1].result.reject(new Error('stale error'));
  await settlePromises();
  assert.ok(!control('button', 'action-button').disabled);
  assert.ok(elements(h.flush()).some((item) => item.props.message === 'latest'));
});
