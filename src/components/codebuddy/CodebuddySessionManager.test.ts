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
    '../workspace/features/SessionNavigator': {},
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => null },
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

test('session ID copy waits for the clipboard and offers the full ID on failure', async (t) => {
  const sessionId = 'session-fixture-long-enough-to-be-truncated';
  const otherId = 'session-two';
  const sessions = [sessionId, otherId].map((conversationId, index) => ({
    conversationId, title: `Session ${index + 1}`, cwd: '/project',
    status: 'Completed', locations: [],
  }));
  const writes: { id: string; result: ReturnType<typeof deferred<void>> }[] = [];
  let resetFeedback: () => void = () => assert.fail('expected a timer to reset the success indicator');
  const h = loadHookModule(new URL('./CodebuddySessionManager.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      i18n: { language: 'en' }, t: (key: string) => key,
    }) },
    '../workspace/features/SessionNavigator': {},
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => null },
    '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    '../../services/codebuddySessionService': {
      codebuddyListSessionOverview: async () => ({ sessions, warnings: [] }),
    },
  }, {
    navigator: { clipboard: { writeText(id: string) {
      const result = deferred<void>();
      writes.push({ id, result });
      return result.promise;
    } } },
    window: { setTimeout(callback: () => void) { resetFeedback = callback; return 1; }, clearTimeout() {} },
  });
  t.after(h.unmount);
  h.render(() => h.exports.CodebuddySessionManager({ platform: 'workbuddy' }));
  await settlePromises();

  const tree = () => elements(h.flush());
  const expand = tree().find((node) => node.props.className === 'codex-session-folder__expand');
  assert.ok(expand);
  expand.props.onClick();
  const copyButton = (index: number) => tree().filter((node) =>
    node.props.className?.startsWith('codex-session-row__copy-button'))[index].props;
  const fallback = () => tree().find((node) =>
    node.type === 'input' && node.props.readOnly && node.props.value === sessionId);
  const isCopied = () => copyButton(0).className.includes('is-copied');

  copyButton(0).onClick();
  assert.equal(writes[0].id, sessionId);
  assert.equal(isCopied(), false, 'the checkmark must wait for the write to finish');
  copyButton(1).onClick();
  assert.equal(writes.length, 1, 'another click must not race the pending clipboard write');
  writes[0].result.reject(new Error('clipboard access denied'));
  await settlePromises();
  assert.equal(isCopied(), false);
  const field = fallback();
  assert.ok(field);
  assert.equal(field.props.title, sessionId);
  const select = t.mock.fn();
  field.props.onFocus({ currentTarget: { select } });
  assert.equal(select.mock.callCount(), 1);
  assert.ok(tree().some((node) => node.props.role === 'alert' &&
    node.props.children === 'common.shared.export.copyFailed'));

  copyButton(0).onClick();
  assert.equal(writes[1].id, sessionId);
  writes[1].result.resolve();
  await settlePromises();
  assert.equal(isCopied(), true);
  assert.equal(fallback(), undefined);
  resetFeedback();
  assert.equal(isCopied(), false);
});
