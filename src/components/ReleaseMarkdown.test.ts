import assert from 'node:assert/strict';
import test from 'node:test';
import * as React from 'react';
import * as jsxRuntime from 'react/jsx-runtime';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

function render(markdown: string) {
  const opened: string[] = [];
  const clicks: Array<(event: { preventDefault(): void }) => void> = [];
  const component = loadHookModule(new URL('./ReleaseMarkdown.tsx', import.meta.url), {
    react: React,
    'react/jsx-runtime': {
      ...jsxRuntime,
      jsx(type: React.ElementType, props: React.ComponentProps<'a'>, key?: string) {
        if (type === 'a' && props.onClick) clicks.push(props.onClick as typeof clicks[number]);
        return jsxRuntime.jsx(type, props, key);
      },
    },
    'react-i18next': { useTranslation: () => ({ t: () => '修复' }) },
    '@tauri-apps/plugin-opener': { async openUrl(url: string) { opened.push(url); } },
  });
  const html = renderToStaticMarkup(React.createElement(component.exports.ReleaseMarkdown, { markdown }));
  return { html, opened, clicks };
}

test('release notes show the PR number and send the original URL to the browser', () => {
  const url = 'https://github.com/jlcodes99/cockpit-tools/pull/3928';
  const { html, clicks, opened } = render(`### Fixed\n\n- 修复因 [#3928](${url}) 引起的问题`);
  assert.match(html, /<h3>修复<\/h3>/);
  assert.match(html, /<li>修复因 <a [^>]+>#3928<\/a> 引起的问题<\/li>/);
  assert.deepEqual(opened, []);
  let prevented = false;
  clicks[0]({ preventDefault() { prevented = true; } });
  assert.ok(prevented);
  assert.deepEqual(opened, [url]);
});

test('render Markdown blocks without executing HTML or activating non-web links', () => {
  const { html, clicks } = render([
    '**bold** *italic* `code`', '', '> quote', '', '---', '', '1. first', '   - nested',
    '', '```', '[literal](https://example.org)', '```', '',
    '[bad](javascript:alert) [file](file:///tmp/local) <script>alert(1)</script>',
  ].join('\n'));
  for (const tag of ['strong', 'em', 'code', 'blockquote', 'hr', 'ol', 'ul', 'pre']) {
    assert.ok(html.includes('<' + tag), html);
  }
  assert.match(html, /\[literal\]/);
  assert.doesNotMatch(html, /<script|<a /);
  assert.equal(clicks.length, 0);
});
