import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import postcss from 'postcss';

test('sidebar leaves a bounded, independently scrollable region for extra platforms', () => {
  const sheet = postcss.parse(readFileSync(new URL('../components/workspace/features/rail.css', import.meta.url), 'utf8'));
  const styles: Record<string, string> = {};
  sheet.walkRules('.workspace-rail-scroll', rule => {
    if (rule.parent?.type !== 'root') return;
    rule.walkDecls(d => { styles[d.prop] = d.value; });
  });
  assert.equal(styles.overflow, 'hidden auto');
  assert.equal(styles.flex, '1 1 auto');
  assert.equal(styles['overscroll-behavior'], 'contain');
  assert.doesNotMatch(sheet.toString(), /--side-nav-classic|transform:\s*scale/);
});

test('windows custom header blends into background and clears main content below titlebar', () => {
  const stylesheet = postcss.parse(readFileSync(new URL('./layout.css', import.meta.url), 'utf8'));
  function styles(selector: string) {
    const values: Record<string, string> = {};
    stylesheet.walkRules(selector, (rule) => {
      rule.walkDecls((declaration) => { values[declaration.prop] = declaration.value; });
    });
    return values;
  }

  assert.equal(styles('.app-container-windows')['--windows-titlebar-height'], '34px');
  assert.equal(
    styles('.app-container-windows > .main-wrapper')['margin-block-start'],
    'var(--windows-titlebar-height)',
  );
  assert.match(styles('.windows-window-titlebar').background ?? '', /var\(--primary\)/);
  assert.equal(styles('.windows-window-control')['-webkit-app-region'], 'no-drag');
});

test('Antigravity tables keep horizontal scrolling without changing gutter height when the overlay attaches', () => {
  const sheet = postcss.parse(readFileSync(new URL('./pages/antigravity-token-usage.css', import.meta.url), 'utf8'));
  const props = (selector: string) => {
    const values: Record<string, string> = {};
    sheet.walkRules(selector, rule => {
      rule.walkDecls(decl => { values[decl.prop] = decl.value; });
    });
    return values;
  };
  assert.equal(props('.ag-token-table-wrap')['overflow-x'], 'auto');
  const gutter = ' .ag-token-usage-panel .ag-token-table-wrap::-webkit-scrollbar';
  assert.equal(props('body:has(> .app-scrollbars)' + gutter).height, '0');
  assert.equal(props(gutter.trim()).height, undefined, 'retain the native scrollbar without the app overlay');
});

test('long account identities shrink inside the pool health list and keep row actions visible', () => {
  const sheet = postcss.parse(readFileSync(new URL('../components/CodexAccountPoolHealthModal.css', import.meta.url), 'utf8'));
  const styles = new Map<string, string>();
  sheet.walkRules(rule => {
    rule.walkDecls(decl => { styles.set(rule.selector + ':' + decl.prop, decl.value); });
  });
  assert.equal(styles.get('.codex-account-pool-health-list:grid-template-columns'), 'minmax(0, 1fr)');
  assert.equal(styles.get('.codex-account-pool-health-item-identity strong:text-overflow'), 'ellipsis');
  assert.equal(styles.get('.codex-account-pool-health-item-primary > .btn:flex-shrink'), '0');
});

test('platform icons and labels stay in their columns when the expand button is absent', () => {
  const sheet = postcss.parse(readFileSync(new URL('./components.css', import.meta.url), 'utf8'));
  const styles = new Map<string, string>();
  sheet.walkRules(rule => {
    if (rule.parent !== sheet) return;
    rule.walkDecls(decl => { styles.set(rule.selector + ':' + decl.prop, decl.value); });
  });
  assert.equal(styles.get('.platform-layout-main:display'), 'grid');
  const areas = styles.get('.platform-layout-main:grid-template-areas')?.replace(/["']/g, '').split(/\s+/);
  assert.deepEqual(areas, ['drag-trigger', 'expand-trigger', 'icon', 'name'].map(
    part => styles.get('.platform-layout-' + part + ':grid-area'),
  ));
  assert.equal(styles.get('.platform-layout-name:text-overflow'), 'ellipsis');
  assert.match(styles.get('.platform-layout-controls-grid.is-child-grid:grid-template-columns') ?? '',
    /^repeat\(4, .+\) \S+ \S+$/, 'four child settings and two actions need six columns');
});

test('the workspace centers the whole promo banner in the main column', () => {
  const styles: Record<string, string> = {};
  for (const [file, selector] of [['../App.css', '.global-promo-center'],
    ['../components/workspace/workspace.css', '.workspace-shell .global-promo-center']]) {
    const sheet = postcss.parse(readFileSync(new URL(file, import.meta.url), 'utf8'));
    sheet.walkRules(selector, rule => {
      if (rule.parent === sheet) rule.walkDecls(decl => { styles[decl.prop] = decl.value; });
    });
  }
  assert.equal(styles['align-self'], 'center');
  assert.equal(styles.width, 'fit-content');
});
