import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

test('local reset history labels a rejected request as using no card', () => {
  const harness = loadHookModule(new URL('./CodexResetHistory.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en-US' } }) },
    '../ModalErrorMessage': { ModalErrorMessage: 'ModalError' },
    '../../hooks/useCodexResetHistory': {
      useCodexResetHistory: () => ({
        entries: [{ id: 'request-1', at: null, kind: 'rejected', reason: 'manual' }],
        cursor: null,
      }),
    },
  });

  harness.render(() => harness.exports.CodexResetHistory({ accountId: 'account', children: null }));
  const [tabs] = harness.flush().props.children;
  const localTab = tabs.props.children.find((tab: { props: { children: string } }) =>
    tab.props.children === 'codex.resetHistory.local',
  );
  localTab.props.onClick();

  const [, panel] = harness.flush().props.children;
  const list = panel.type(panel.props).props.children[3];
  const [event] = list.props.children[0].props.children;
  const [label] = event.props.children;
  assert.equal(label.props.children, 'codex.resetHistory.rejected');
  harness.unmount();
});
