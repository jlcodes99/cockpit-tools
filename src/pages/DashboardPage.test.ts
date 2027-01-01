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

test('directory previews keep their fold controls while the workbench owns navigation and account actions', () => {
  assert.equal(styles('.main-card-collapsed > .split-content').display, 'none');
  assert.equal(styles('.main-card-collapsed > .card-footer-action').display, 'none');
  assert.match(source, /<WorkspaceHome/);
  assert.doesNotMatch(source, /className="stats-row"|DashboardAllAccounts|main-card-placeholder/);
});
