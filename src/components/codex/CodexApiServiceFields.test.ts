import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import { buildCodexAccountPresentation } from '../../presentation/platformAccountPresentation';
import { antigravityApiServiceAccounts } from '../../utils/antigravityApiServiceAccounts';

function fields(privacy = () => '0') {
  return loadHookModule(new URL('./CodexApiServiceFields.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: (key: string) => {
      assert.equal(key, 'agtools.privacy_mode_enabled');
      return privacy();
    } },
  });
}

test('revealing a single service key leaves other keys and their tooltips masked', (t) => {
  const view = fields();
  t.after(view.unmount);
  const values = ['example-master-secret', 'example-client-one-secret', 'short'];
  let active = true;
  const render = () => values.map(value => view.exports.CodexApiServiceKey({ active, value }));
  const rows = view.render(render);
  for (const row of rows) assert.equal(row.props.children[0].props.title, undefined);
  rows[1].props.children[1].props.onClick();
  const revealed = view.flush();
  const html = renderToStaticMarkup(revealed);
  assert.ok(html.includes('title="example-client-one-secret"'));
  assert.ok(!html.includes(values[0]) && !html.includes(values[2]));

  active = false;
  assert.ok(!renderToStaticMarkup(view.flush()).includes(values[1]));
  active = true;
  assert.ok(!renderToStaticMarkup(view.flush()).includes(values[1]));
  view.flush()[1].props.children[1].props.onClick();
  assert.ok(renderToStaticMarkup(view.flush()).includes(values[1]));
  values[1] = 'example-rotated-secret';
  assert.ok(!renderToStaticMarkup(view.flush()).includes(values[1]));
});

test('account model rules render the mapped Antigravity badge even when the name is masked', (t) => {
  const view = fields(() => '1');
  t.after(view.unmount);
  const tiers = ['G1-ULTRA-LITE-TIER', 'G1-PRO-TIER', 'free-tier'];
  const rows = antigravityApiServiceAccounts(tiers.map((subscription_tier, index) => ({
    id: String(index), email: 'example' + index + '@example.test', created_at: 1, last_used: 1,
    token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: 'Bearer' },
    quota: { models: [], last_updated: 0, subscription_tier },
  })), null);
  const html = renderToStaticMarkup(view.render(() => {
    const mask = view.exports.useApiServiceAccountMask();
    return rows.map((account) => view.exports.CodexApiServiceAccountLabel({
      presentation: buildCodexAccountPresentation(account, key => key), mask,
    }));
  }));
  assert.match(html, /codex-account-plan-badge ultra[^>]*>ULTRA 5X</);
  assert.match(html, /codex-account-plan-badge pro[^>]*>PRO</);
  assert.match(html, /codex-account-plan-badge free[^>]*>FREE</);
  assert.doesNotMatch(html, />G1-|example0@example/);
});

test('account text and title follow privacy changes while plan style and source data stay intact', (t) => {
  let privacy = '1';
  const view = fields(() => privacy);
  t.after(view.unmount);
  const email = 'shared.user@example.test';
  const presentation = Object.freeze({ displayName: email, planClass: 'pro plan-badge-style-outline', planLabel: 'Pro' });
  const render = () => {
    const mask = view.exports.useApiServiceAccountMask();
    return view.exports.CodexApiServiceAccountLabel({ presentation, mask });
  };
  const masked = renderToStaticMarkup(view.render(render));
  assert.ok(!masked.includes(email));
  assert.match(masked, /title="(sh\*\*\*r@e\*\*\*e\.test)">\1<\/strong>/);
  assert.ok(masked.includes('tier-badge codex-account-plan-badge pro plan-badge-style-outline'));
  assert.ok(masked.includes('>Pro</span>'));
  privacy = '0';
  assert.ok(renderToStaticMarkup(view.flush()).includes(`title="${email}">${email}</strong>`));
  privacy = '1';
  assert.equal(renderToStaticMarkup(view.flush()), masked);
  assert.equal(presentation.displayName, email);
});

test('provider totals keep service names visible but mask fallback account names and emails', (t) => {
  const summary = loadHookModule(new URL('./CodexServiceProviderQuotaRows.tsx', import.meta.url), {
    '../../hooks/useCodexRelayBalanceDisabled': { useCodexRelayBalanceDisabled: () => false },
    '../../utils/codexDeepSeekAccess': { canShowCodexProviderBalance: () => true },
  });
  t.after(summary.unmount);
  const accounts = [
    { id: 'a', auth_mode: 'apikey', api_provider_name: 'Test Provider' },
    { id: 'b', auth_mode: 'apikey', account_name: 'private-name' },
    { id: 'c', auth_mode: 'apikey', api_provider_name: 'name@example.test' },
  ];
  const rows = summary.render(() => summary.exports.CodexServiceProviderQuotaRows({
    accounts, t: (key: string) => key, maskAccountText: () => '***',
  }));
  const html = renderToStaticMarkup(rows);
  assert.ok(html.includes('Test Provider'));
  assert.ok(!html.includes('private-name') && !html.includes('name@example.test'));
  assert.equal(html.match(/\*\*\*/g)?.length, 2);
});
