import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../../tests/helpers/reactHookHarness';

function setup(writeText: (link: string) => Promise<void>) {
  const h = loadHookModule(new URL('./AntigravityAuthorizationActions.tsx', import.meta.url), {
    '@tauri-apps/plugin-clipboard-manager': { writeText },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../authorization/ExternalAuthorizationAction': { ExternalAuthorizationAction: 'browser' },
    '../ModalErrorMessage': { ModalErrorMessage: 'error' },
  });
  const render = (url: string, options = {}) => {
    const row = h.render(() => h.exports.AntigravityAuthorizationActions({
      url, label: 'open', variant: 'primary', disabled: false,
      onOpen: () => assert.fail('copy must not launch a browser'),
      ...options,
    }));
    const [browser, copy, error] = row.props.children;
    assert.equal(copy.type, 'button');
    return { browser: browser.props, copy: copy.props, error: error && error.props.message };
  };
  return { render, unmount: h.unmount };
}

test('visible and menu copy actions use the exact current sign-in link even while waiting for a code', async t => {
  const writes: string[] = [];
  const { render, unmount } = setup(async link => { writes.push(link); });
  t.after(unmount);
  const unified = 'https://accounts.google.com/o/oauth2/auth?state=one&scope=a%2Fb';
  const legacy = 'https://accounts.google.com/o/oauth2/auth?state=two&scope=c%20d';
  assert.equal(render('').copy.disabled, true);
  await render(unified).copy.onClick();
  assert.equal(render(unified).copy.children[1].props.children, 'common.copied');
  const next = render(legacy, { waitingForCode: true });
  assert.equal(next.browser.disabled, true);
  assert.equal(next.copy.disabled, false);
  assert.equal(next.copy.children[1].props.children, 'common.shared.oauth.copyAuthLink');
  await next.copy.onClick();
  await render(legacy).browser.onCopyLink();
  assert.deepEqual(writes, [unified, legacy, legacy]);
  assert.equal(render(legacy, { disabled: true }).copy.disabled, true);
});

test('copy prepares a recovery link once, reports a clipboard error in place and retries the same link', async t => {
  const link = deferred<string>();
  let preparations = 0;
  const writes: string[] = [];
  const { render, unmount } = setup(async url => {
    writes.push(url);
    if (writes.length === 1) throw new Error('clipboard unavailable');
  });
  t.after(unmount);
  const { copy } = render('', { prepareLink: () => { preparations++; return link.promise; } });
  const request = copy.onClick();
  await copy.onClick();
  const url = 'https://accounts.google.com/o/oauth2/auth?state=recovery';
  link.resolve(url);
  await request;
  assert.equal(render(url).error, 'common.shared.oauth.copyAuthFailed');
  await render(url).copy.onClick();
  assert.equal(render(url).error, false);
  assert.equal(preparations, 1);
  assert.deepEqual(writes, [url, url]);
});
