import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import zh from '../locales/zh-CN.json';
import type { CodexQuickConfig } from '../types/codex';
import { getCodexModelSourceDescription, resolveCodexLaunchModelSource } from './codexExperimentalModel';

test('model management reports the active source separately from the switch and its draft', async () => {
  const i18n = createInstance();
  await i18n.init({ lng: 'zh', resources: { zh: { translation: zh } } });
  const describe = (source: CodexQuickConfig['experimental_model_catalog_source'], enabled = true, draft = enabled) =>
    getCodexModelSourceDescription(i18n.t, {
      experimental_model_catalog_enabled: enabled,
      experimental_model_catalog_source: source,
      experimental_model_catalog_models: Array.from({ length: 6 }),
    } as CodexQuickConfig, draft);
  assert.equal(describe('instance'), '当前使用实例清单（6 个模型）。');
  assert.equal(describe('account'), zh.codex.modelManagement.accountDescription);
  assert.equal(describe('account', false), zh.codex.modelManagement.accountDescription);
  assert.equal(describe('pending'), zh.codex.modelManagement.pendingDescription);
  assert.equal(describe('native', false), zh.codex.modelManagement.disabledDescription);
  assert.equal(describe('native', false, true), zh.codex.modelManagement.enableConfirmDescription);
  assert.equal(describe(undefined), zh.codex.modelManagement.enableConfirmDescription);
});

test('launch preview uses target ownership in both directions and follows access mode edits', () => {
  const target = (live: 'instance' | 'account', modes: CodexQuickConfig['preview_account_catalog_modes']) =>
    ({ experimental_model_catalog_source: live, preview_account_catalog_modes: modes } as CodexQuickConfig);
  const provider = target('instance', ['default', 'direct', 'gateway', 'cdp']);
  const subscription = target('account', []);
  const direct = target('account', ['gateway', 'cdp']);
  assert.equal(resolveCodexLaunchModelSource(provider, undefined, true, false, false), 'account');
  assert.equal(resolveCodexLaunchModelSource(subscription, undefined, true, false, false), 'instance');
  assert.equal(resolveCodexLaunchModelSource(subscription, undefined, false, false, false), 'native');
  assert.equal(resolveCodexLaunchModelSource(direct, 'direct', true, false, false), 'instance');
  assert.equal(resolveCodexLaunchModelSource(direct, 'cdp', true, false, false), 'account');
  assert.equal(resolveCodexLaunchModelSource(direct, 'gateway', true, false, false), 'account');
  assert.equal(resolveCodexLaunchModelSource(provider, undefined, true, true, false), 'service');
  assert.equal(resolveCodexLaunchModelSource(subscription, undefined, true, false, true), 'routing');
});
