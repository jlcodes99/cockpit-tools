import assert from 'node:assert/strict';
import test from 'node:test';
import { getUsage } from './quota-model';
import type { CodebuddySuiteAccountBase } from '../../types/codebuddy-suite';

/**
 * 登录态失效（status=expired）时的用量状态回归锁。
 *
 * 背景：token 被吊销后服务端不再下发用量码，沿用旧码会让卡片显示「用量状态 正常」，
 * 与「配额查询失败」自相矛盾。这里锁定 expired 一律判异常，并锁住详情文案的兜底。
 * 单独成文件（上游已移除同目录的原测试文件），避免与既有测试文件布局冲突。
 */
function account(overrides: Partial<CodebuddySuiteAccountBase> = {}): CodebuddySuiteAccountBase {
  return {
    id: 'a',
    email: 'e',
    access_token: 't',
    created_at: 0,
    last_used: 0,
    ...overrides,
  } as CodebuddySuiteAccountBase;
}

test('无用量码时视为正常', () => {
  assert.equal(getUsage(account()).isNormal, true);
  assert.equal(getUsage(account({ dosage_notify_code: '0' })).isNormal, true);
  assert.equal(getUsage(account({ dosage_notify_code: 'USAGE_NORMAL' })).isNormal, true);
});

test('服务端下发异常用量码时视为异常', () => {
  assert.equal(getUsage(account({ dosage_notify_code: 'QUOTA_EXCEEDED' })).isNormal, false);
});

test('登录态失效(expired)即使用量码正常也判为异常', () => {
  assert.equal(getUsage(account({ status: 'expired', dosage_notify_code: '0' })).isNormal, false);
  assert.equal(
    getUsage(account({ status: 'expired', dosage_notify_code: 'USAGE_NORMAL' })).isNormal,
    false,
  );
});

test('其他状态不影响用量判断', () => {
  for (const status of ['normal', 'disabled', 'banned', undefined]) {
    assert.equal(getUsage(account({ status, dosage_notify_code: '0' })).isNormal, true);
  }
});

test('expired 时详情文案用失效原因，不回落到旧的用量码', () => {
  const usage = getUsage(
    account({ status: 'expired', status_reason: '登录态已失效（refresh token 被吊销）' }),
  );
  assert.equal(usage.dosageNotifyZh, '登录态已失效（refresh token 被吊销）');
  assert.equal(usage.dosageNotifyEn, '登录态已失效（refresh token 被吊销）');
});

test('expired 但缺 status_reason 时给出默认说明', () => {
  const usage = getUsage(account({ status: 'expired' }));
  assert.equal(usage.dosageNotifyZh, '登录态已失效，需要在 CodeBuddy 中重新登录该账号');
});

test('失效详情使用本地化提示并隐藏上次用量码', () => {
  const hint = 'Authorize again to continue.';
  const usage = getUsage(account({ status: 'expired', dosage_notify_code: '0' }), hint);
  assert.equal(usage.dosageNotifyEn, hint);
  assert.equal(usage.dosageNotifyCode, undefined);
});
