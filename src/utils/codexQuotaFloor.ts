import type {
  CodexLocalAccessCollection,
  CodexLocalAccessQuotaFloors,
} from "../types/codexLocalAccess";

export type EffectiveQuotaFloorSource = "account" | "pool" | "default" | "none";

export interface EffectiveQuotaFloorResolution {
  source: EffectiveQuotaFloorSource;
  floors: CodexLocalAccessQuotaFloors | null;
  poolLabel?: string;
}

export interface QuotaFloorDraft {
  hourlyPercent: string;
  weeklyPercent: string;
}

function normalizeFloorPercent(value: number | null | undefined): number | null {
  if (typeof value !== "number" || !Number.isInteger(value) || value < 1 || value > 100) {
    return null;
  }
  return value;
}

export function normalizeQuotaFloor(
  floors?: CodexLocalAccessQuotaFloors | null,
): CodexLocalAccessQuotaFloors | null {
  if (!floors) return null;
  const hourlyPercent = normalizeFloorPercent(floors.hourlyPercent);
  const weeklyPercent = normalizeFloorPercent(floors.weeklyPercent);
  if (hourlyPercent === null && weeklyPercent === null) {
    return null;
  }
  return { hourlyPercent, weeklyPercent };
}

export function hasQuotaFloor(floors?: CodexLocalAccessQuotaFloors | null): boolean {
  return normalizeQuotaFloor(floors) !== null;
}

export function parseQuotaFloorDraft(
  draft: QuotaFloorDraft,
): { ok: true; value: CodexLocalAccessQuotaFloors } | { ok: false } {
  const parseField = (raw: string): { ok: true; value: number | null } | { ok: false } => {
    const trimmed = raw.trim();
    if (trimmed === "") return { ok: true, value: null };
    if (!/^\d+$/.test(trimmed)) return { ok: false };
    const parsed = Number(trimmed);
    if (parsed < 1 || parsed > 100) return { ok: false };
    return { ok: true, value: parsed };
  };
  const hourly = parseField(draft.hourlyPercent);
  const weekly = parseField(draft.weeklyPercent);
  if (!hourly.ok || !weekly.ok) {
    return { ok: false };
  }
  return {
    ok: true,
    value: {
      hourlyPercent: hourly.value,
      weeklyPercent: weekly.value,
    },
  };
}

/**
 * Resolves an account's effective quota floor with strict precedence matching the Rust gateway:
 * per-account explicit override > named pool default > global default > none.
 */
export function resolveEffectiveAccountQuotaFloor(
  collection: Pick<
    CodexLocalAccessCollection,
    "accountIds" | "accountQuotaFloors" | "defaultAccountQuotaFloor" | "accountPools"
  > | null | undefined,
  accountId: string,
): EffectiveQuotaFloorResolution {
  if (!collection) {
    return { source: "none", floors: null };
  }
  const inSharedPool = collection.accountIds.includes(accountId);
  if (inSharedPool) {
    const explicit = normalizeQuotaFloor(collection.accountQuotaFloors?.[accountId]);
    if (explicit) {
      return { source: "account", floors: explicit };
    }
  }
  for (const pool of collection.accountPools ?? []) {
    if (!pool.accountIds.includes(accountId)) continue;
    const poolFloor = normalizeQuotaFloor(pool.defaultAccountQuotaFloor);
    if (poolFloor) {
      return { source: "pool", floors: poolFloor, poolLabel: pool.label };
    }
  }
  if (inSharedPool) {
    const globalDefault = normalizeQuotaFloor(collection.defaultAccountQuotaFloor);
    if (globalDefault) {
      return { source: "default", floors: globalDefault };
    }
  }
  return { source: "none", floors: null };
}

export function formatQuotaFloorWindows(
  floors: CodexLocalAccessQuotaFloors | null | undefined,
  labels: { hourly: string; weekly: string },
): string {
  const normalized = normalizeQuotaFloor(floors);
  if (!normalized) return "";
  const parts: string[] = [];
  if (normalized.hourlyPercent !== null) {
    parts.push(`${labels.hourly} ${normalized.hourlyPercent}%`);
  }
  if (normalized.weeklyPercent !== null) {
    parts.push(`${labels.weekly} ${normalized.weeklyPercent}%`);
  }
  return parts.join(" · ");
}
