import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createInstance } from 'i18next';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import english from '../locales/en-US.json';
import { getDisplayGroups } from '../services/groupService';
import type { Account, ModelQuota, QuotaData } from '../types/account';
import { buildAntigravityCompactQuotas } from './antigravityCompactQuota';

const model = (name: string, percentage: number, display_name?: string): ModelQuota =>
  ({ name, percentage, display_name, reset_time: '' });

function account(id: string, models: ModelQuota[], extra: Partial<QuotaData> = {}): Account {
  return {
    id, email: `${id}@example.com`, created_at: 0, last_used: 0,
    token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: '' },
    quota: { models, last_updated: 0, ...extra },
  };
}

test('compact cards keep reported pool windows together and expose new pools in the legend', async () => {
  const paid = account('paid', [
    model('gemini-5h', 16), model('gemini-weekly', 82), model('gemini:weekly', 82),
    model('gemini-3.1-pro-high', 99), model('gemini-carbon-wtu-weekly', 0),
  ], { quota_summary_groups: [{
    id: 'neon', name: 'Neon Preview', windows: [
      { id: 'neon-5h', period: '5h', percentage: 9 },
      { id: 'neon-weekly', period: 'weekly', percentage: 71 },
    ],
  }] });
  const free = account('free', [], { subscription_tier: 'FREE', quota_summary_groups: [{
    id: 'gemini', name: 'Gemini', windows: [
      { id: 'gemini-5h', period: '5h', percentage: 59 },
      { id: 'gemini-weekly', period: 'weekly', percentage: 31 },
    ],
  }] });
  const { legend, byAccount } = buildAntigravityCompactQuotas([paid, free], await getDisplayGroups());
  assert.deepEqual([...legend.values()], ['Gemini', 'Gemini 4 Carbon', 'Neon Preview']);
  const paidGroups = byAccount.get('paid')!;
  assert.deepEqual([...paidGroups.values()].flat().map(({ label, percentage }) => [label, percentage]), [
    ['Gemini (5h)', 16], ['Gemini (Weekly)', 82], ['Gemini 4 Carbon (Weekly)', 0],
    ['Neon Preview (5h)', 9], ['Neon Preview (Weekly)', 71],
  ]);
  assert.deepEqual(paidGroups.get('pool:neon')?.map(item => item.percentage), [9, 71]);
  assert.equal(paidGroups.get('g4_carbon')?.[0].percentage, 0);
  assert.deepEqual([...byAccount.get('free')!.values()].flat().map(item => item.key), ['gemini:weekly']);
});

test('model-only snapshots retain model labels, individual readings and the configured group ID', async () => {
  const models = [
    model('gemini-3.1-pro-high', 80, 'Pro High'), model('gemini-3.1-pro-low', 20, 'Pro Low'),
    model('new-model', 0, 'New Model'),
  ];
  const { legend, byAccount } = buildAntigravityCompactQuotas([
    account('legacy', models), account('summary-failed', models, { quota_summary_stale: true }),
    account('cached', models, { quota_data_stale: true }),
  ], await getDisplayGroups());
  assert.deepEqual([...legend.values()], ['Gemini Pro', 'New Model']);
  for (const [id, groups] of byAccount) {
    assert.deepEqual(groups.get('g3_pro')?.map(({ label, percentage }) => [label, percentage]), [
      ['Pro High', 80], ['Pro Low', 20],
    ]);
    assert.equal(groups.get('model:new-model')?.[0].percentage, 0);
    assert.equal(Boolean(groups.get('g3_pro')?.[0].stale), id === 'cached');
  }
});

test('compact quota text distinguishes empty, hidden, exhausted, blocked and cached readings', async () => {
  const weekly = { ...model('3p-weekly', 0), summary_exhausted: true };
  const models = [model('3p-5h', 63), weekly, model('gemini-weekly', 41)];
  const { byAccount } = buildAntigravityCompactQuotas([
    account('paid', models), account('cached', models, { quota_summary_stale: true }), account('empty', []),
  ], await getDisplayGroups());
  const t = await createInstance().init({ lng: 'en', resources: { en: { translation: english } } });
  const { exports } = loadHookModule(new URL('../components/antigravity/AntigravityCompactQuotas.tsx', import.meta.url), {
    '../../styles/CompactView.module.css': { default: {} },
  });
  function render(accountId: string, visible: string[]) {
    const groups = visible.map(id => ({ id, color: 'blue' }));
    return renderToStaticMarkup(createElement(exports.AntigravityCompactQuotas, { groups, items: byAccount.get(accountId), t }));
  }
  const paid = render('paid', ['family:Gemini', 'claude_45']);
  assert.match(paid, /Gemini \(Weekly\)<\/span>41% left.*Claude \(5h\)<\/span>—.*Claude \(Weekly\)<\/span>0% left/);
  assert.match(paid, /Weekly limit reached/);
  assert.doesNotMatch(paid, /63%|Gemini \(5h\)/);
  assert.doesNotMatch(render('paid', ['family:Gemini']), /Claude|0% left/);
  assert.doesNotMatch(render('paid', []), /%|No quota data/);
  assert.match(render('empty', []), />No quota data</);
  const cached = render('cached', ['claude_45']);
  assert.match(cached, /63% left/);
  assert.match(cached, /showing the last successful data/);
});
