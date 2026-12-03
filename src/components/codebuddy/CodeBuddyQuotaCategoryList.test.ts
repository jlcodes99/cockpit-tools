import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { I18nextProvider } from 'react-i18next';
import type { CodebuddyOfficialQuotaResource, QuotaCategoryGroup } from '../../types/codebuddy';
import { CodeBuddyQuotaCategoryList } from './CodeBuddyQuotaCategoryList';

const i18n = createInstance();
void i18n.init({ lng: 'en', resources: { en: { translation: {} } }, initImmediate: false });

const quota = {
  total: 100,
  used: 20,
  remain: 80,
  usedPercent: 20,
  remainPercent: 80,
};
const resource: CodebuddyOfficialQuotaResource = {
  ...quota,
  packageCode: null,
  packageName: 'Plan package details',
  cycleStartTime: null,
  cycleEndTime: null,
  deductionEndTime: null,
  expiredTime: null,
  refreshAt: null,
  expireAt: null,
  isBasePackage: true,
};

function render(items: CodebuddyOfficialQuotaResource[]) {
  const group: QuotaCategoryGroup = {
    ...quota,
    key: 'base',
    label: 'Base credits',
    quotaClass: 'high',
    items,
    visible: true,
  };
  return renderToStaticMarkup(createElement(
    I18nextProvider,
    { i18n },
    createElement(CodeBuddyQuotaCategoryList, {
      groups: [group],
      formatNumber: String,
      formatDateTime: String,
    }),
  ));
}

test('an expandable quota category renders a collapsed native button', () => {
  const markup = render([resource]);
  const button = markup.match(/<button\b[^>]*>/)?.[0];
  assert.ok(button);
  assert.match(button, /\btype="button"/);
  assert.match(button, /\baria-expanded="false"/);
  assert.doesNotMatch(markup, /Plan package details/);
});

test('a quota category without details renders no button', () => {
  const markup = render([{ ...resource, packageName: null }]);
  assert.match(markup, /Base credits/);
  assert.doesNotMatch(markup, /<button\b|aria-expanded/);
});
