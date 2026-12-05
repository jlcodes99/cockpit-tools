import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { I18nextProvider } from 'react-i18next';
import zh from '../../locales/zh-CN.json';
import type { AgyQuotaCheck } from '../../types/account';
import {
  AntigravityAgyQuotaDetails,
  AntigravityAgyQuotaNotice,
  formatAgyQuotaClipboardText,
  shouldShowCardAgyQuotaError,
} from './AntigravityAgyQuotaNotice';

const i18n = createInstance();
void i18n.init({ lng: 'zh-CN', resources: { 'zh-CN': { translation: zh } }, initImmediate: false });

const officialError = 'Error: Eligibility check failed: Your current account is not eligible for Antigravity, because it is not currently available in your location.';
const regionFailure: AgyQuotaCheck = {
  started_at: 1,
  error: {
    reason: 'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE',
    detail: officialError,
    exit_code: 1,
  },
  fallback_succeeded: true,
};

function render(element: ReturnType<typeof createElement>) {
  return renderToStaticMarkup(createElement(I18nextProvider, { i18n }, element));
}

test('shows the requested region label even when the legacy API returns quota', () => {
  const html = render(createElement(AntigravityAgyQuotaNotice, { check: regionFailure, openDetails() {} }));
  assert.match(html, />地区资格不符</);
  assert.doesNotMatch(html, /CLI 地区资格不符/);
  assert.match(render(createElement(AntigravityAgyQuotaDetails, { check: regionFailure })), /当前显示旧接口返回的额度/);
});

test('keeps the official detail visible if the legacy API also fails', () => {
  const html = render(createElement(AntigravityAgyQuotaDetails, {
    check: { ...regionFailure, fallback_succeeded: false },
  }));
  assert.ok(html.includes(officialError));
  assert.match(html, /退出码 1/);
  assert.doesNotMatch(html, /当前显示旧接口返回的额度/);
});

test('clears the notice after a successful agy refresh', () => {
  const html = render(createElement(AntigravityAgyQuotaNotice, {
    check: { started_at: 2, fallback_succeeded: false },
    openDetails() {},
  }));
  assert.equal(html, '');
});

test('formats structured clipboard text for agy and legacy quota errors', () => {
  const fallbackClipboard = formatAgyQuotaClipboardText(regionFailure, undefined, i18n.t.bind(i18n));
  assert.match(fallbackClipboard, /agy 查询失败 · 退出码 1/);
  assert.ok(fallbackClipboard.includes(officialError));
  assert.match(fallbackClipboard, /当前显示旧接口返回的额度/);

  const combinedClipboard = formatAgyQuotaClipboardText(
    { ...regionFailure, fallback_succeeded: false },
    'HTTP 403 Forbidden',
    i18n.t.bind(i18n),
  );
  assert.match(combinedClipboard, /旧接口错误:\nHTTP 403 Forbidden/);
  assert.doesNotMatch(combinedClipboard, /当前显示旧接口返回的额度/);
});

test('suppresses per-card missing/outdated CLI clutter when legacy fallback succeeds, while keeping setup CTA in details', () => {
  const cliMissingWithFallback: AgyQuotaCheck = {
    started_at: 3,
    error: { reason: 'ANTIGRAVITY_QUOTA_CLI_REQUIRED' },
    fallback_succeeded: true,
  };
  assert.equal(shouldShowCardAgyQuotaError(cliMissingWithFallback), false);
  assert.equal(
    render(createElement(AntigravityAgyQuotaNotice, { check: cliMissingWithFallback, openDetails() {} })),
    '',
  );

  const cliMissingBothFailed: AgyQuotaCheck = {
    ...cliMissingWithFallback,
    fallback_succeeded: false,
  };
  assert.equal(shouldShowCardAgyQuotaError(cliMissingBothFailed), true);
  assert.match(
    render(createElement(AntigravityAgyQuotaNotice, { check: cliMissingBothFailed, openDetails() {} })),
    /CLI 未安装/,
  );

  const detailsWithSetup = render(
    createElement(AntigravityAgyQuotaDetails, {
      check: cliMissingBothFailed,
      onOpenCliSetup() {},
    }),
  );
  assert.match(detailsWithSetup, /安装 \/ 配置 agy/);
});
