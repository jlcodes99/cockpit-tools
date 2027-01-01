import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { checkClaudeLoginIp, type ClaudeLoginIpReport } from '../../services/claudeService';

const result = { ip: '2001:db8::1', country: 'JP', checkedAt: 1_700_000_000_000 };

function setup(compact = false) {
  const requests: ReturnType<typeof deferred<ClaudeLoginIpReport>>[] = [];
  const view = loadHookModule(new URL('./ClaudeLoginIp.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en-US' } }) },
    '../../services/claudeService': {
      checkClaudeLoginIp() {
        const request = deferred<ClaudeLoginIpReport>();
        requests.push(request);
        return request.promise;
      },
    },
    '../ModalErrorMessage': { ModalErrorMessage: ({ message }: { message: string }) => message },
  });
  view.render(() => view.exports.ClaudeLoginIp({ compact }));
  const button = () => view.flush().props.children[0].props.children[0].props;
  const html = () => renderToStaticMarkup(view.flush());
  return { view, requests, button, html };
}

test('login IP is opt-in and repeated clicks do not duplicate a pending request', async (t) => {
  const { view, requests, button, html } = setup();
  t.after(view.unmount);
  view.replayEffects();
  assert.equal(requests.length, 0);
  assert.match(html(), /claude.loginIp.scope/);
  const click = button().onClick;
  click();
  click();
  assert.ok(button().disabled);
  assert.equal(requests.length, 1);
  requests[0].resolve(result);
  await settlePromises();
  assert.match(html(), /2001:db8::1/);
  assert.match(html(), /Japan \(JP\)/);
  assert.ok(html().includes(new Date(result.checkedAt).toISOString()));
  button().onClick();
  assert.doesNotMatch(html(), /2001:db8::1/);
  requests[1].reject(new Error('private diagnostic'));
  await settlePromises();
  assert.match(html(), /claude.loginIp.failed/);
  assert.doesNotMatch(html(), /private diagnostic|2001:db8::1/);
  assert.equal(button().disabled, false);
  button().onClick();
  requests[2].resolve({ ...result, ip: '192.0.2.1' });
  await settlePromises();
  assert.match(html(), /192\.0\.2\.1/);
  assert.doesNotMatch(html(), /claude.loginIp.failed/);
});

test('account verification can be closed without waiting for the IP lookup', async () => {
  const { view, requests, button } = setup(true);
  assert.equal(requests.length, 0);
  button().onClick();
  view.flush();
  view.unmount();
  requests[0].resolve(result);
  await settlePromises();
  assert.equal(view.flushPending(), undefined);
});

test('the probe command carries no Claude account, profile or credentials', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  mockIPC((command, args) => {
    assert.equal(command, 'claude_login_ip');
    assert.deepEqual(args ?? {}, {});
    return result;
  });
  assert.deepEqual(await checkClaudeLoginIp(), result);
});
