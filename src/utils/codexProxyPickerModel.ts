import type { ProxyCatalogGroup, ProxyCatalogSource, ProxyCatalogSelections } from '../services/codexProxyCatalogService';

/** Promote only the last manual selector on the explicitly selected item path. */
export function proxyPickerPrimarySelector(source: ProxyCatalogSource, itemId: string, selections: ProxyCatalogSelections): ProxyCatalogGroup | undefined {
  const items = [...source.nodes, ...source.groups];
  let item = items.find((entry) => entry.id === itemId);
  let primary: ProxyCatalogGroup | undefined;
  const visited = new Set<string>();
  while (item && 'kind' in item && item.kind === 'select' && !visited.has(item.id)) {
    visited.add(item.id);
    primary = item;
    const name = selections[item.id];
    if (!item.members.includes(name)) break;
    item = items.find((entry) => entry.name === name);
  }
  return primary;
}

/** Resolve explicit manual choices only. Automatic policies never invent a current node. */
export function proxyPickerTarget(source: ProxyCatalogSource, itemId: string, selections: ProxyCatalogSelections) {
  let target = [...source.nodes, ...source.groups].find((item) => item.id === itemId);
  const visited = new Set<string>();
  while (target && 'kind' in target && target.kind === 'select' && !visited.has(target.id)) {
    visited.add(target.id);
    const name = selections[target.id];
    const next = [...source.nodes, ...source.groups].find((item) => item.name === name);
    if (!next || visited.has(next.id)) break;
    target = next;
  }
  return target;
}

/** A whole source remains inspectable when its nodes only need permission or a refresh. */
export function proxySourceInspectable(source: ProxyCatalogSource): boolean {
  return source.needsRefresh === true || source.nodes.length > 0 || source.groups.length > 0;
}
