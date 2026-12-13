import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import postcss from 'postcss';

const source = readFileSync(new URL('./DashboardPage.tsx', import.meta.url), 'utf8');
const sheet = postcss.parse(readFileSync(new URL('./DashboardPage.css', import.meta.url), 'utf8'));

function styles(selector: string, media?: string) {
  const values: Record<string, string> = {};
  sheet.walkRules((rule) => {
    if (!rule.selectors.includes(selector)) return;
    const query = rule.parent?.type === 'atrule' ? rule.parent.params : undefined;
    if (query !== media) return;
    rule.walkDecls(({ prop, value }) => { values[prop] = value; });
  });
  return values;
}

test('collapsed dashboard headers do not stretch to the height of an expanded neighbor or a placeholder', () => {
  const row = '.cards-split-row';
  assert.equal(styles(row)['grid-template-columns'], 'repeat(2, minmax(0, 1fr))');
  assert.equal(styles(row, '(max-width: 1120px)')['grid-template-columns'], 'minmax(0, 1fr)');
  const collapsed = styles(`${row}:has(> .main-card-collapsed)`);
  assert.equal(collapsed['grid-template-columns'], 'minmax(0, 1fr)');
  assert.equal(collapsed['min-height'], '0');
  assert.equal(styles('.main-card-collapsed > .split-content').display, 'none');
  assert.equal(styles('.main-card-collapsed > .card-footer-action').display, 'none');
  assert.doesNotMatch(source, /main-card-placeholder/);
});

test('platform count tooltips name the destination of navigation without offering an account switch', () => {
  const stats = source.slice(source.indexOf('visibleDashboardEntryOrder.map('), source.indexOf('<DashboardAllAccounts'));
  assert.match(stats, /onClick=\{\(\) => navigateToPlatform\(platformId\)\}/);
  assert.match(stats, /title=\{group \? .*getPlatformLabel\(platformId, t\).* : label\}/);
  assert.doesNotMatch(stats, /dashboard\.switchTo/);
});
