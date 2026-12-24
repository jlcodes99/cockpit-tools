import assert from 'node:assert/strict';
import test from 'node:test';
import i18n from 'i18next';
import { formatCockpitApiTokenCount } from '../pages/codexAccountsControllerModel';
import { formatSessionUsageTokensShort } from '../utils/codexSessionUsageFormat';
import { formatModelProviderUsageTokenCount } from './modelProviderUsageService';

test('provider token counts use the units of the UI language', async () => {
  await i18n.init({ lng: 'en', resources: {} });
  const expected: Record<string, [string, string]> = {
    en: ['125.0K', '1.20B'],
    tr: ['125.0K', '1.20B'],
    'zh-cn': ['12.5万', '12亿'],
    'zh-tw': ['12.5萬', '12億'],
    ja: ['12.5万', '12億'],
  };
  for (const [language, [thousands, billions]] of Object.entries(expected)) {
    await i18n.changeLanguage(language);
    for (const format of [formatModelProviderUsageTokenCount, formatCockpitApiTokenCount]) {
      assert.equal(format(125_000), thousands, language);
      assert.equal(format(1_200_000_000), billions, language);
      assert.equal(format(0), '0', language);
    }
  }
});

test('Japanese session usage uses 億, not the simplified Chinese 亿', () => {
  assert.equal(formatSessionUsageTokensShort(120_000_000, 'ja'), '1.20 億');
  assert.equal(formatSessionUsageTokensShort(120_000_000, 'zh-CN'), '1.20 亿');
  assert.equal(formatSessionUsageTokensShort(120_000_000, 'zh-TW'), '1.20 億');
});
