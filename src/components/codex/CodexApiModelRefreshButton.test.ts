import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function nodes(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(nodes);
  return value?.props ? [value, ...nodes(value.props.children)] : [];
}

for (const [label, result, expected] of [
  ['success', { modelError: null, priceError: null, workbuddyError: null }, 'refreshComplete'],
  ['WorkBuddy failure', { modelError: null, priceError: null, workbuddyError: 'fetch failed' }, 'refreshModelsFailed'],
  ['combined failure', { modelError: null, priceError: 'fetch failed', workbuddyError: 'fetch failed' }, 'refreshFailed'],
  ['legacy response', { modelError: null, priceError: null }, 'refreshComplete'],
] as const) {
  test(`model refresh reports ${label} without hiding provider failures`, async () => {
    const notices: string[] = [];
    const errors: string[] = [];
    let calls = 0;
    const h = loadHookModule(new URL('./CodexApiModelRefreshButton.tsx', import.meta.url), {
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '../../services/codexLocalAccessService': { refreshCodexModelData: async () => { calls++; return result; } },
    });
    h.render(() => h.exports.CodexApiModelRefreshButton({
      onNotice: (message: string) => notices.push(message),
      onError: (message: string) => errors.push(message),
    }));
    nodes(h.flush()).find(node => node.type === 'button').props.onClick();
    assert.equal(nodes(h.flush()).find(node => node.type === 'button').props.disabled, true);
    await settlePromises();
    assert.equal(calls, 1);
    assert.ok([...notices, ...errors].includes(`codex.apiService.models.${expected}`));
    assert.equal(nodes(h.flush()).find(node => node.type === 'button').props.disabled, false);
    h.unmount();
  });
}
