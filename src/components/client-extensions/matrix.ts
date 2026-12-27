import type { PlatformId } from '../../types/platform';
import type {
  ExtensionClientTarget,
  McpServerSpec,
  McpSnapshot,
  McpTargetPlacement,
  SkillsSnapshot,
  SkillTargetPlacement,
  SyncMcpRequest,
  SyncSkillRequest,
  UnifiedMcpEntry,
  UnifiedSkillEntry,
} from '../../types/clientExtensions';
import { COCKPIT_LIBRARY_SOURCE } from '../../types/clientExtensions';

export type Kind = 'mcp' | 'skills';
export type Target = ExtensionClientTarget;
export type Snapshot = McpSnapshot | SkillsSnapshot;
export type Entry = UnifiedMcpEntry | UnifiedSkillEntry;
export type Placement = McpTargetPlacement | SkillTargetPlacement;

export interface Row {
  id: string;
  title: string;
  entry: Entry;
  sites: Map<string, Placement>;
  activeCount: number;
  platformCount: number;
  differs: boolean;
  search: string;
}
export interface Column {
  key: string;
  title: string;
  targets: Target[];
  detected: boolean;
}
export interface ColumnsLayout {
  hidden: string[];
  pinned: string[];
}

export function readLayout(raw: string | null): ColumnsLayout | null {
  if (raw) {
    try {
      const value = JSON.parse(raw);
      if (
        ['hidden', 'pinned'].every(
          (k) => Array.isArray(value?.[k]) && value[k].every((v: unknown) => typeof v === 'string'),
        )
      ) {
        return { hidden: value.hidden, pinned: value.pinned };
      }
    } catch {
      /* A damaged display preference must not hide the inventory. */
    }
  }
  return null;
}

export const platformAliases: Record<string, PlatformId> = {
  claude_code: 'claude_manager',
  claude_desktop: 'claude_manager',
  gemini_cli: 'gemini_desktop',
  vscode: 'github-copilot',
  copilot_cli: 'github-copilot',
  ag_legacy: 'antigravity',
  ag_cli: 'antigravity',
  ag_legacy_config: 'antigravity',
  codex_system: 'codex',
};

interface MenuEntry {
  targetPlatformId: string | null;
  platformIds: readonly string[];
}

/** A grouped shortcut represents its default client. Individually placed children
 * keep their own slots. Children without a separate slot follow the group. */
export function menuOrder(sidebar: MenuEntry[], more: MenuEntry[]): string[] {
  const entries = [...sidebar, ...more];
  const explicit = new Set(entries.map((entry) => entry.targetPlatformId));
  const ordered = new Set<string>();
  for (const entry of entries) {
    if (entry.targetPlatformId) ordered.add(entry.targetPlatformId);
    for (const id of entry.platformIds) {
      if (!explicit.has(id)) ordered.add(id);
    }
  }
  return [...ordered];
}

export function byPlatform(targets: Target[], kind: Kind, order: string[]): Column[] {
  const groups = new Map<string, Column>();
  for (const target of targets) {
    if (!(kind === 'mcp' ? target.supportsMcp : target.supportsSkills)) continue;
    const key = target.platformKey;
    let col = groups.get(key);
    if (!col) {
      col = { key, title: target.displayName, detected: false, targets: [] };
      groups.set(key, col);
    }
    col.detected ||= target.detected || !!target.readError;
    if (target.isDefaultInstance) col.title = target.displayName;
    col.targets.push(target);
  }
  const rank = new Map(order.map((key, i) => [key, i]));
  // Keep system, legacy and shared sources available without displacing clients.
  const position = ({ key }: Column) =>
    rank.get(['ag_legacy', 'ag_legacy_config', 'codex_system'].includes(key)
      ? key : platformAliases[key] ?? key) ?? rank.size;
  return [...groups.values()].sort((a, b) => position(a) - position(b));
}

export function physicalGroups(targets: Target[], kind: Kind): Target[][] {
  const groups = new Map<string, Target[]>();
  for (const target of targets) {
    const k = kind === 'skills' ? (target.sharedSkillsGroupKey ?? target.targetId) : target.targetId;
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k)!.push(target);
  }
  return [...groups.values()];
}

export function expandImpact(target: Target, targets: Target[], kind: Kind): Target[] {
  if (kind === 'mcp') return [target];
  if (target.sharedSkillsTargetIds.includes('agents')) {
    return targets.filter(
      (t) => (t.detected && t.readsAgentSkills) || target.sharedSkillsTargetIds.includes(t.targetId),
    );
  }
  if (target.sharedSkillsTargetIds.length <= 1) return [target];
  const ids = new Set(target.sharedSkillsTargetIds);
  return targets.filter((t) => ids.has(t.targetId));
}

export function unknownServer(site?: Placement): boolean {
  if (!site || !('spec' in site) || !site.enabled) return false;
  const { transport, command, url } = site.spec;
  if (transport === 'stdio') return !command?.trim();
  if (transport === 'http' || transport === 'sse') return !url?.trim();
  return true;
}

export function isActive(site?: Placement): boolean {
  return !!site && (!('enabled' in site) || (site.enabled && !unknownServer(site)));
}

export type SkillOrder = 'name' | 'installed' | 'platforms';

export function rowsFor(snapshot: Snapshot | null, order: SkillOrder = 'name'): Row[] {
  if (!snapshot) return [];
  const platforms = new Map(snapshot.targets.map((t) => [t.targetId, t.platformKey]));
  return snapshot.entries
    .map((entry: Entry) => {
      const sites = new Map<string, Placement>();
      const platformsOn = new Set<string>();
      let activeCount = 0,
        differs = entry.hasVariantConflict;
      for (const site of entry.placements) {
        sites.set(site.targetId, site);
        differs ||= !!site.pendingUpdate;
        if (isActive(site)) {
          const platform = platforms.get(site.targetId) ?? site.targetId;
          const sourceOnly = ['agents', 'codex_system', 'plugin_cache'].includes(platform);
          // A cache or shared source stays browsable but isn't an installed client.
          if (!sourceOnly || 'serverId' in entry) activeCount++;
          if (!sourceOnly) platformsOn.add(platform);
        }
      }
      const id = 'serverId' in entry ? entry.serverId : entry.skillId;
      const title = 'serverId' in entry ? entry.serverId : entry.name;
      const labels =
        'serverId' in entry
          ? [entry.canonicalSpec, ...entry.placements.map((p) => p.spec)].flatMap((s) => [
              s.transport,
              s.command,
              s.url,
            ])
          : [];
      const search = [title, id, entry.description, ...labels].join(' ').toLowerCase();
      return { id, title, entry, sites, activeCount, platformCount: platformsOn.size, differs, search };
    })
    .sort((a, b) => {
      const pinned = Number(b.entry.isBuiltin) - Number(a.entry.isBuiltin);
      if (pinned) return pinned;
      if (order === 'platforms' && a.platformCount !== b.platformCount) return b.platformCount - a.platformCount;
      if (order !== 'name' && (a.activeCount > 0) !== (b.activeCount > 0)) return a.activeCount ? -1 : 1;
      return a.id.localeCompare(b.id);
    });
}

/** Scoping the columns must leave unconfigured rows available for installation. */
export function filterRows(rows: Row[], query: string, diff: boolean, onlyOn: Target[] | null): Row[] {
  const needle = query.trim().toLowerCase();
  return rows.filter(
    (r) =>
      (!diff || r.differs) &&
      (!needle || r.search.includes(needle)) &&
      (!onlyOn || onlyOn.some((t) => isActive(r.sites.get(t.targetId)))),
  );
}

export function groupCounts(row: Row, targets: Target[]) {
  let on = 0,
    unknown = 0;
  for (const t of targets) {
    if (t.readError || unknownServer(row.sites.get(t.targetId))) unknown++;
    else if (isActive(row.sites.get(t.targetId))) on++;
  }
  return { on, unknown, total: targets.length };
}

export function defaultSource(row: Row): string {
  if (row.entry.inLibrary || row.entry.isBuiltin) return COCKPIT_LIBRARY_SOURCE;
  if ('skillId' in row.entry) return row.entry.canonicalSourceTargetId ?? '';
  return row.entry.placements[0]?.targetId ?? '';
}

export function sourceSpec(row: Row, source: string): McpServerSpec | undefined {
  if (!('serverId' in row.entry)) return undefined;
  if (source === COCKPIT_LIBRARY_SOURCE) return row.entry.canonicalSpec;
  const p = row.sites.get(source);
  return p && 'spec' in p ? p.spec : undefined;
}

export function writeTargets(row: Row, targets: Target[], replace: boolean): Target[] {
  return targets.filter((t) => {
    if (t.readError) return false;
    if ('serverId' in row.entry)
      return t.supportsMcp && !t.mcpReadOnly && (replace || !isActive(row.sites.get(t.targetId)));
    return t.supportsSkills && !t.skillsReadOnly && (replace || !row.sites.has(t.targetId));
  });
}

export function needsSource(row: Row, targets: Target[], replace: boolean): boolean {
  return replace || writeTargets(row, targets, false).some((t) => !row.sites.has(t.targetId));
}

export function buildPlan(
  rows: Row[],
  destinations: Target[],
  choices: Map<string, string>,
  replace: boolean,
) {
  let unavailable = false;
  const mcp: SyncMcpRequest[] = [],
    skills: SyncSkillRequest[] = [],
    missing: Row[] = [];
  const shared = new Map<string, Target>();
  let changes = 0,
    overwrites = 0;
  for (const row of rows) {
    const usable = writeTargets(row, destinations, replace);
    if (!usable.length) continue;
    const isMcp = 'serverId' in row.entry;
    let targetIds = physicalGroups(usable, isMcp ? 'mcp' : 'skills').map((group) => group[0].targetId);
    if (!isMcp)
      for (const t of usable) {
        if (t.sharedSkillsTargetIds.length > 1) shared.set(t.sharedSkillsGroupKey ?? t.targetId, t);
      }
    const explicit = choices.get(row.id);
    const source = explicit ?? defaultSource(row);
    const needs = needsSource(row, usable, replace);
    if (
      needs &&
      'serverId' in row.entry &&
      row.entry.isBuiltin &&
      !row.entry.builtinAvailable &&
      source === COCKPIT_LIBRARY_SOURCE
    ) {
      unavailable = true;
      // An absent bundled CLI must not prevent unrelated services (or an
      // existing client configuration) from being enabled.
      targetIds = targetIds.filter((id) => !replace && row.sites.has(id));
      if (!targetIds.length) continue;
    }
    changes += targetIds.length;
    if (replace) overwrites += targetIds.filter((id) => row.sites.has(id)).length;
    if ((needs && !explicit && row.differs) || !source) {
      missing.push(row);
      continue;
    }
    if (isMcp) {
      const spec = sourceSpec(row, source);
      if (!spec) {
        missing.push(row);
        continue;
      }
      mcp.push({
        serverId: row.id,
        spec: { ...spec, disabled: false },
        fromLibrary: needs && source === COCKPIT_LIBRARY_SOURCE && !row.entry.isBuiltin,
        targetIds,
        enableOnly: !replace,
      });
    } else {
      skills.push({
        skillId: row.id,
        sourceTargetId: row.entry.isBuiltin && source === COCKPIT_LIBRARY_SOURCE ? null : source,
        targetIds,
        installOnly: !replace,
      });
    }
  }
  return { mcp, skills, missing, changes, overwrites, unavailable, shared: [...shared.values()] };
}

export function errorLines(snapshot: Snapshot): string {
  const labels = new Map(snapshot.targets.map((t) => [t.targetId, t.displayName]));
  return (snapshot.syncErrors ?? [])
    .map((e) => (labels.get(e.targetId) ?? e.targetId) + ' · ' + e.message)
    .join('\n');
}

export function matrixColumnLimit(width: number, focused: boolean) {
  const first = width <= 575 ? width * 0.46 : 250;
  return Math.max(1, Math.floor((width - first) / (focused || width <= 790 ? 136 : 120)));
}

export function splitMatrixTitle(title: string) {
  const chars = Array.from(title);
  if (chars.length <= 12) return [title, ''] as const;
  const tail = Math.min(10, Math.floor(chars.length / 2));
  return [chars.slice(0, -tail).join(''), chars.slice(-tail).join('')] as const;
}

export function visibleWindow(cols: Column[], pins: string[], limit: number, start: number) {
  const pinned = cols.filter((c) => pins.includes(c.key)).slice(0, Math.max(0, limit - 1));
  const rest = cols.filter((c) => !pinned.includes(c));
  const slots = Math.max(1, limit - pinned.length);
  const pages = Math.max(1, Math.ceil(rest.length / slots));
  const index = Math.min(Math.max(0, start), pages - 1);
  const visible = new Set([...pinned, ...rest.slice(index * slots, (index + 1) * slots)]);
  return { columns: cols.filter((col) => visible.has(col)), index, pages };
}
