import test from 'node:test';
import assert from 'node:assert/strict';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function rows(node: any): string[] {
  if (Array.isArray(node)) return node.flatMap(rows);
  if (!node?.props) return [];
  if (node.props.className?.startsWith('checkin-account-row ')) return [node.props.className];
  return rows(node.props.children);
}

test('a confirmed Trae background claim updates an open dialog even when an earlier read finishes late', async () => {
  const handlers = new Map<string, (event: unknown) => void>();
  const outstanding = deferred<unknown>();
  const config = { enabled: true, startTime: '06:00', endTime: '12:00' };
  const h = loadHookModule(new URL('./TraeCheckinModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '@tauri-apps/api/event': {
      listen: async (name: string, handler: (event: unknown) => void) => {
        handlers.set(name, handler);
        return () => handlers.delete(name);
      },
    },
    '../../types/trae': { getTraeAccountDisplayLabel: (account: { id: string }) => account.id },
    '../../services/traeService': {
      getTraeCheckinStatus: async (id: string) =>
        id === 'a' ? outstanding.promise : { checked_in: false, active: true },
    },
    '../../services/traeAutoCheckinService': {
      TRAE_AUTO_CHECKIN_CONFIG_CHANGED_EVENT: 'config',
      TRAE_AUTO_CHECKIN_STATUS_CHANGED_EVENT: 'status',
      getTraeAutoCheckinConfig: () => config, getTraeAutoCheckinConfigAsync: async () => config,
    },
    '../../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    './TraeAutoCheckinConfigModal': {},
  });
  const accounts = [{ id: 'a' }, { id: 'b' }];
  h.render(() => h.exports.TraeCheckinModal({ accounts }));
  await settlePromises();
  handlers.get('status')!({ payload: { a: { checked_in: true, total_credits: 20, active: true } } });
  assert.match(rows(h.flush())[0], /\bchecked\b/);
  outstanding.resolve({ checked_in: false, active: true });
  await settlePromises();
  const [a, b] = rows(h.flush());
  assert.match(a, /\bchecked\b/);
  assert.doesNotMatch(b, /\bchecked\b/);
  h.unmount();
  assert.equal(handlers.size, 0);
});
