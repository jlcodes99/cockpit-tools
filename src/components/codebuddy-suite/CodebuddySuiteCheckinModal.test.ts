import test from 'node:test';
import assert from 'node:assert/strict';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function rows(node: any): string[] {
  if (Array.isArray(node)) return node.flatMap(rows);
  if (!node?.props) return [];
  if (node.props.className?.startsWith('checkin-account-row ')) return [node.props.className];
  return rows(node.props.children);
}

const status = (today_checked_in: boolean) => ({
  today_checked_in,
  active: true,
  streak_days: 1,
  daily_credit: 10,
  today_credit: null,
  next_streak_day: null,
  is_streak_day: null,
  checkin_dates: null,
  streak_bonus_days: null,
  streak_bonus_credit: null,
});

test('a confirmed background claim updates an open suite dialog even when an earlier read finishes late', async () => {
  const handlers = new Map<string, (event: unknown) => void>();
  const outstanding = deferred<unknown>();
  const config = { enabled: true, startTime: '06:00', endTime: '12:00' };
  const icon = () => null;
  const h = loadHookModule(new URL('./CodebuddySuiteCheckinModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '@tauri-apps/api/event': {
      listen: async (name: string, handler: (event: unknown) => void) => {
        handlers.set(name, handler);
        return () => handlers.delete(name);
      },
    },
    'lucide-react': {
      X: icon, AlertCircle: icon, Gift: icon, CheckCircle: icon, XCircle: icon,
      Loader2: icon, RefreshCw: icon, CalendarCheck: icon, Flame: icon,
      Trophy: icon, Ban: icon, Settings: icon, Clock: icon,
    },
    './CheckinAccountIdentity': { CheckinAccountIdentity: () => null },
    '../../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    './WorkbuddyAutoCheckinConfigModal': { WorkbuddyAutoCheckinConfigModal: () => null },
    './MinimaxCodeAutoCheckinConfigModal': { MinimaxCodeAutoCheckinConfigModal: () => null },
    '../../services/workbuddyAutoCheckinService': {
      WORKBUDDY_AUTO_CHECKIN_CONFIG_CHANGED_EVENT: 'config',
      WORKBUDDY_AUTO_CHECKIN_STATUS_CHANGED_EVENT: 'status',
      getWorkbuddyAutoCheckinConfig: () => config,
      getWorkbuddyAutoCheckinConfigAsync: async () => config,
      saveWorkbuddyAutoCheckinConfigAsync: async () => {},
    },
    '../../services/workbuddyService': {},
    '../../services/workbuddyAiService': {},
    '../../services/workbuddyAiAutoCheckinService': {},
    '../../services/minimaxCodeService': {},
    '../../services/minimaxCodeAutoCheckinService': {},
    '../../utils/codebuddy-suite': {
      getAccountDisplayEmail: (account: { id: string }) => account.id,
    },
    '../../types/minimaxCode': {
      getMinimaxCodeAccountDisplayEmail: (account: { id: string }) => account.id,
    },
  }, { window: new EventTarget() });
  const accounts = [{ id: 'a' }, { id: 'b' }];
  h.render(() =>
    h.exports.CodebuddySuiteCheckinModal({
      accounts,
      platform: 'workbuddy',
      getCheckinStatus: async (id: string) =>
        id === 'a' ? outstanding.promise : status(false),
      performCheckin: async () => ({ success: true }),
      onClose: () => {},
    }),
  );
  await settlePromises();
  handlers.get('status')!({ payload: { a: status(true), ghost: status(true) } });
  assert.match(rows(h.flush())[0], /\bchecked\b/);
  outstanding.resolve(status(false));
  await settlePromises();
  const allRows = rows(h.flush());
  assert.equal(allRows.length, 2);
  const [a, b] = allRows;
  assert.match(a, /\bchecked\b/);
  assert.doesNotMatch(b, /\bchecked\b/);
  h.unmount();
  assert.equal(handlers.size, 0);
});
