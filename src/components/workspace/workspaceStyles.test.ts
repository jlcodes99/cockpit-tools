import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import postcss from 'postcss';
import { BACKGROUND_TONES } from '../../utils/appBackground';

const load = (name: string) => postcss.parse(readFileSync(new URL(name, import.meta.url), 'utf8'));
const base = load('../../styles/base.css');
const workspace = load('workspace.css');
const settings = load('workspaceSettings.css');

function declarations(css: postcss.Root, selector: string) {
  const output: Record<string, string> = {};
  css.walkRules(rule => {
    if (rule.selectors.includes(selector) && rule.parent === css) {
      rule.walkDecls(entry => { output[entry.prop] = entry.value; });
    }
  });
  return output;
}

test('A single account keeps a regular card slot across platforms', () => {
  const accounts = load('features/accounts.css');
  const grid = '.app-container.workspace-shell :is(.accounts-grid, .codex-accounts-grid, .ghcp-accounts-grid):has(> [data-account-card])';
  assert.match(declarations(accounts, grid)['grid-template-columns'], /^repeat\(auto-fill,/);
  accounts.walkRules(rule => {
    if (rule.selector.includes('[data-account-card]:only-child')) {
      rule.walkDecls(/^(display|grid.*)$/, decl => assert.fail(decl.toString()));
    }
  });
});

test('the session index only reserves horizontal space when nested in the Codex action row', () => {
  const css = load('features/management.css');
  const index = declarations(css, '.workspace-session-index');
  assert.equal(index.flex, 'none');
  assert.equal(index['flex-wrap'], 'wrap');
  assert.equal(index.width, '100%');
  const row = declarations(css, '.workspace-shell .codex-session-manager__actions > .workspace-session-index');
  assert.equal(row.flex, '1 1 auto');
  assert.equal(row.width, 'min(100%, 412px)');
});

test('both provider layouts give the shortcut strip one horizontal row beside the instance picker', () => {
  const styles = load('features/management.css');
  const footer = '[data-workspace-ui] .codex-provider-card .codex-card-bottom';
  assert.equal(declarations(styles, footer).display, 'flex');
  assert.equal(declarations(styles, '.workspace-provider-commands').display, 'contents');
  const actions = declarations(styles, footer + ' .card-actions');
  assert.equal(actions['min-width'], '0');
  assert.equal(actions['flex-wrap'], 'nowrap');
  assert.equal(declarations(styles, '[data-workspace-ui] .codex-provider-reading-head').display, 'flex');
});

test('Skills and MCP keep wheel scrolling inside the matrix without shrinking the vault', () => {
  const tools = load('workspaceTools.css');
  const page = load('../../pages/ClientExtensionsPage.css');
  assert.equal(declarations(tools, '.workspace-shell .main-content.cx-page').flex, '1 1 0');
  assert.equal(declarations(page, '.cx-page.main-content')['min-height'], '0');
  assert.equal(declarations(page, '.cx-sheet').flex, '1');
  assert.equal(declarations(page, '.cx-sheet')['min-height'], '0');
  assert.equal(declarations(page, '.cx-sheet')['overflow-y'], 'auto');
  const scroll = declarations(page, '.cx-scroll');
  assert.equal(scroll.overflow, 'auto');
  assert.equal(scroll['overscroll-behavior'], undefined);
  assert.equal(scroll['overscroll-behavior-y'], undefined);
  assert.equal(scroll['overscroll-behavior-block'], undefined);
  assert.equal(scroll['overscroll-behavior-inline'], 'contain');
  assert.equal(declarations(tools, '.workspace-shell .main-content.two-factor-query-page').flex, '1 0 auto');
});

// Resolve the sRGB token mixes used on the opaque workbench and selected row.
function rgb(properties: Record<string, string>, token: string): number[] {
  const value = properties[token];
  if (/^#[a-f\d]{3}$/i.test(value)) return value.slice(1).split('').map(hex => parseInt(hex + hex, 16));
  if (/^#[a-f\d]{6}$/i.test(value)) return value.slice(1).match(/../g)!.map(hex => parseInt(hex, 16));
  const alias = /^var\((--[\w-]+)\)$/.exec(value);
  if (alias) return rgb(properties, alias[1]);
  const mix = /^color-mix\(in srgb, var\((--[\w-]+)\) (\d+)%, var\((--[\w-]+)\)\)$/.exec(value);
  assert.ok(mix, token + ' ' + value);
  const a = rgb(properties, mix[1]);
  const weight = Number(mix[2]) / 100;
  const b = rgb(properties, mix[3]);
  return a.map((channel, index) => channel * weight + b[index] * (1 - weight));
}

function luminance(channels: number[]) {
  return channels.map(value => value / 255)
    .map(c => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4)
    .reduce((sum, c, i) => sum + c * [.2126, .7152, .0722][i], 0);
}

test('the workbench keeps readable small text on paper, navigation and highlighted rows in each color pack', () => {
  const tinted = declarations(settings, '.workspace-settings.main-content:not([data-skin="default"], [data-skin="custom"])');
  const sample = declarations(settings, '.workspace-settings:not([data-skin="default"], [data-skin="custom"]) .settings-theme-sample[data-theme-preview]');
  assert.equal(sample['--settings-paper'], tinted['--settings-paper']);
  const themes = new Set(['']);
  base.walkRules(rule => {
    for (const selector of rule.selectors) {
      if (/^(?:html)?\[data-theme-color="[\w-]+"\]$/.test(selector)) themes.add(selector);
    }
  });
  assert.ok(themes.size >= 7);
  for (const theme of themes) {
    for (const dark of ['', '[data-theme="dark"]']) {
      const palette = {
        ...declarations(base, ':root'), ...declarations(base, dark),
        ...declarations(base, theme), ...declarations(base, theme + dark),
        ...declarations(workspace, '[data-workspace-ui]'),
        ...declarations(workspace, '[data-workspace-ui]' + dark),
        ...declarations(settings, '.workspace-settings.main-content'),
        ...(!theme ? declarations(settings, ':where(html[data-theme-color="default"]) .workspace-settings.main-content') : {}),
        ...(dark ? declarations(settings, dark + ' .workspace-settings.main-content') : {}),
        ...(theme.includes('oled') ? declarations(settings, theme + ' .workspace-settings.main-content') : {}),
      };
      const readable = (tokens: Record<string, string>, color: string, surface: string, skin = '') => {
        const a = luminance(rgb(tokens, color)) + .05;
        const b = luminance(rgb(tokens, surface)) + .05;
        const ratio = Math.max(a / b, b / a);
        assert.ok(ratio >= 4.5, [theme, dark, skin, color, surface, ratio.toFixed(2)].join(' '));
      };
      // Check the two ends of the strength slider, including the highest available tint.
      const fullTint = tinted['--settings-paper'].replace('calc(var(--settings-strength) * var(--settings-blend))', palette['--settings-blend']);
      for (const [skin, tone] of Object.entries({ default: '', ...BACKGROUND_TONES })) {
        const tokens = tone ? { ...palette, '--settings-skin': tone, '--settings-paper': fullTint } : palette;
        readable(tokens, '--settings-caption', '--settings-paper', skin);
        readable(tokens, '--settings-caption', '--settings-wash', skin);
        readable(tokens, '--settings-ink', '--settings-active', skin);
        readable(tokens, '--settings-ink', '--settings-paper', skin);
      }
      if (!dark) {
        for (const tone of ['--ws-body', '--ws-caption']) {
          for (const paper of ['--ws-paper', '--ws-ground', '--ws-active']) readable(palette, tone, paper);
        }
      }
      readable(palette, '--ws-on-brand', '--ws-brand');
      readable(palette, '--ws-instrument-text', '--ws-instrument');
      readable(palette, '--ws-signal', '--ws-instrument');
      for (const color of ['--ws-ink', '--ws-quiet', '--text-primary', '--text-positive', '--text-caution', '--text-negative']) {
        for (const surface of ['--ws-paper', '--ws-rail', '--ws-ground', '--ws-active']) {
          readable(palette, color, surface);
        }
      }
    }
  }
});

test('workspace styles stay scoped when the user turns them off', () => {
  const files = readdirSync(new URL('./', import.meta.url), { recursive: true, encoding: 'utf8' });
  for (const file of files.filter(name => name.endsWith('.css'))) {
    const css = load(file);
    css.walkRules(rule => {
      for (const selector of rule.selectors) {
        assert.match(selector, /workspace-|data-workspace-(?:ui|v2)/, file + ' ' + selector);
      }
    });
    css.walkDecls(entry => {
      assert.doesNotMatch(entry.value, /#[\da-f]{3,8}\b|rgba?\(/i, file + ' ' + entry.value);
    });
  }
});
