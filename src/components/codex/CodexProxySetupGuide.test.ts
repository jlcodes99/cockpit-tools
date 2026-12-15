import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import { proxySetupStage, type ProxyEngineReadiness } from '../../utils/codexProxySetup';

function setup(readiness: ProxyEngineReadiness, empty = true) {
  const guide = loadHookModule(new URL('./CodexProxySetupGuide.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    './useCodexProxyEngine': { useCodexProxyEngine: () => ({ readiness }) },
    './CodexProxyEngineCard': {
      CodexProxyEnginePanel: ({ title, description }: { title?: string; description: string }) =>
        [title, description].join(' '),
    },
    '../../utils/codexProxySetup': { proxySetupStage },
  });
  return renderToStaticMarkup(guide.exports.CodexProxySetupGuide({ empty, hasUsableProxies: !empty }));
}

test('ready engine shows the next step without repeating installation instructions', () => {
  const html = setup('ready');
  assert.match(html, /setup\.addReadyHint/);
  assert.match(html, /setup\.readyHint/);
  assert.doesNotMatch(html, /setup\.(intro|engineStep|engineHint|addHint|assignHint)/);
  assert.match(setup('ready', false), /setup\.assignHint/);
});

test('missing engine keeps installation instructions and existing proxy warning', () => {
  const html = setup('missing');
  assert.match(html, /setup\.engineHint/);
  assert.match(html, /setup\.addHint/);
  assert.doesNotMatch(html, /setup\.(readyHint|addReadyHint)/);
  assert.match(setup('missing', false), /setup\.missing/);
});
