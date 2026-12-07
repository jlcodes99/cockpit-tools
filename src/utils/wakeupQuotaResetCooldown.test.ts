import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync, readdirSync } from 'node:fs';
import { normalizeQuotaResetCooldownMinutes, isValidQuotaResetCooldownMinutes } from './wakeupQuotaResetCooldown';

test('ordinary quota reset cooldown retains valid i32 minutes and defaults old or invalid values to ten', () => {
  for (const value of [10, 11, 60, 2147483647]) {
    assert.equal(isValidQuotaResetCooldownMinutes(value), true);
    assert.equal(normalizeQuotaResetCooldownMinutes(value), value);
  }
  for (const value of [undefined, null, '60', '', -1, 0, 9, 10.5, 2147483648, Infinity, NaN]) {
    assert.equal(isValidQuotaResetCooldownMinutes(value), false);
    assert.equal(normalizeQuotaResetCooldownMinutes(value), 10);
  }
});

test('every locale includes the cooldown field, validation and saved summary placeholders', () => {
  const locales = new URL('../locales/', import.meta.url);
  for (const file of readdirSync(locales).filter((name) => name.endsWith('.json'))) {
    const { wakeup } = JSON.parse(readFileSync(new URL(file, locales), 'utf8'));
    assert.ok(wakeup.form.quotaResetCooldownLabel, file);
    assert.match(wakeup.form.quotaResetCooldownHint, /\{\{min\}\}/, file);
    assert.match(wakeup.form.quotaResetCooldownInvalid, /\{\{min\}\}.*\{\{max\}\}/, file);
    assert.match(wakeup.format.quotaResetCooldown, /\{\{minutes\}\}/, file);
  }
});
