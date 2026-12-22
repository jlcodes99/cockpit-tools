import assert from 'node:assert/strict';
import test from 'node:test';
import { PACKAGE_CODE, type WorkbuddyAccount } from '../types/codebuddy-suite';
import { getWorkbuddyAiCredits, getWorkbuddyAiDailyResetAt, getWorkbuddyCredits } from './workbuddyCredits';

const vip = 'TCACA_code_043_6oIkxT7Z0S';
const base = { PackageCode: vip, Status: 0, CycleCapacitySizePrecise: '3000', CycleCapacityRemainPrecise: '222' };
const addon = { PackageCode: PACKAGE_CODE.extra38, Status: 0, CycleCapacitySizePrecise: 100, CycleCapacityRemainPrecise: 44 };

function account(packages: unknown[] | undefined, resources: unknown[]): WorkbuddyAccount {
  return {
    id: 'wb', email: 'wb@example.test', access_token: 'fixture', created_at: 1, last_used: 1,
    quota_raw: { userResource: { data: {
      resourceSummary: { SubscriptionPackageCode: vip, Packages: packages }, resources,
    } } },
  };
}

test('WorkBuddy uses the selected base and active add-ons when a summary is empty or incomplete', () => {
  for (const packages of [undefined, [], [{ PackageCode: vip }], [
    { PackageCode: vip, CycleRemainCapacity: '10' }, { PackageCode: PACKAGE_CODE.extra38, CycleRemainCapacity: '' },
  ]]) {
    const fixture = account(packages, [
      { ...base, PackageCode: PACKAGE_CODE.proMon }, base, addon, { ...addon, Status: 2 },
    ]);
    for (const read of [getWorkbuddyCredits, getWorkbuddyAiCredits]) {
      const credits = read(fixture);
      assert.equal(credits.left, 266);
      assert.deepEqual(credits.groups.map(group => group.left), [222, 44]);
    }
  }
});

test('WorkBuddy trusts complete summaries including explicit zero without adding the same details', () => {
  for (const amount of [0, '0', '11.25']) {
    const packages = [{ PackageCode: vip, CycleRemainCapacity: amount }];
    assert.equal(getWorkbuddyCredits(account(packages, [base])).left, Number(amount));
  }
  assert.equal(getWorkbuddyCredits(account([{ CycleRemainCapacity: '222' }, { CycleRemainCapacity: 44 }], [])).left, 266);
});

test('WorkBuddy does not report zero or a partial balance when both sources are incomplete', () => {
  for (const packages of [[], [{ PackageCode: vip }], [
    { PackageCode: vip, CycleTotalCapacity: 3000, CycleRemainCapacity: 222 }, { PackageCode: PACKAGE_CODE.extra38 },
  ]]) {
    assert.equal(getWorkbuddyCredits(account(packages, [])).left, null);
    assert.equal(getWorkbuddyAiCredits(account(packages, [])).left, null);
  }
});

test('WorkBuddy AI shows the actual daily period without using a monthly reset or gift expiry', () => {
  const now = Date.parse('2026-12-22T13:32:00Z');
  const reset = Date.parse('2026-12-22T16:00:00Z');
  const end = '2026-12-22T23:59:59+08:00';
  const monthly = { ...base, CycleEndTime: '2026-12-31T23:59:59Z' };
  const gift = { ...addon, DeductionEndTime: end };
  const daily = { ...base, PackageCode: PACKAGE_CODE.free, CycleEndTime: end };
  const slice = { ...monthly, CapacityType: 4, SlicePeriodUsageDetails: [{
    SlicePeriodEndTime: end, SlicePeriodCapacityRemainPrecise: '42', SlicePeriodCapacitySizePrecise: '50',
  }] };
  assert.equal(getWorkbuddyAiDailyResetAt(account([], [monthly, gift]), now), null);
  assert.equal(getWorkbuddyAiDailyResetAt(account([], [monthly, daily]), now), reset);
  assert.equal(getWorkbuddyAiDailyResetAt(account([], [slice]), now), reset);
  assert.equal(getWorkbuddyAiDailyResetAt(account([], [daily]), reset), null);
  assert.equal(getWorkbuddyAiDailyResetAt(account([], [{ ...daily, Status: 2 }]), now), null);
  assert.equal(getWorkbuddyAiDailyResetAt(account([{ ...daily, CycleResetTime: reset + 5000 }], []), now), reset + 5000);
  assert.equal(getWorkbuddyAiDailyResetAt(account([], [{ ...daily, CycleEndTime: 'unknown' }]), now), null);
});

test('a summary-only WorkBuddy AI subscription uses its reported refresh, without assuming a daily cycle', () => {
  const reset = Date.parse('2026-12-31T16:00:00Z');
  const summary = { PackageCode: vip, CycleTotalCapacity: 500, CycleRemainCapacity: 0, CycleResetTime: reset };
  const item = account([summary], []);
  assert.equal(getWorkbuddyAiCredits(item).groups[0].time, reset);
  assert.equal(getWorkbuddyAiDailyResetAt(item), null);
});
