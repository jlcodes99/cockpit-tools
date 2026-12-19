import assert from 'node:assert/strict';
import test from 'node:test';
import {
  createThrottledFocusReconciler,
  isAntigravityPlatformId,
  isBackgroundAccountSyncReason,
  matchesFloatingCardSyncPlatform,
  resolveFloatingCardSyncedViewedAccountId,
  shouldFollowCurrentAccountPlatformSwitch,
  shouldRefreshAntigravityCurrentAccountFresh,
  shouldSyncAntigravityAccountsOnChangedEvent,
} from './accountSyncEvents';

test('recognizes external Antigravity sync reasons across desktop and IDE platform ids', () => {
  for (const platformId of ['antigravity', 'antigravity_ide'] as const) {
    assert.equal(isAntigravityPlatformId(platformId), true);
    for (const reason of [
      'auto_import_from_local',
      'external_credential_sync',
      'agy_powertools_sync',
      'ws_switch_account',
      'oauth-quota-refresh',
    ]) {
      assert.equal(
        shouldSyncAntigravityAccountsOnChangedEvent({ platformId, reason }),
        true,
        `${platformId}:${reason} should trigger sync`,
      );
    }
  }

  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'codex',
      reason: 'external_credential_sync',
    }),
    false,
  );
  assert.equal(
    shouldSyncAntigravityAccountsOnChangedEvent({
      platformId: 'antigravity',
      reason: 'unknown-reason',
    }),
    false,
  );
  assert.equal(shouldRefreshAntigravityCurrentAccountFresh('external_credential_sync'), true);
  assert.equal(shouldRefreshAntigravityCurrentAccountFresh('auto_import_from_local'), true);
  assert.equal(shouldRefreshAntigravityCurrentAccountFresh('automatic-quota-refresh'), false);
});

test('floating card matches shared Antigravity targets without hijacking another platform', () => {
  assert.equal(matchesFloatingCardSyncPlatform('antigravity', 'antigravity_ide'), true);
  assert.equal(matchesFloatingCardSyncPlatform('antigravity_ide', 'antigravity'), true);
  assert.equal(matchesFloatingCardSyncPlatform('antigravity', 'codex'), false);

  // Explicit user switch to a different platform still moves the floating card.
  assert.equal(
    shouldFollowCurrentAccountPlatformSwitch(
      { platformId: 'codex', reason: 'switch' },
      'antigravity',
    ),
    true,
  );

  // External/background sync must not jump away from the platform the user is inspecting.
  for (const reason of [
    'external_credential_sync',
    'auto_import_from_local',
    'agy_powertools_sync',
    'ws_switch_account',
    'automatic-quota-refresh',
  ]) {
    assert.equal(isBackgroundAccountSyncReason(reason), true);
    assert.equal(
      shouldFollowCurrentAccountPlatformSwitch({ platformId: 'antigravity', reason }, 'codex'),
      false,
    );
  }

  // Shared Antigravity targets keep their currently viewed target rather than flipping.
  assert.equal(
    shouldFollowCurrentAccountPlatformSwitch(
      { platformId: 'antigravity', reason: 'switch' },
      'antigravity_ide',
    ),
    false,
  );

  // Always prefer the target's freshly fetched account so neither an independent legacy Desktop
  // nor an independent legacy IDE displays the global sync event's accountId over its own bind.
  assert.equal(
    resolveFloatingCardSyncedViewedAccountId(
      { platformId: 'antigravity', accountId: 'acc-global' },
      'antigravity',
      'acc-legacy-desktop',
    ),
    'acc-legacy-desktop',
  );
  assert.equal(
    resolveFloatingCardSyncedViewedAccountId(
      { platformId: 'antigravity', accountId: 'acc-desktop' },
      'antigravity_ide',
      'acc-legacy-ide',
    ),
    'acc-legacy-ide',
  );
  assert.equal(
    resolveFloatingCardSyncedViewedAccountId(
      { platformId: 'antigravity', accountId: 'acc-desktop' },
      'antigravity',
      null,
    ),
    'acc-desktop',
  );
  assert.equal(
    resolveFloatingCardSyncedViewedAccountId(
      { platformId: 'antigravity', accountId: 'acc-desktop' },
      'codex',
      'acc-codex',
    ),
    undefined,
  );
});

test('throttled focus reconciler coalesces bursts, honors cooldown, and recovers after failure', async () => {
  let clock = 10_000;
  let calls = 0;
  let shouldFail = false;
  const originalWarn = console.warn;
  console.warn = () => {};
  try {
    const trigger = createThrottledFocusReconciler(
      async () => {
        calls += 1;
        if (shouldFail) {
          throw new Error('transient');
        }
      },
      1500,
      () => clock,
    );

    // Concurrent calls share a single in-flight execution.
    await Promise.all([trigger(), trigger(), trigger()]);
    assert.equal(calls, 1);

    // Calls inside the cooldown window are suppressed.
    clock += 500;
    await trigger();
    assert.equal(calls, 1);

    // After cooldown expires, reconciliation runs again and survives failures.
    clock += 1100;
    shouldFail = true;
    await trigger();
    assert.equal(calls, 2);

    clock += 1600;
    shouldFail = false;
    await trigger();
    assert.equal(calls, 3);
  } finally {
    console.warn = originalWarn;
  }
});
