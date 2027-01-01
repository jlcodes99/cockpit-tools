import assert from 'node:assert/strict';
import test from 'node:test';
import { createAutoRefreshScheduler, refreshPlatformId } from './autoRefreshScheduler';

test('refresh tasks check the disabled platform ID without conflating other clients', () => {
  assert.equal(refreshPlatformId('claude'), 'claude_manager');
  assert.equal(refreshPlatformId('ghcp'), 'github-copilot');
  for (const key of ['cursor', 'claude_code', 'codebuddy', 'codebuddy_cn', 'workbuddy_ai']) {
    assert.equal(refreshPlatformId(key), key);
  }
});

test('autoRefreshScheduler catches rejected tasks without unhandled promise rejection', async (t) => {
  const rejections: unknown[] = [];
  const onRejection = (reason: unknown) => {
    rejections.push(reason);
  };
  process.on('unhandledRejection', onRejection);
  const warnings: unknown[][] = [];
  t.mock.method(console, 'warn', (...args: unknown[]) => {
    warnings.push(args);
  });
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    value: {
      setInterval: () => 1,
      clearInterval: () => {},
    },
  });
  t.after(() => {
    process.off('unhandledRejection', onRejection);
    Reflect.deleteProperty(globalThis, 'window');
  });

  let currentNow = 1_700_000_000_000;
  t.mock.method(Date, 'now', () => currentNow);
  const scheduler = createAutoRefreshScheduler([
    {
      key: 'boom',
      label: 'Boom',
      intervalMs: 5_000,
      initialDelayMs: 5_000,
      run: async () => {
        throw new Error('boom');
      },
    },
  ]);
  currentNow += 10_000;
  scheduler.start();
  await new Promise((resolve) => setTimeout(resolve, 20));
  scheduler.stop();

  assert.equal(rejections.length, 0);
  assert.ok(warnings.length >= 1);
});
