import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import en from '../../locales/en.json';

const desktop = en.antigravityLaunch;

const labelClasses = {
  overview: 'antigravity-common-setting-label',
  general: 'row-label row-title',
  quick: 'qs-row-label',
};

for (const variant of ['overview', 'general', 'quick'] as const) {
  test(`${variant} shows the local language tooltip alongside the quota capsule tooltip`, () => {
    const harness = loadHookModule(new URL('./AntigravityDesktopSettings.tsx', import.meta.url), {
      'react-i18next': {
        useTranslation: () => ({
          t: (key: string) => desktop[key.replace('antigravityLaunch.', '') as keyof typeof desktop] ?? key,
        }),
      },
      '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    });
    const { AntigravityDesktopSettingsFields, readAntigravityDesktopSettings } = harness.exports;
    const markup = renderToStaticMarkup(harness.render(() => AntigravityDesktopSettingsFields({
      settings: readAntigravityDesktopSettings(),
      onChange: () => {},
      variant,
    })));

    assert.ok(markup.includes(
      `class="${labelClasses[variant]}" title="${desktop.desktopLanguage} · ${desktop.desktopLanguageTooltip}"`,
    ));
    assert.ok(markup.includes(
      `title="${desktop.desktopQuotaCapsule} · ${desktop.desktopQuotaCapsuleRecommended} · ${desktop.desktopQuotaCapsuleTooltip.replace(/'/g, '&#x27;')}"`,
    ));
  });
}

test('both settings entries wire the desktop language field and the same quota polling hint', () => {
  const general = readFileSync(new URL('../../pages/SettingsGeneralPanel.tsx', import.meta.url), 'utf8');
  const quick = readFileSync(new URL('../QuickSettingsPopover.tsx', import.meta.url), 'utf8');
  assert.match(general, /<AntigravityDesktopSettingsFields\b[^>]*\bvariant="general"/);
  assert.match(quick, /<AntigravityDesktopSettingsFields\b[^>]*\bvariant="quick"/);
  assert.match(general, /className="row-desc">\{t\('settings\.general\.antigravityAutoRefreshDesc'\)\}/);
  assert.match(quick, /type === 'antigravity' && \(\s*<div className="qs-hint">\{t\('settings\.general\.antigravityAutoRefreshDesc'\)\}/);
});

test('the wakeup switch references the visible network and account risk notice', () => {
  const page = readFileSync(new URL('../../pages/WakeupTasksPage.tsx', import.meta.url), 'utf8');
  assert.match(page, /<input\s+type="checkbox"\s+checked=\{wakeupEnabled\}[^>]*aria-describedby="wakeup-network-notice"/);
  assert.match(page, /<p className="wakeup-hint" id="wakeup-network-notice">\{t\('wakeup\.networkNotice'\)\}<\/p>/);
});
