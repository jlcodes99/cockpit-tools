import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

test('an external OAuth action opens the original link in the chosen browser only on click', async (t) => {
  const BrowserButton = () => null;
  const url = 'https://example.test/authorize?state=abc&redirect_uri=http%3A%2F%2F127.0.0.1%3A8989';
  const requests: Array<[string | null, string]> = [];
  const errors: string[] = [];
  let choice: { id: string; name: string } | null = null;
  let remembered = false;
  const h = loadHookModule(new URL('./ExternalAuthorizationAction.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../hooks/useAuthorizationBrowserPreference': {
      useAuthorizationBrowserPreference(_active: boolean, accountId: string | null, _report: unknown, platform: string) {
        assert.equal(platform, 'qoder_cn');
        assert.equal(accountId, null);
        return {
          browser: choice,
          remember: remembered,
          select(next: typeof choice) { choice = next; },
          setRemember(next: boolean) { remembered = next; },
        };
      },
    },
    '../../services/authorizationBrowserService': {
      async openAuthorizationLink(id: string | null, link: string) {
        requests.push([id, link]);
        if (id === 'custom:/removed/browser') throw 'AUTHORIZATION_BROWSER_UNAVAILABLE';
      },
      browserErrorKey: () => 'common.shared.authorizationBrowser.missing',
    },
    './AuthorizationBrowserButton': { AuthorizationBrowserButton: BrowserButton },
    '../DiagnosticDialog': { OperationErrorDialog: () => null },
    '../ModalErrorMessage': {
      ModalErrorMessage: () => null,
      useModalErrorState: () => ({ clear() {}, report: (message: string) => errors.push(message) }),
    },
  });
  t.after(h.unmount);
  h.render(() => h.exports.ExternalAuthorizationAction({ platform: 'qoder_cn', url }));
  const button = () => h.flush().props.children[0].props;
  assert.equal(button().rememberLabel, 'common.shared.authorizationBrowser.rememberPlatform');
  button().onSelect({ id: 'custom:/opt/test/browser', name: 'My Browser' });
  button().onRemember(true);
  assert.equal(requests.length, 0);
  assert.equal(remembered, true);
  button().onOpenAuthorization();
  await settlePromises();
  assert.deepEqual(requests, [['custom:/opt/test/browser', url]]);
  button().onSelect({ id: 'custom:/removed/browser', name: 'Removed' });
  button().onOpenAuthorization();
  await settlePromises();
  assert.deepEqual(requests[1], ['custom:/removed/browser', url]);
  assert.deepEqual(errors, ['common.shared.authorizationBrowser.missing']);
});

test('WorkBuddy reauthorization waits for a click on each link and allows retry after browser failure', async (t) => {
  const requests: string[] = [];
  const errors: string[] = [];
  const h = loadHookModule(new URL('./ExternalAuthorizationAction.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../hooks/useAuthorizationBrowserPreference': {
      useAuthorizationBrowserPreference: () => ({ browser: { id: 'preferred' } }),
    },
    '../../services/authorizationBrowserService': {
      async openAuthorizationLink(id: string, link: string) {
        requests.push(id + '/' + link);
        if (requests.length === 1) throw new Error('unavailable');
      },
      browserErrorKey: () => 'missing',
    },
    './AuthorizationBrowserButton': { AuthorizationBrowserButton: () => null },
    '../DiagnosticDialog': { OperationErrorDialog: () => null },
    '../ModalErrorMessage': {
      ModalErrorMessage: () => null,
      useModalErrorState: () => ({ clear() {}, report: (message: string) => errors.push(message) }),
    },
  });
  t.after(h.unmount);
  let url = 'first';
  h.render(() => h.exports.ExternalAuthorizationAction({ platform: 'workbuddy', url }));
  await settlePromises();
  h.replayEffects();
  h.flush();
  assert.deepEqual(requests, []);
  h.flush().props.children[0].props.onOpenAuthorization();
  await settlePromises();
  assert.deepEqual(requests, ['preferred/first']);
  assert.deepEqual(errors, ['missing']);
  h.flush().props.children[0].props.onOpenAuthorization();
  await settlePromises();
  url = 'second';
  h.flush();
  await settlePromises();
  assert.deepEqual(requests, ['preferred/first', 'preferred/first']);
  h.flush().props.children[0].props.onOpenAuthorization();
  await settlePromises();
  assert.deepEqual(requests, ['preferred/first', 'preferred/first', 'preferred/second']);
});
