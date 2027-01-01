import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import type { TimeBucketPoint } from '../../types/antigravityTokenUsage';

function bucket(index: number): TimeBucketPoint {
  const date = new Date(Date.UTC(2026, 0, 1 + index)).toISOString().slice(0, 10);
  const tokens = index === 1 ? 0 : 500;
  return {
    bucketKey: date, label: date.slice(5), startDate: date, endDate: date,
    exact: { totalTokens: tokens, inputTokens: tokens, outputTokens: 0,
      cacheReadTokens: 0, cacheWriteTokens: 0, thinkingTokens: 0 },
    estimatedCostUsd: tokens / 400, estimatedTotalTokens: 0,
    turnCount: tokens ? 1 : 0, conversationCount: tokens ? 1 : 0,
  };
}

function chart(size: number, width = 960) {
  const h = loadHookModule(new URL('./AntigravityUsageTrend.tsx', import.meta.url), {
    '../SingleSelectDropdown': { SingleSelectDropdown: () => null },
    'react-i18next': { useTranslation: () => ({
      t: (_: string, fallback: string) => fallback, i18n: { language: 'en' },
    }) },
  }, { ResizeObserver: class { observe() {} disconnect() {} } });
  let metric = 'totalTokens';
  const series = Array.from({ length: size }, (_, index) => bucket(index));
  const render = () => h.render(() => {
    const section = h.exports.AntigravityUsageTrend({ series, metric, onMetricChange: (next: string) => { metric = next; } });
    const ref = section.props.children[1].props.ref;
    if (ref) ref.current = { clientWidth: width };
    return section;
  });
  const svg = () => render().props.children[1].props.children[0].props;
  const markup = () => renderToStaticMarkup(render());
  const press = (key: string) => {
    let handled = false;
    svg().onKeyDown({ key, preventDefault() { handled = true; } });
    return handled;
  };
  return { render, svg, markup, press, series, close: h.unmount };
}

test('a single tab stop reaches zero-usage days, the last day and the first day', (t) => {
  const view = chart(30);
  t.after(view.close);
  assert.equal(view.markup().match(/tabindex="0"/gi)?.length, 1);
  view.svg().onFocus();
  assert.equal(view.press('ArrowRight'), true);
  assert.match(view.svg()['aria-valuetext'], /2026-01-02.*0/);
  view.press('End');
  view.press('ArrowRight');
  assert.equal(view.svg()['aria-valuenow'], 30);
  view.press('Home');
  view.press('ArrowLeft');
  assert.equal(view.svg()['aria-valuenow'], 1);
  assert.equal(view.press('Tab'), false);
  assert.equal(view.press('Escape'), true);
  assert.doesNotMatch(view.markup(), /__tooltip/);
});

test('the cost tooltip and accessible value use the active bucket, including sub-cent costs', (t) => {
  const view = chart(3);
  t.after(view.close);
  view.series[0].estimatedCostUsd = 0.0032;
  const picker = view.render().props.children[0].props.children[1].props;
  picker.onChange(picker.options.find((option: { label: string }) => option.label === 'API Equiv. Cost').value);
  view.svg().onFocus();
  assert.match(view.svg()['aria-valuetext'], /\$0\.0032/);
  assert.match(view.markup(), /__tooltip.*API Equiv\. Cost.*\$0\.0032/);
  view.press('ArrowRight');
  assert.match(view.svg()['aria-valuetext'], /\$0\.00$/);
  view.svg().onBlur();
  assert.doesNotMatch(view.markup(), /__tooltip/);
});

test('empty, single, and dense series have finite positions and keep both axis endpoints', (t) => {
  for (const count of [0, 1, 31, 365]) {
    const view = chart(count);
    t.after(view.close);
    const html = view.markup();
    assert.doesNotMatch(html, /NaN|Infinity/);
    if (!count) {
      assert.doesNotMatch(html, /<svg/);
      continue;
    }
    const labels = [...html.matchAll(/__axis-label"[^>]*>([^<]+)</g)].map((match) => match[1]);
    assert.equal(labels[0], view.series[0].label);
    assert.equal(labels[labels.length - 1], view.series[count - 1].label);
    assert.ok(labels.length <= 7);
    assert.ok((html.match(/<circle/g) ?? []).length <= 32);
  }
});

test('weekly ticks leave space for date ranges after snapping to a real bucket', (t) => {
  const view = chart(11, 678);
  t.after(view.close);
  const positions = [...view.markup().matchAll(/__axis-label"[^>]* x="([\d.]+)"/g)]
    .map((match) => Number(match[1]));
  assert.ok(positions.length > 1);
  for (let i = 1; i < positions.length; i++) {
    assert.ok(positions[i] - positions[i - 1] >= 80);
  }
});

test('a single zero bucket still shows a point and an unknown hour is not labelled midnight', (t) => {
  const view = chart(1, 320);
  t.after(view.close);
  view.series[0] = { ...bucket(1), bucketKey: '2026-01-02T~', label: '—' };
  assert.match(view.markup(), /<circle/);
  view.svg().onFocus();
  assert.match(view.svg()['aria-valuetext'], /Time not recorded.*0/);
  assert.match(view.markup(), /__tooltip.*Time not recorded/);
  assert.equal(view.press('End'), true);
  assert.equal(view.svg()['aria-valuenow'], 1);
});
