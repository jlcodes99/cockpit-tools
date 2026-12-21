import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import type { UpdateAction } from '../types/updater';
import {
  resolveUpdateActionAfterApplyFailure,
  resolveUpdateApplyFailureMessage,
  shouldResetPendingUpdateOnApplyFailure,
} from './updateApplyFailureMessage';

const fakeT = ((key: string) => key) as unknown as TFunction;

test('resolveUpdateApplyFailureMessage returns stage-specific messages including macOS translocation', () => {
  assert.equal(
    resolveUpdateApplyFailureMessage(fakeT, 'prepare', false),
    'update_notification.stopApiServiceFailed',
  );
  assert.equal(
    resolveUpdateApplyFailureMessage(fakeT, 'relaunch', false),
    'update_notification.restartRequiredAfterInstall',
  );
  assert.equal(
    resolveUpdateApplyFailureMessage(fakeT, 'relaunch', true),
    'update_notification.restartRequiredAfterInstall',
  );
  assert.equal(
    resolveUpdateApplyFailureMessage(fakeT, 'install', true),
    'update_notification.installFailedTranslocated',
  );
  assert.equal(
    resolveUpdateApplyFailureMessage(fakeT, 'install', false),
    'update_notification.installFailed',
  );
});

test('apply failure resets ready state to available/hidden on pre-relaunch failures when install was required', () => {
  const readyNeedsInstall: UpdateAction = {
    state: 'ready',
    version: '1.6.4',
    progress: 100,
    requiresInstall: true,
  };

  assert.equal(shouldResetPendingUpdateOnApplyFailure('install', true), true);
  assert.equal(shouldResetPendingUpdateOnApplyFailure('prepare', true), true);

  assert.deepEqual(
    resolveUpdateActionAfterApplyFailure(readyNeedsInstall, '1.6.4', 'install', true),
    {
      state: 'available',
      version: '1.6.4',
      progress: 0,
      requiresInstall: true,
    },
  );

  assert.deepEqual(
    resolveUpdateActionAfterApplyFailure(readyNeedsInstall, '1.6.4', 'prepare', true),
    {
      state: 'available',
      version: '1.6.4',
      progress: 0,
      requiresInstall: true,
    },
  );

  assert.deepEqual(
    resolveUpdateActionAfterApplyFailure(readyNeedsInstall, '', 'install', true),
    {
      state: 'hidden',
      version: null,
      progress: 0,
      requiresInstall: true,
    },
  );
});

test('apply failure preserves ready state when install already completed (relaunch failure or already installed)', () => {
  const readyInstalled: UpdateAction = {
    state: 'ready',
    version: '1.6.4',
    progress: 100,
    requiresInstall: false,
  };

  assert.equal(shouldResetPendingUpdateOnApplyFailure('relaunch', true), false);
  assert.equal(shouldResetPendingUpdateOnApplyFailure('relaunch', false), false);
  assert.equal(shouldResetPendingUpdateOnApplyFailure('prepare', false), false);

  assert.equal(
    resolveUpdateActionAfterApplyFailure(readyInstalled, '1.6.4', 'relaunch', true),
    readyInstalled,
  );
  assert.equal(
    resolveUpdateActionAfterApplyFailure(readyInstalled, '1.6.4', 'prepare', false),
    readyInstalled,
  );
});
