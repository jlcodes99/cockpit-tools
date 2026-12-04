import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import postcss from 'postcss';

test('the floating sidebar uses theme colors for the selected item', () => {
  const stylesheet = postcss.parse(readFileSync(new URL('./layout.css', import.meta.url), 'utf8'));
  const colors: Record<string, string> = {};
  stylesheet.walkRules('.nav-item.active', (rule) => {
    rule.walkDecls(/^(background|color)$/, (declaration) => {
      colors[declaration.prop] = declaration.value;
    });
  });

  assert.deepEqual(colors, { background: 'var(--text-primary)', color: 'var(--bg-primary)' });
});
