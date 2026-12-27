import type { JumpTarget } from './WorkspaceJump';
import { workspaceQuery } from './workspaceNavigation';

export type VisitScope = 'local' | 'remote';
type Visit = { score: number; time: number };
type Visits = ReadonlyMap<string, Visit>;
const day = 86_400_000;
const memory = new Map<VisitScope, Visits>();
const storageKey = (scope: VisitScope) => 'agtools.workspace.visits.v1.' + scope;

// Only fixed navigation keys cross the storage boundary. Never persist a search,
// an account, translated labels, custom platform names or connection details.
function isDestination(id: string) {
  return id !== 'search-accounts' && !id.includes('plugin:') && /^[\w.-]+(?::[\w.-]+)?$/.test(id);
}

export function workspaceVisits(scope: VisitScope): Visits {
  const saved = memory.get(scope);
  if (saved) return saved;
  const entries = new Map<string, Visit>();
  try {
    const data = JSON.parse(globalThis.localStorage?.getItem(storageKey(scope)) || '[]');
    if (Array.isArray(data)) {
      for (const row of data) {
        if (!Array.isArray(row)) continue;
        const [id, score, time] = row;
        if (typeof id === 'string' && isDestination(id) && Number.isFinite(score) && score > 0 &&
            Number.isSafeInteger(time) && time > 0) entries.set(id, { score, time });
      }
    }
  } catch {
    console.warn('[Workspace] Could not read local navigation history');
  }
  memory.set(scope, entries);
  return entries;
}

// Two weeks without another visit halve the weight of each previous selection.
function weight(visit: Visit | undefined, now: number) {
  return visit ? visit.score * 2 ** (-Math.max(0, now - visit.time) / (14 * day)) : 0;
}

export function recordWorkspaceVisit(scope: VisitScope, id: string, now = Date.now()) {
  if (!isDestination(id)) return;
  const entries = new Map(workspaceVisits(scope));
  entries.set(id, { score: weight(entries.get(id), now) + 1, time: now });
  memory.set(scope, entries);
  // Superseded writes are skipped. Storage failures must not block navigation.
  setTimeout(() => {
    if (memory.get(scope) !== entries) return;
    try {
      const data = Array.from(entries, ([key, value]) => [key, value.score, value.time]);
      globalThis.localStorage?.setItem(storageKey(scope), JSON.stringify(data));
    } catch {
      console.warn('[Workspace] Navigation history is available only in this window');
    }
  }, 0);
}

export type JumpSection = 'frequent' | 'recent' | 'currentPage' | 'allDestinations';
export function rankWorkspaceTargets(targets: JumpTarget[], query: string, visits: Visits, now: number) {
  const search = query.trim().toLowerCase();
  const headings = new Map<string, JumpSection>();
  const scores = (item: JumpTarget) => weight(visits.get(item.id), now);
  if (search) {
    const matches = workspaceQuery(search);
    const relevance = (item: JumpTarget) => {
      const label = item.label.toLowerCase();
      if (label === search) return 4;
      if (label.startsWith(search)) return 3;
      if (matches([label])) return 2;
      return matches([label, ...(item.terms ?? [])]) ? 1 : 0;
    };
    const results = targets.filter(item => matches([item.label, item.group, ...(item.terms ?? [])]))
      .map(item => ({ item, rank: relevance(item), score: scores(item) }))
      .sort((a, b) => b.rank - a.rank || b.score - a.score)
      .map(({ item }) => item);
    return { results, headings };
  }

  const used = targets.filter(item => visits.has(item.id));
  const recentFirst = (a: JumpTarget, b: JumpTarget) => visits.get(b.id)!.time - visits.get(a.id)!.time;
  const frequent = used.filter(item => scores(item) >= 1.5)
    .sort((a, b) => scores(b) - scores(a) || recentFirst(a, b)).slice(0, 3);
  const recent = used.filter(item => !frequent.includes(item) && now - visits.get(item.id)!.time <= 14 * day)
    .sort(recentFirst).slice(0, 3);
  const promoted = new Set([...frequent, ...recent]);
  const remaining = targets.filter(item => !item.searchOnly && !promoted.has(item));
  if (frequent.length) headings.set(frequent[0].id, 'frequent');
  if (recent.length) headings.set(recent[0].id, 'recent');
  if (promoted.size && remaining.length) {
    headings.set(remaining[0].id, remaining[0].currentPage ? 'currentPage' : 'allDestinations');
    const firstOther = remaining.find(item => !item.currentPage);
    if (firstOther) headings.set(firstOther.id, 'allDestinations');
  }
  return { results: [...frequent, ...recent, ...remaining], headings };
}
