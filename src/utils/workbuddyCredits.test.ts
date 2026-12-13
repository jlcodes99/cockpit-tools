import assert from 'node:assert/strict';
import test from 'node:test';
import { PACKAGE_CODE, type WorkbuddyAccount } from '../types/codebuddy-suite';
import { getWorkbuddyAiCredits, getWorkbuddyCredits } from './workbuddyCredits';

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
