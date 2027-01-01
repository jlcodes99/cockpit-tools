import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { maskSensitiveValue } from '../../utils/privacy';
import type { CodexAccount } from '../../types/codex';
import { CodexOverviewAccountName } from './CodexOverviewAccountName';

test('Codex overview pairs the alias with the masked email without duplicating the default name', () => {
  const email = 'account@example.org';
  function render(displayName: string, privateMode: boolean, api = false) {
    return renderToStaticMarkup(createElement(CodexOverviewAccountName, {
      account: { id: 'example', email, auth_mode: api ? 'apikey' : 'oauth' } as CodexAccount,
      displayName, className: 'account-email', mask: value => maskSensitiveValue(value, privateMode),
    }));
  }
  assert.match(render('Work', false), /title="Work · account@example.org".*>Work<.*>account@example.org</);
  assert.doesNotMatch(render(email.toUpperCase(), false), /codex-overview-alias/);
  assert.doesNotMatch(render('Provider', false, true), /account@example.org/);
  const masked = render('Personal', true);
  assert.doesNotMatch(masked, /Personal|account@example.org/);
  assert.ok(masked.includes(maskSensitiveValue('Personal', true)));
  assert.ok(masked.includes(maskSensitiveValue(email, true)));
});
