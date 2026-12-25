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

test('classic sidebar keeps a single icon column when collapsed and fits six tools into three rows when expanded', () => {
  const stylesheet = postcss.parse(readFileSync(new URL('./layout.css', import.meta.url), 'utf8'));
  function styles(selector: string) {
    const values: Record<string, string> = {};
    stylesheet.walkRules(selector, (rule) => {
      rule.walkDecls((declaration) => { values[declaration.prop] = declaration.value; });
    });
    return values;
  }

  const classic = '.side-nav.side-nav-classic';
  const expanded = styles(`${classic}:not(.side-nav-classic-collapsed) .nav-bottom-actions`);
  assert.equal(styles('.nav-bottom-actions')['flex-direction'], 'column');
  assert.equal(expanded.display, 'grid');
  assert.equal(expanded['grid-template-columns'], 'repeat(2, minmax(0, 1fr))');
  assert.equal(styles(classic)['--side-nav-classic-nav-item-height-scaled'], 'calc(38px * var(--side-nav-classic-adaptive-scale))');
  assert.equal(expanded['--side-nav-classic-nav-item-height-scaled'], 'calc(36px * var(--side-nav-classic-adaptive-scale))');
});

test('classic sidebar synchronizes collapse transitions across rail, main wrapper, handle, and labels', () => {
  const stylesheet = postcss.parse(readFileSync(new URL('./layout.css', import.meta.url), 'utf8'));
  function styles(selector: string) {
    const values: Record<string, string> = {};
    stylesheet.walkRules(selector, (rule) => {
      rule.walkDecls((declaration) => { values[declaration.prop] = declaration.value; });
    });
    return values;
  }

  const classicContainer = styles('.app-container-side-nav-classic');
  assert.ok(classicContainer['--side-nav-classic-transition-duration']);
  assert.ok(classicContainer['--side-nav-classic-transition-easing']);

  const rail = styles('.side-nav.side-nav-classic');
  assert.equal(rail.contain, 'layout style');
  assert.match(rail.transition ?? '', /width\s+var\(--side-nav-classic-transition-duration\)\s+var\(--side-nav-classic-transition-easing\)/);

  const mainWrapper = styles('.app-container-side-nav-classic .main-wrapper');
  assert.equal(mainWrapper.transition, undefined);
  assert.match(
    styles('.app-container-side-nav-classic .main-wrapper.is-collapsing').animation ?? '',
    /main-wrapper-collapse-glide/,
  );
  assert.match(
    styles('.app-container-side-nav-classic .main-wrapper.is-expanding').animation ?? '',
    /main-wrapper-expand-glide/,
  );

  const handle = styles('.side-nav-classic-handle');
  assert.match(handle.transition ?? '', /transform\s+var\(--side-nav-classic-transition-duration/);

  const collapsedTitle = styles('.side-nav.side-nav-classic.side-nav-classic-collapsed .side-nav-brand-title');
  assert.equal(collapsedTitle.display, 'none');

  const collapsedText = styles('.side-nav.side-nav-classic.side-nav-classic-collapsed .nav-item-text');
  assert.equal(collapsedText.opacity, '0');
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
    styles('.app-container-windows.app-container-side-nav-classic')['--side-nav-classic-top-padding'],
    '40px',
  );
  assert.equal(
    styles('.app-container-windows > .main-wrapper')['margin-block-start'],
    'var(--windows-titlebar-height)',
  );
  assert.match(styles('.windows-window-titlebar').background ?? '', /var\(--primary\)/);
  assert.equal(styles('.windows-window-control')['-webkit-app-region'], 'no-drag');
  assert.match(
    styles('.app-container-windows .side-nav.side-nav-classic')['--side-nav-classic-top-padding-scaled'] ?? '',
    /max\(\s*38px/,
  );
  assert.equal(
    styles('.app-container-windows .side-nav:not(.side-nav-classic)').top,
    'calc(50% + var(--windows-titlebar-height) / 2)',
  );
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
