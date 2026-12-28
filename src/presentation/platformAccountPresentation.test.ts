import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildQoderAccountPresentation,
  buildWorkbuddyAccountPresentation,
} from './platformAccountPresentation';
import type { WorkbuddyAccount } from '../types/codebuddy-suite';
import type { QoderAccount } from '../types/qoder';

const t = (key: string, options?: Record<string, unknown> | string) => {
  if (typeof options === 'string') return options;
  if (!options) return key;
  const template = typeof options.defaultValue === 'string' ? options.defaultValue : key;
  return template.replace(/\{\{(\w+)\}\}/g, (_, name: string) => String(options[name] ?? ''));
};

test('WorkBuddy AI progress bar percentage tracks remaining credits, matching label and color', () => {
  const vip = 'TCACA_code_043_6oIkxT7Z0S';
  const account: WorkbuddyAccount = {
    id: 'wb-ai',
    email: 'wb@example.test',
    access_token: 'fixture',
    created_at: 1,
    last_used: 1,
    quota_raw: {
      userResource: {
        data: {
          resourceSummary: {
            SubscriptionPackageCode: vip,
            Packages: [{ PackageCode: vip, CycleTotalCapacity: 1000, CycleRemainCapacity: 900 }],
          },
          resources: [],
        },
      },
    },
  };

  const presentation = buildWorkbuddyAccountPresentation(account, t, false, true);
  const groupMetric = presentation.quotaItems.find((item) => item.key !== 'credits');
  assert.ok(groupMetric);
  assert.equal(groupMetric.left, 900);
  assert.equal(groupMetric.used, 100);
  assert.equal(groupMetric.percentage, 90);
  assert.equal(groupMetric.progressPercent, 90);
  assert.equal(groupMetric.quotaClass, 'high');
});

test('Qoder add-on credit package formats usedOfTotal with used credits instead of remaining', () => {
  const account: QoderAccount = {
    id: 'qoder-1',
    email: 'qoder@example.test',
    created_at: 1,
    last_used: 1,
    credits_used: 20,
    credits_total: 100,
    auth_credit_usage_raw: {
      addOnQuota: {
        total: 500,
        used: 120,
        remaining: 380,
      },
    },
  };

  const presentation = buildQoderAccountPresentation(account, t);
  const creditPackage = presentation.quotaItems.find((item) => item.key === 'credit_package');
  assert.ok(creditPackage);
  assert.equal(creditPackage.valueText, '120 / 500');
  assert.equal(creditPackage.used, 120);
  assert.equal(creditPackage.left, 380);
});
