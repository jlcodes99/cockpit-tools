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
