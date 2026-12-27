import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import zh from '../../locales/zh-CN.json';
import type { ForecastDay } from '../../utils/antigravityQuotaForecast';

const at = (day: number, hour = 0) => new Date(2026, 11, 27 + day, hour).getTime();
const accounts = [{ id: 'one', email: 'long-private-user@example.test', quota: { subscription_tier: 'g1-pro-tier' } }];

async function report(demand: number | null, confirmed: number) {
  const i18n = createInstance();
  await i18n.init({ lng: 'zh-CN', resources: { 'zh-CN': { translation: zh } } });
  let privacy = true;
  const hook = loadHookModule(new URL('./AntigravityQuotaForecast.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ i18n, t: i18n.t.bind(i18n) }) },
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => privacy ? '1' : '0' },
  });
  const days = Array.from({ length: 14 }, (_, n): ForecastDay => {
    const period = {
      from: at(n), to: at(n + 1), expected: demand, covered: confirmed ? demand : null,
      status: confirmed && demand ? 'covered' as const : 'unknown' as const,
    };
    return {
      ...period,
      slots: [period],
      resets: n <= 1 ? [{ accountId: 'one', at: at(n, n ? 11 : 5), kind: n ? 'weekly' : 'short' }] : [],
      contributions: demand && confirmed ? new Map([['one', demand]]) : new Map(),
    };
  });
  const forecast = { dailyDemand: demand, days, confirmedAccounts: confirmed, unconfirmedAccounts: false };
  hook.render(() => hook.exports.AntigravityQuotaForecast({ forecast, accounts }));
  const markup = () => renderToStaticMarkup(hook.flush());
  const findPart = (part: string) => hook.flush().props.children.find((node: any) =>
    node?.props?.className === 'ag-quota-forecast__' + part);
  const buttons = () => findPart('days').props.children.map((node: any) => node.props);
  const method = () => findPart('legend').props.children.find((node: any) => node.type === 'button').props;
  const detail = () => renderToStaticMarkup(findPart('detail'));
  return { days, markup, buttons, method, detail, note: () => findPart('note').props,
    close: hook.unmount, reveal: () => { privacy = false; } };
}

test('with no history, the agenda retains all future resets, masked identities and plan badges without empty periods', async t => {
  const view = await report(null, 1);
  t.after(view.close);
  const html = view.markup();
  assert.match(html, /暂时无法估算覆盖量/);
  assert.match(html, /12月27日.*05:00.*5 小时配额重置.*12月28日.*11:00.*周配额重置/);
  assert.equal(html.match(/antigravity-account-plan-badge/g)?.length, 2);
  assert.doesNotMatch(html, /ag-quota-forecast__(days|slots|totals)|long-private-user|example\.test|—|NaN/);
  view.reveal();
  assert.match(view.markup(), /long-private-user@example\.test/);
});

test('when coverage cannot be established, demand is kept without zero-filled bars', async t => {
  const view = await report(50_000, 0);
  t.after(view.close);
  assert.match(view.markup(), /今日剩余时段需求.*5\.0 万.*预计每日需求/);
  assert.doesNotMatch(view.markup(), /ag-quota-forecast__days|NaN|Infinity/);
});

test('covered periods show one amount and the estimation method stays available on demand', async t => {
  const view = await report(80_000, 1);
  t.after(view.close);
  assert.match(view.markup(), /配额充足.*14天/);
  assert.doesNotMatch(view.detail(), /预计可覆盖|已知可覆盖|ag-quota-forecast__exception/);
  assert.match(view.detail(), /预计需求.*8\.0 万/);
  assert.equal(view.method()['aria-expanded'], false);
  assert.equal(view.note().hidden, true);
  view.method().onClick();
  assert.equal(view.method()['aria-expanded'], true);
  assert.equal(view.note().hidden, false);
  assert.match(view.note().children, /按本地时间/);
});

test('the strip separates gaps from unknown resets and only shows coverage supported by readings', async t => {
  const view = await report(80_000, 1);
  t.after(view.close);
  const [today, partial, unknown] = view.days;
  Object.assign(today, { status: 'gap', covered: 40_000 });
  Object.assign(today.slots[0], { status: 'gap', covered: 40_000 });
  Object.assign(partial, { status: 'unknown', covered: 20_000 });
  Object.assign(unknown, { status: 'unknown', covered: 0, contributions: new Map() });
  assert.match(view.markup(), /配额充足.*11天.*预计有缺口.*1天.*后续配额未知.*2天/);
  assert.match(view.detail(), /预计有缺口.*预计可覆盖.*4\.0 万.*预计需求.*8\.0 万/);
  assert.match(view.detail(), /ag-quota-forecast__exception.*预计可覆盖 4\.0 万/);
  view.buttons()[1].onClick();
  assert.match(view.detail(), /后续配额未知.*已知可覆盖.*2\.0 万/);
  assert.match(view.buttons()[1]['aria-label'], /已知可覆盖 20,000/);
  view.buttons()[2].onClick();
  assert.match(view.detail(), /后续配额未知.*预计需求.*8\.0 万/);
  assert.doesNotMatch(view.detail(), /可覆盖|预计有缺口|分担/);
  assert.doesNotMatch(view.buttons()[2]['aria-label'], /可覆盖 0/);
});

test('the date strip supports selection across a year boundary and access to the detailed daily readings', async t => {
  const view = await report(80_000, 1);
  t.after(view.close);
  assert.equal(view.buttons().length, 14);
  assert.match(view.markup(), /今日分时预测.*5 小时配额重置.*各账号预计分担/);
  assert.doesNotMatch(view.markup(), /周配额重置|long-private-user|NaN|Infinity/);
  view.buttons()[1].onClick();
  assert.match(view.markup(), /周配额重置/);
  assert.doesNotMatch(view.markup(), /今日分时预测|5 小时配额重置/);
  assert.equal(view.buttons()[1]['aria-pressed'], true);
  const press = (index: number, key: string) => view.buttons()[index].onKeyDown({
    key, preventDefault() {}, currentTarget: {},
  });
  press(1, 'End');
  assert.equal(view.buttons()[13].tabIndex, 0);
  assert.match(view.buttons()[13]['aria-label'], /1月9日/);
  press(13, 'ArrowLeft');
  assert.equal(view.buttons()[12].tabIndex, 0);
  press(12, 'Home');
  assert.equal(view.buttons()[0]['aria-current'], 'date');
  assert.equal(view.buttons()[0]['aria-pressed'], true);
});
