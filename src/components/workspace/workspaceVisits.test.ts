import assert from 'node:assert/strict';
import test from 'node:test';
import type { JumpTarget } from './WorkspaceJump';
import { rankWorkspaceTargets, recordWorkspaceVisit, workspaceVisits } from './workspaceVisits';

const day = 86_400_000;
const now = 1_800_000_000_000;
const item = (id: string, label: string, group: string, extra: Partial<JumpTarget> = {}): JumpTarget =>
  ({ id, label, group, icon: null, open() {}, ...extra });
const overview = item('codex_api_service:overview', 'Service overview', 'API service', { currentPage: true });
const keys = item('codex_api_service:keys', 'Client keys', 'API service', { searchOnly: true });
const session = item('codex:sessions', 'Sessions', 'Codex');
const settings = item('settings', 'Settings', 'Cockpit Tools');
const home = item('home', 'Workspace', 'Cockpit Tools');
const targets = [overview, home, settings, session, keys];

test('frequent and recent shortcuts are unique and only promote destinations still available', () => {
  const visits = new Map([
    [keys.id, { score: 5, time: now - day }],
    [session.id, { score: 3, time: now }],
    [settings.id, { score: 1, time: now }],
    ['missing', { score: 60, time: now }],
    [home.id, { score: 12, time: now - 120 * day }],
  ]);
  const ranked = rankWorkspaceTargets(targets, '', visits, now);
  assert.deepEqual(ranked.results, [keys, session, settings, overview, home]);
  assert.deepEqual([...ranked.headings], [
    [keys.id, 'frequent'], [settings.id, 'recent'], [overview.id, 'currentPage'], [home.id, 'allDestinations'],
  ]);
  assert.deepEqual(rankWorkspaceTargets(targets, '', visits, now + day * 120).results, targets.slice(0, 4));
  assert.deepEqual(rankWorkspaceTargets(targets, '', new Map(), now).results, targets.slice(0, 4));
  assert.deepEqual(rankWorkspaceTargets([settings, home], '', visits, now).results, [settings, home]);
});

test('exact label outranks popularity, ties favor recent frequent use, word order and case do not matter', () => {
  const peers = item('other:sessions', 'Sessions', 'Other');
  const prefix = item('projects', 'Sessions in projects', 'Project');
  const grouped = item('session-list', 'Monitoring', 'Sessions');
  const choices = [prefix, grouped, session, peers, keys];
  const visits = new Map([
    [prefix.id, { score: 100, time: now }],
    [grouped.id, { score: 120, time: now }],
    [peers.id, { score: 4, time: now }],
    [session.id, { score: 6, time: now - 28 * day }],
  ]);
  assert.deepEqual(rankWorkspaceTargets(choices, 'sessions', visits, now).results, [peers, session, prefix, grouped]);
  assert.deepEqual(rankWorkspaceTargets(choices, '  keYs  api  ', visits, now).results, [keys]);
  assert.deepEqual(rankWorkspaceTargets(choices, 'nonsense', visits, now).results, []);
});

test('history stores only feature IDs, separates local and remote and leaves open snapshots unchanged', async t => {
  const saved = new Map<string, string>();
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: (key: string) => saved.get(key) ?? null,
    setItem: (key: string, raw: string) => saved.set(key, raw),
  } });
  t.after(() => {
    if (descriptor) Object.defineProperty(globalThis, 'localStorage', descriptor);
    else Reflect.deleteProperty(globalThis, 'localStorage');
  });
  const initial = workspaceVisits('local');
  for (const id of ['search-accounts', 'name@example.test', 'codex:plugin:foo']) recordWorkspaceVisit('local', id);
  recordWorkspaceVisit('local', keys.id, now - day * 14);
  recordWorkspaceVisit('local', keys.id, now);
  recordWorkspaceVisit('remote', settings.id, now);
  assert.equal(initial.size, 0);
  assert.equal(workspaceVisits('local').get(keys.id)?.score, 1.5);
  assert.deepEqual([...workspaceVisits('remote').keys()], [settings.id]);
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.equal(saved.size, 2);
  assert.deepEqual([...saved.values()].map(row => JSON.parse(row)), [
    [[keys.id, 1.5, now]], [[settings.id, 1, now]],
  ]);
});

test('a long history reserves at most three frequent and three recent slots', () => {
  const many = Array.from({ length: 18 }, (_, i) => item('tab-' + i, String(i), 'Group'));
  const visits = new Map(many.map((target, i) => [target.id, { time: now - i, score: i % 2 ? 2 : 1 }]));
  const ranked = rankWorkspaceTargets(many, '', visits, now);
  assert.deepEqual(ranked.results.slice(0, 6).map(row => row.label), ['1', '3', '5', '0', '2', '4']);
  assert.equal(new Set(ranked.results).size, many.length);
  assert.equal(ranked.headings.get(ranked.results[6].id), 'allDestinations');
});
