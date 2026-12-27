import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

test('saving a relay key keeps the partner introduction and changes only the normal action', (t) => {
  let campaign = false;
  const view = loadHookModule(new URL('./ApiKeyFunPromotionHeader.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../assets/icons/apikey-fun.png': { default: 'fixture.png' },
    '../../hooks/useApiKeyFunCampaign': { useApiKeyFunCampaign: () => campaign },
  });
  t.after(view.unmount);
  const render = (compact: boolean) =>
    renderToStaticMarkup(createElement(view.exports.ApiKeyFunPromotionHeader, { compact }));
  for (const compact of [false, true]) {
    const html = render(compact);
    assert.ok(html.includes('apiKeyFun.partner'));
    assert.ok(html.includes('>apiKeyFun.description<'));
    assert.ok(html.includes('>apiKeyFun.descriptionShort<'));
    assert.ok(html.includes(compact ? 'apiKeyFun.viewNow' : 'apiKeyFun.register'));
  }
  campaign = true;
  const active = render(true);
  assert.ok(active.includes('apiKeyFun.campaign.promotionDescription'));
  assert.ok(active.includes('apiKeyFun.campaign.action'));
  assert.ok(!active.includes('apiKeyFun.partner'));
});
