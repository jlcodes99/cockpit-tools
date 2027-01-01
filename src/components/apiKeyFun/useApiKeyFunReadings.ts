import { useCallback, useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { create } from 'zustand';
import { listModelProviderModels, queryModelProviderUsage, type ModelProviderUsageSummary } from '../../services/modelProviderUsageService';
import type { ManagedApiKey } from '../../services/apiKeyFunVault';
import { APIKEY_FUN_SOURCE_TAG } from '../../utils/apikeyFunLinks';
import { dispatchApiKeyFunPrefillEvent, getApiKeyFunPrefillPage, type ApiKeyFunPrefillTarget } from '../../utils/apiKeyFunPrefill';

// Keep the two surfaces on the same saved selection and route for this session.
// No credential or unsaved input is kept in this store.
export const useRelaySelection = create<{
  keyId: string | null;
  mainland: boolean;
  choose: (keyId: string | null) => void;
  setMainland: (mainland: boolean) => void;
}>(set => ({
  keyId: null, mainland: false,
  choose: keyId => set({ keyId }),
  setMainland: mainland => set({ mainland }),
}));

export function selectedRelayKey(keys: readonly ManagedApiKey[], id: string | null) {
  return keys.find(key => key.id === id) ?? keys[0];
}

export function maskKey(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return '';
  if (trimmed.length <= 10) return trimmed.slice(0, 3) + '****';
  return trimmed.slice(0, 6) + '****' + trimmed.slice(-4);
}

export function formatNumber(value?: number | null, suffix = ''): string {
  if (typeof value !== 'number' || !Number.isFinite(value)) return '—';
  const formatted = new Intl.NumberFormat(undefined, { maximumFractionDigits: 4 }).format(value);
  return suffix ? formatted + ' ' + suffix : formatted;
}

function reportedBalance(summary: ModelProviderUsageSummary | null, unlimited: string) {
  if (summary?.quotaUnlimited) return unlimited;
  const value = summary?.remaining ?? summary?.quotaRemaining ?? summary?.balance;
  return Number.isFinite(value) ? formatNumber(value, summary?.unit ?? '') : undefined;
}

export function usagePrimaryValue(summary: ModelProviderUsageSummary | null, unlimited: string): string {
  return reportedBalance(summary, unlimited) ?? '—';
}

// Omitted values must not overwrite a previous reading when a key is saved again.
export function savedRelayUsage(summary: ModelProviderUsageSummary | null, unlimited: string) {
  const update: Pick<ManagedApiKey, 'lastRemaining' | 'lastStatus'> = {};
  const remaining = reportedBalance(summary, unlimited);
  if (remaining !== undefined) update.lastRemaining = remaining;
  if (typeof summary?.isValid === 'boolean') update.lastStatus = summary.isValid ? 'ok' : 'bad';
  return update;
}

export function normalizeModelCatalog(values: readonly string[]): string[] {
  const seen = new Set<string>();
  return values.map(value => value.trim()).filter(model => {
    const key = model.toLowerCase();
    if (!key || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

export function prefillRelayTarget(
  target: ApiKeyFunPrefillTarget, item: ManagedApiKey, baseUrl: string, modelCatalog: string[],
) {
  const page = getApiKeyFunPrefillPage(target);
  window.dispatchEvent(new CustomEvent<typeof page>('app-request-navigate', { detail: page }));
  window.setTimeout(() => dispatchApiKeyFunPrefillEvent({
    target, apiKey: item.key.trim(), apiKeyName: item.name || maskKey(item.key),
    providerName: 'APIKEY.FUN', baseUrl, sourceTag: APIKEY_FUN_SOURCE_TAG, modelCatalog,
  }), 0);
}

// Each endpoint shares only its own in-flight work. A pending model list must not
// keep a failed balance request alive when the user retries on the workspace.
function sharePending<T>(read: (baseUrl: string, apiKey: string) => Promise<T>) {
  const pending = new Map<string, Promise<T>>();
  return (baseUrl: string, apiKey: string) => {
    const id = JSON.stringify([baseUrl, apiKey]);
    const existing = pending.get(id);
    if (existing) return existing;
    const request = read(baseUrl, apiKey);
    pending.set(id, request);
    const remove = () => pending.delete(id);
    void request.then(remove, remove);
    return request;
  };
}

const readUsage = sharePending((baseUrl, apiKey) =>
  queryModelProviderUsage({ baseUrl, apiKey, integrationType: 'sub2api' }));
const readModels = sharePending((baseUrl, apiKey) => listModelProviderModels({ baseUrl, apiKey }));

export function relayReadings(baseUrl: string, apiKey: string) {
  return { usage: readUsage(baseUrl, apiKey), models: readModels(baseUrl, apiKey) };
}

type Reading = {
  usage?: ModelProviderUsageSummary | null;
  error?: string;
  models?: string[];
  modelsError?: string;
};

export function useApiKeyFunReadings(
  apiKey: string, baseUrl: string, onUsage?: (key: string, summary: ModelProviderUsageSummary) => void,
) {
  const { t } = useTranslation();
  const [revision, setRevision] = useState(0);
  const refresh = useCallback(() => setRevision(version => version + 1), []);
  const request = useMemo(() => Symbol(), [apiKey, baseUrl, revision]);
  const [result, setResult] = useState<Reading & { request: typeof request }>({ request });
  useEffect(() => {
    if (!apiKey) return;
    let active = true;
    const publish = (change: Reading) => {
      if (active) setResult(last => ({ ...(last.request === request ? last : { request }), ...change }));
    };
    const timer = window.setTimeout(() => {
      const { usage, models } = relayReadings(baseUrl, apiKey);
      void usage.then(value => {
        if (!active) return;
        publish({ usage: value });
        onUsage?.(apiKey, value);
      }, error => {
        if (!active) return;
        publish({ usage: null, error: t('apiKeyFun.error.queryFailed', { error: String(error) }) });
      });
      void models.then(({ models }) => {
        const ids = normalizeModelCatalog(models.map(model => model.id));
        publish({ models: ids, modelsError: ids.length ? undefined : t('apiKeyFun.models.emptyFromKey') });
      }, error => publish({ models: [], modelsError: t('apiKeyFun.models.queryFailed', { error: String(error) }) }));
    }, 650);
    return () => { active = false; window.clearTimeout(timer); };
  }, [request, apiKey, baseUrl, onUsage, t]);

  // Never show or prefill the previous key's results during the debounce.
  const current = request === result.request ? result : undefined;
  return {
    retryAvailable: Boolean(current?.error || current?.modelsError),
    usage: current?.usage ?? null, queryError: current?.error, modelsError: current?.modelsError,
    queryingUsage: Boolean(apiKey) && current?.usage === undefined,
    queryingModels: Boolean(apiKey) && !current?.models, apiKeyFunModelCatalog: current?.models ?? [],
    refresh,
  };
}
