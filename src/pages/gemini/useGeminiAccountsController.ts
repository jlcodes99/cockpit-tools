import { guideUsed } from '../../components/account-guide/model';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { buildPaginationPageSizeStorageKey, usePagination } from '../../hooks/usePagination';
import { usePlatformAccountGroups } from '../../hooks/usePlatformAccountGroups';
import { getGeminiSwitchSessionNotice, getGeminiTierBadge } from '../../presentation/geminiAccountPresentation';
import * as service from '../../services/geminiDesktopService';
import { useGeminiAccountStore } from '../../stores/useGeminiAccountStore';
import type { GeminiAccountNote, GeminiDesktopAccount } from '../../types/geminiDesktop';
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
  persistPrivacyModeEnabled,
  PRIVACY_MODE_CHANGED_EVENT,
} from '../../utils/privacy';
import {
  filterGeminiAccounts,
  groupGeminiAccounts,
  GEMINI_UNKNOWN_PLAN,
  readGeminiOverviewPreferences,
  saveGeminiOverviewPreferences,
  type GeminiOverviewPreferences,
} from './geminiAccountOverviewModel';

export type GeminiDialog =
  | { kind: 'add'; target?: GeminiDesktopAccount }
  | { kind: 'detail' | 'note'; accountId: string }
  | { kind: 'tags' | 'delete'; ids: string[] }
  | { kind: 'recycle' };

function formatTimestamp(timestamp: number): string {
  const ms = timestamp > 1e12 ? timestamp : timestamp * 1000;
  const date = new Date(ms);
  if (!Number.isFinite(date.getTime())) return '—';
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}/${pad(date.getMonth() + 1)}/${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function extractErrorCode(cause: unknown): string {
  const raw = cause instanceof Error ? cause.message : String(cause ?? '');
  return raw.split(':')[0]?.trim() ?? '';
}

export function useGeminiAccountsController() {
  const { t } = useTranslation();
  const store = useGeminiAccountStore();
  const { accounts, lastSuccessfulUsage, fetchAccounts, fetchClientInfo, accountsChanged } = store;
  const [prefs, setPrefs] = useState(readGeminiOverviewPreferences);
  const [search, setSearch] = useState('');
  const [privacy, setPrivacy] = useState(isPrivacyModeEnabledByDefault);
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [dialog, setDialog] = useState<GeminiDialog | null>(null);
  const [switchingAccountId, setSwitchingAccountId] = useState<string | null>(null);
  const [refreshingAccountId, setRefreshingAccountId] = useState<string | null>(null);
  const [refreshingAll, setRefreshingAll] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: 'error' | 'info' | 'success'; text: string } | null>(null);
  const activeAction = useRef(false);
  const busy = switchingAccountId ?? refreshingAccountId ?? (refreshingAll ? 'refresh' : null);

  useEffect(() => {
    void fetchAccounts();
    void fetchClientInfo();
    const syncPrivacy = () => setPrivacy(isPrivacyModeEnabledByDefault());
    window.addEventListener(PRIVACY_MODE_CHANGED_EVENT, syncPrivacy);
    return () => window.removeEventListener(PRIVACY_MODE_CHANGED_EVENT, syncPrivacy);
  }, [fetchAccounts, fetchClientInfo]);

  useEffect(() => saveGeminiOverviewPreferences(prefs), [prefs]);

  const mask = useCallback((value: string) => maskSensitiveValue(value, privacy), [privacy]);
  const grouping = usePlatformAccountGroups('gemini_desktop', () => setSelected(new Set()));
  const groupedAccounts = useMemo(
    () => grouping.filterAccountsByGroup(accounts),
    [grouping.filterAccountsByGroup, accounts],
  );
  const filtered = useMemo(
    () => filterGeminiAccounts(groupedAccounts, prefs, search, mask, lastSuccessfulUsage),
    [groupedAccounts, prefs, search, mask, lastSuccessfulUsage],
  );
  const pagination = usePagination({
    items: filtered,
    storageKey: buildPaginationPageSizeStorageKey('gemini-desktop'),
  });
  const groups = useMemo(
    () => groupGeminiAccounts(pagination.pageItems, prefs),
    [pagination.pageItems, prefs],
  );
  const tags = useMemo(
    () => [...new Set(accounts.flatMap((account) => account.tags.map((tag) => tag.trim()).filter(Boolean)))].sort(),
    [accounts],
  );
  const planCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const account of groupedAccounts) {
      const key = getGeminiTierBadge(account).raw ?? GEMINI_UNKNOWN_PLAN;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return counts;
  }, [groupedAccounts]);

  const paginatedIds = useMemo(() => pagination.pageItems.map(({ id }) => id), [pagination.pageItems]);
  const visibleSelected = useMemo(() => {
    if (selected.size === 0) return selected;
    const matchingIds = new Set(filtered.map(({ id }) => id));
    const matchingSelection = new Set([...selected].filter((id) => matchingIds.has(id)));
    return matchingSelection.size === selected.size ? selected : matchingSelection;
  }, [filtered, selected]);

  useEffect(() => {
    if (visibleSelected !== selected) {
      setSelected((current) => (current === selected ? visibleSelected : current));
    }
  }, [visibleSelected, selected]);

  const selectedIds = useMemo(
    () => filtered.filter(({ id }) => visibleSelected.has(id)).map(({ id }) => id),
    [filtered, visibleSelected],
  );
  const allPaginatedSelected = paginatedIds.length > 0 && paginatedIds.every((id) => visibleSelected.has(id));

  const setPreference = <K extends keyof GeminiOverviewPreferences>(
    key: K,
    value: GeminiOverviewPreferences[K],
  ) => {
    setPrefs((previous) => ({ ...previous, [key]: value }));
    if (key === 'plans' || key === 'tags' || key === 'sort') pagination.setCurrentPage(1);
  };

  const togglePlanFilter = (planValue: string) => {
    const next = prefs.plans.includes(planValue)
      ? prefs.plans.filter((item) => item !== planValue)
      : [...prefs.plans, planValue];
    setPreference('plans', next);
  };

  const toggleTagFilter = (tagValue: string) => {
    const next = prefs.tags.includes(tagValue)
      ? prefs.tags.filter((item) => item !== tagValue)
      : [...prefs.tags, tagValue];
    setPreference('tags', next);
  };

  const setQuery = (value: string) => {
    setSearch(value);
    pagination.setCurrentPage(1);
  };

  const toggleSelected = (id: string) => {
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const toggleSelectAllPage = () => {
    setSelected((previous) => {
      const next = new Set(previous);
      for (const id of paginatedIds) {
        if (allPaginatedSelected) next.delete(id);
        else next.add(id);
      }
      return next;
    });
  };

  const clearSelection = () => setSelected(new Set());

  const run = async (
    kind: 'switch' | 'refresh-one' | 'refresh-all',
    accountId: string | null,
    action: () => Promise<void>,
    resolveFailure: (cause: unknown) => string,
  ) => {
    if (activeAction.current) return;
    activeAction.current = true;
    if (kind === 'switch') setSwitchingAccountId(accountId);
    else if (kind === 'refresh-one') setRefreshingAccountId(accountId);
    else setRefreshingAll(true);
    setFeedback(null);
    try {
      await action();
    } catch (cause) {
      setFeedback({ kind: 'error', text: resolveFailure(cause) });
    } finally {
      activeAction.current = false;
      setSwitchingAccountId(null);
      setRefreshingAccountId(null);
      setRefreshingAll(false);
    }
  };

  const refresh = (id?: string) => run(id ? 'refresh-one' : 'refresh-all', id ?? null, async () => {
    try {
      let count = 1;
      if (id) await service.refreshGeminiDesktopAccount(id);
      else count = await service.refreshAllGeminiDesktopAccounts();
      setFeedback({ kind: 'success', text: t('geminiDesktop.refreshSucceeded', { count }) });
    } finally {
      await accountsChanged('refresh');
    }
  }, () => t('geminiDesktop.refreshFailed'));

  const switchAccount = (id: string) => run('switch', id, async () => {
    const result = await store.switchAccount(id);
    if (!result.switched) throw new Error('GEMINI_SWITCH_FAILED');
    const notice = getGeminiSwitchSessionNotice(result);
    if (notice?.kind !== 'error') guideUsed('gemini_desktop', id);
    setFeedback(notice
      ? { kind: notice.kind, text: t(notice.key) }
      : { kind: 'success', text: t('geminiDesktop.switchSucceeded') });
  }, (cause) => (
    extractErrorCode(cause) === 'GEMINI_WINDOWS_SESSION_AUTH_REQUIRED'
      ? t('geminiDesktop.windowsSessionAuthRequired')
      : t('geminiDesktop.switchFailed')
  ));

  const openAccountPicker = (id?: string) => run(
    'switch', id ?? 'picker', service.openGeminiDesktopAccountPicker, () => t('geminiDesktop.launchFailed'),
  );

  const deleteAccounts = async (ids: string[]) => {
    if (ids.length === 1) await service.deleteGeminiDesktopAccount(ids[0]);
    else await service.deleteGeminiDesktopAccounts(ids);
    setSelected((previous) => new Set([...previous].filter((id) => !ids.includes(id))));
    await accountsChanged('delete');
  };

  const saveTags = async (ids: string[], value: string[]) => {
    const targets = accounts.filter(({ id }) => ids.includes(id));
    try {
      for (const account of targets) {
        const tagsToSave = ids.length === 1 ? value : [...new Set([...account.tags, ...value])];
        await service.updateGeminiDesktopAccountTags(account.id, tagsToSave);
      }
    } finally {
      await accountsChanged('tags');
    }
  };

  const saveNote = async (id: string, notes: GeminiAccountNote) => {
    await service.updateGeminiDesktopAccountNote(id, notes);
    await accountsChanged('note');
  };

  return {
    ...store,
    grouping,
    groupedAccounts,
    selectGroup: (id: string | null) => { grouping.setActiveGroupId(id); setSelected(new Set()); },
    prefs,
    setPreference,
    togglePlanFilter,
    toggleTagFilter,
    search,
    setQuery,
    mask,
    privacy,
    togglePrivacy: () => { setPrivacy(!privacy); persistPrivacyModeEnabled(!privacy); },
    filtered,
    pagination,
    paginatedIds,
    groups,
    tags,
    planCounts,
    selected,
    selectedIds,
    allPaginatedSelected,
    toggleSelectAllPage,
    clearSelection,
    toggleSelected,
    dialog,
    setDialog,
    busy,
    switchingAccountId,
    refreshingAccountId,
    refreshingAll,
    feedback,
    clearFeedback: () => setFeedback(null),
    refresh,
    switchAccount,
    openAccountPicker,
    deleteAccounts,
    saveTags,
    saveNote,
    formatDate: formatTimestamp,
  };
}

export type GeminiAccountsController = ReturnType<typeof useGeminiAccountsController>;
