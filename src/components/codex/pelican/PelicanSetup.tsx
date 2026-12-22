import { PelicanProviderSetup } from './PelicanProviderSetup';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Fingerprint, RefreshCw, Sparkles } from 'lucide-react';
import { useCodexAccountStore } from '../../../stores/useCodexAccountStore';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import { getCodexWakeupState } from '../../../services/codexWakeupService';
import {
  fingerprintDataRefreshPelican,
  fingerprintDataStatusPelican,
  fingerprintPrepareChallengesPelican,
} from '../../../services/codexPelicanService';
import { useDurableUiSetting } from '../../../hooks/useDurableUiSetting';
import { CODEX_PELICAN_PINNED_PROMPT_KEY, saveDurableUiSetting } from '../../../utils/durableUiSettings';
import { isCodexApiKeyAccount, isCodexWebSessionAccount } from '../../../types/codex';
import type { CodexWakeupModelPreset } from '../../../types/codexWakeup';
import {
  CODEX_PELICAN_DEFAULT_PROMPT,
  CODEX_PELICAN_MAX_CONCURRENCY,
  CODEX_PELICAN_MAX_PROMPT_LENGTH,
  type FingerprintDataStatus,
} from '../../../types/codexPelican';
import { SingleSelectDropdown } from '../../SingleSelectDropdown';
import { ModalErrorMessage, useModalErrorState } from '../../ModalErrorMessage';
import { pelicanError } from './pelicanUtils';
import { defaultPelicanConcurrency, parsePelicanConcurrency, pelicanAccountContext } from './pelicanSetupModel';
import { PelicanAccountSummary } from './PelicanAccountSummary';
import { PELICAN_BENCHMARKS, PELICAN_BENCHMARK_IDS, pelicanBenchmark, pelicanBenchmarkLabel, type PelicanBenchmark } from './pelicanBenchmarks';
import { PelicanReference } from './PelicanReference';

export function PelicanSetup({ mask }: { mask: (value: string) => string }) {
  const { t } = useTranslation();
  const testMode = useCodexPelicanStore((state) => state.testMode);
  const setTestMode = useCodexPelicanStore((state) => state.setTestMode);
  const sourceMode = useCodexPelicanStore((state) => state.sourceMode);
  const setSourceMode = useCodexPelicanStore((state) => state.setSourceMode);
  const providerTargets = useCodexPelicanStore((state) => state.providerTargets);
  const selectedAccountIdsStore = useCodexPelicanStore((state) => state.selectedAccountIds);
  const setSelectedAccountIdsStore = useCodexPelicanStore((state) => state.setSelectedAccountIds);
  const fingerprintOptions = useCodexPelicanStore((state) => state.fingerprintOptions);
  const updateFingerprintOptions = useCodexPelicanStore((state) => state.updateFingerprintOptions);
  const fingerprintEffort = useCodexPelicanStore((state) => state.fingerprintEffort);
  const setFingerprintEffort = useCodexPelicanStore((state) => state.setFingerprintEffort);
  const fingerprintMode = testMode === 'fingerprint';
  const providerMode = sourceMode === 'providers';
  const [providersValid, setProvidersValid] = useState(true);
  const accounts = useCodexAccountStore((state) => state.accounts);
  const starting = useCodexPelicanStore((state) => state.starting);
  const [selected, setSelected] = useState(() => new Set(selectedAccountIdsStore));
  const draft = useCodexPelicanStore((state) => state.draft);
  const updateDraft = useCodexPelicanStore((state) => state.updateDraft);
  const { model, effort } = draft;
  const pinnedPrompt = useDurableUiSetting(CODEX_PELICAN_PINNED_PROMPT_KEY);
  const prompt = draft.prompt ?? (pinnedPrompt || CODEX_PELICAN_DEFAULT_PROMPT);
  const setModel = (nextModel: string) => updateDraft({ model: nextModel });
  const setPrompt = (nextPrompt: string) => updateDraft({ prompt: nextPrompt });
  const setEffort = (nextEffort: string) => updateDraft({ effort: nextEffort });
  const [concurrency, setConcurrency] = useState(() =>
    String(providerMode ? draft.concurrency : defaultPelicanConcurrency(selectedAccountIdsStore.length)),
  );
  const concurrencyManuallyEdited = useRef(false);
  const [search, setSearch] = useState('');
  const [presets, setPresets] = useState<CodexWakeupModelPreset[]>([]);
  const [localBusy, setBusy] = useState(false);
  const [preparingImages, setPreparingImages] = useState(false);
  const busy = localBusy || starting;
  const [customMode, setCustomMode] = useState(false);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [dataStatus, setDataStatus] = useState<FingerprintDataStatus | null>(null);
  const [dataLoading, setDataLoading] = useState(false);
  const [dataRefreshing, setDataRefreshing] = useState(false);
  const formRef = useRef<HTMLFormElement>(null);
  const error = useModalErrorState();

  useEffect(() => {
    setSelected(new Set(selectedAccountIdsStore));
  }, [selectedAccountIdsStore]);

  const eligible = useMemo(
    () => accounts.filter((account) => !isCodexApiKeyAccount(account) && !isCodexWebSessionAccount(account)),
    [accounts],
  );
  const choices = useMemo(
    () => eligible.map((account) => ({
      account,
      context: pelicanAccountContext(account, account.id, account.email),
    })),
    [eligible],
  );
  const query = search.trim().toLowerCase();
  const filtered = choices.filter(({ account, context }) =>
    [account.email, ...context, ...(account.tags ?? [])].join(' ').toLowerCase().includes(query),
  );
  const selectedIds = eligible.filter((account) => selected.has(account.id)).map((account) => account.id);
  const totalFingerprintTargets = selectedIds.length + providerTargets.length;

  const updateSelectedAccounts = (updater: (previous: Set<string>) => Set<string>) => {
    setSelected((previous) => {
      const next = updater(previous);
      setSelectedAccountIdsStore?.([...next]);
      return next;
    });
  };

  useEffect(() => {
    if (providerMode && !fingerprintMode) return;
    const count = fingerprintMode ? totalFingerprintTargets : selectedIds.length;
    if (!concurrencyManuallyEdited.current) {
      setConcurrency(String(defaultPelicanConcurrency(count)));
    }
  }, [selectedIds.length, totalFingerprintTargets, providerMode, fingerprintMode]);

  useEffect(() => {
    let disposed = false;
    void getCodexWakeupState().then((state) => {
      if (disposed) return;
      setPresets(state.model_presets);
      // Presets are optional choices; loading them must not override the default or user input.
    }).catch((cause) => { if (!disposed) error.set(pelicanError(cause, t)); });
    return () => { disposed = true; };
  }, [error.set, t]);

  useEffect(() => {
    if (!fingerprintMode) return;
    let disposed = false;
    setDataLoading(true);
    void fingerprintDataStatusPelican()
      .then((status) => { if (!disposed) setDataStatus(status); })
      .catch(() => { /* optional status preflight */ })
      .finally(() => { if (!disposed) setDataLoading(false); });
    return () => { disposed = true; };
  }, [fingerprintMode]);

  const handleRefreshData = async () => {
    if (dataRefreshing || busy) return;
    setDataRefreshing(true);
    error.clear();
    try {
      const status = await fingerprintDataRefreshPelican(true);
      setDataStatus(status);
      if (status.error) error.set(pelicanError(status.error, t));
    } catch (cause) {
      error.set(pelicanError(cause, t));
    } finally {
      setDataRefreshing(false);
    }
  };

  const fieldChanged = () => { setFieldError(null); error.clear(); };
  const failField = (field: string) => {
    setFieldError(field);
    requestAnimationFrame(() => formRef.current?.querySelector<HTMLElement>(`[data-field="${field}"]`)?.focus());
  };

  const submit = async () => {
    if (busy) return;
    error.clear();
    setFieldError(null);
    const parsedConcurrency = parsePelicanConcurrency(concurrency);
    if (parsedConcurrency == null) return failField('concurrency');

    if (fingerprintMode) {
      if (totalFingerprintTargets === 0) {
        return failField(providerMode ? 'providers' : 'accounts');
      }
      if (selectedIds.length > 0 && !model.trim()) return failField('model');
      if (providerTargets.length > 0 && !providersValid) return failField('providers');

      setBusy(true);
      try {
        let preparedChallenges = undefined;
        if (fingerprintOptions.image) {
          setPreparingImages(true);
          const rawGroups = await fingerprintPrepareChallengesPelican(totalFingerprintTargets);
          const { renderFingerprintChallengesWithImages } = await import('./pelicanFingerprintImage');
          preparedChallenges = await renderFingerprintChallengesWithImages(rawGroups);
          setPreparingImages(false);
        }
        const effectiveModel = selectedIds.length > 0
          ? model.trim()
          : (providerTargets[0]?.model.trim() || model.trim());
        await useCodexPelicanStore.getState().start({
          mode: 'fingerprint',
          accountIds: selectedIds,
          ...(providerTargets.length > 0 ? { providerTargets } : {}),
          prompt: '',
          model: effectiveModel,
          effort: fingerprintEffort,
          concurrency: parsedConcurrency,
          fingerprint: {
            image: fingerprintOptions.image,
            tokenizer: fingerprintOptions.tokenizer,
            ...(preparedChallenges ? { preparedChallenges } : {}),
          },
        });
      } catch (cause) {
        error.set(pelicanError(cause, t));
      } finally {
        setPreparingImages(false);
        setBusy(false);
      }
      return;
    }

    if (!providerMode && !model.trim()) return failField('model');
    if (providerMode && (!providerTargets.length || !providersValid)) return failField('providers');
    if (!prompt.trim()) return failField('prompt');
    if (!providerMode && !selectedIds.length) return failField('accounts');
    setBusy(true);
    try {
      await useCodexPelicanStore.getState().start({
        mode: 'benchmark',
        accountIds: providerMode ? [] : selectedIds,
        ...(providerMode ? { providerTargets } : {}),
        prompt,
        model: providerMode ? providerTargets[0].model.trim() : model.trim(),
        effort,
        concurrency: parsedConcurrency,
      });
    } catch (cause) { error.set(pelicanError(cause, t)); }
    finally { setBusy(false); }
  };

  const matchedBenchmark = pelicanBenchmark(prompt);
  const currentBenchmark = customMode ? 'custom' : matchedBenchmark;
  const isPinned = Boolean(pinnedPrompt) && pinnedPrompt === prompt;
  const togglePinnedPrompt = async () => {
    if (busy || !prompt.trim()) return;
    fieldChanged();
    setBusy(true);
    try {
      // Unpinning the default keeps its text in the current draft.
      if (isPinned) setPrompt(prompt);
      await saveDurableUiSetting(CODEX_PELICAN_PINNED_PROMPT_KEY, isPinned ? '' : prompt);
    } catch {
      error.set(t('pelican.savePromptFailed'));
    } finally {
      setBusy(false);
    }
  };
  const benchmarkOptions = PELICAN_BENCHMARK_IDS.map((value) => ({ value, label: pelicanBenchmarkLabel(value, t) }));
  if (!PELICAN_BENCHMARK_IDS.includes(currentBenchmark)) {
    benchmarkOptions.splice(benchmarkOptions.length - 1, 0, {
      value: currentBenchmark,
      label: `${pelicanBenchmarkLabel(currentBenchmark, t)} · ${t('pelican.legacyCase')}`,
    });
  }

  const showAccountPicker = fingerprintMode ? !providerMode : !providerMode;
  const showProviderPicker = fingerprintMode ? providerMode : providerMode;
  const mainRequestsCount = totalFingerprintTargets * 3;

  return (
    <form className="pelican-setup" ref={formRef} onSubmit={(event) => { event.preventDefault(); void submit(); }}>
      <div className="pelican-mode-switcher" role="tablist" aria-label={t('pelican.fingerprint.modeSwitchAria')}>
        <button
          type="button"
          role="tab"
          aria-selected={!fingerprintMode}
          className={`btn pelican-mode-pill${!fingerprintMode ? ' is-active' : ''}`}
          disabled={busy}
          onClick={() => { setTestMode?.('benchmark'); fieldChanged(); }}
        >
          <Sparkles size={14} />
          {t('pelican.fingerprint.modeBenchmark')}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={fingerprintMode}
          className={`btn pelican-mode-pill${fingerprintMode ? ' is-active' : ''}`}
          disabled={busy}
          onClick={() => { setTestMode?.('fingerprint'); fieldChanged(); }}
        >
          <Fingerprint size={14} />
          {t('pelican.fingerprint.modeFingerprint')}
        </button>
      </div>

      {!fingerprintMode ? (
        <>
          <p className="pelican-muted">{t(providerMode ? 'pelican.providerDescription' : 'pelican.description')}</p>
          <p className="pelican-muted">{t('pelican.scoringHint')}</p>
          <label>{t('pelican.benchmark')}
            <SingleSelectDropdown
              value={currentBenchmark}
              ariaLabel={t('pelican.benchmark')}
              disabled={busy}
              options={benchmarkOptions}
              onChange={(value) => {
                const isCustom = value === 'custom';
                setCustomMode(isCustom);
                setPrompt(isCustom ? pinnedPrompt ?? '' : PELICAN_BENCHMARKS[value as PelicanBenchmark]);
                fieldChanged();
              }}
            />
          </label>
          <label>{t('pelican.prompt')}
            <textarea
              data-field="prompt"
              value={prompt}
              rows={4}
              maxLength={CODEX_PELICAN_MAX_PROMPT_LENGTH}
              disabled={busy}
              aria-invalid={fieldError === 'prompt'}
              onChange={(event) => { setPrompt(event.target.value); fieldChanged(); }}
            />
          </label>
          {fieldError === 'prompt' && <span className="pelican-field-error" role="alert">{t('pelican.required')}</span>}
          {(currentBenchmark === 'custom' || isPinned) && (
            <div className="pelican-actions">
              <button
                type="button"
                className="btn btn-secondary"
                disabled={busy || !prompt.trim()}
                onClick={() => void togglePinnedPrompt()}
              >
                {isPinned ? t('pelican.unpinPrompt') : pinnedPrompt ? t('pelican.replacePinnedPrompt') : t('pelican.pinPrompt')}
              </button>
            </div>
          )}
          <PelicanReference prompt={prompt} />
          <div className="pelican-fields">
            {!providerMode && (
              <label>{t('pelican.model')}
                <input
                  data-field="model"
                  value={model}
                  maxLength={128}
                  disabled={busy}
                  aria-invalid={fieldError === 'model'}
                  onChange={(event) => { setModel(event.target.value); fieldChanged(); }}
                />
                {fieldError === 'model' && <span className="pelican-field-error" role="alert">{t('pelican.required')}</span>}
                {presets.length > 0 && (
                  <SingleSelectDropdown
                    value={presets.find((preset) => preset.model === model)?.id ?? ''}
                    options={presets.map((preset) => ({ value: preset.id, label: preset.name }))}
                    placeholder={t('pelican.model')}
                    ariaLabel={t('pelican.model')}
                    disabled={busy}
                    onChange={(id) => {
                      const preset = presets.find((entry) => entry.id === id);
                      if (preset) { setModel(preset.model); setEffort(preset.default_reasoning_effort); fieldChanged(); }
                    }}
                  />
                )}
              </label>
            )}
            <label>{t('pelican.effort')}
              <SingleSelectDropdown
                value={effort}
                ariaLabel={t('pelican.effort')}
                disabled={busy}
                options={['low', 'medium', 'high', 'xhigh', 'max', 'ultra'].map((value) => ({
                  value,
                  label: t(`codex.wakeup.reasoningEfforts.${value}`),
                }))}
                onChange={(value) => { setEffort(value); fieldChanged(); }}
              />
            </label>
            <label>{t('pelican.effort')}
              <SingleSelectDropdown
                value={fingerprintEffort}
                ariaLabel={t('pelican.effort')}
                disabled={busy}
                options={[
                  { value: '', label: t('pelican.fingerprint.effortDefault') },
                  { value: 'none', label: t('pelican.fingerprint.effortNone') },
                  { value: 'minimal', label: t('pelican.fingerprint.effortMinimal') },
                  ...['low', 'medium', 'high', 'xhigh', 'max', 'ultra'].map((value) => ({
                    value,
                    label: t(`codex.wakeup.reasoningEfforts.${value}`),
                  })),
                ]}
                onChange={(value) => { setFingerprintEffort(value); fieldChanged(); }}
              />
            </label>
            <label>{t('pelican.concurrency')}
              <input
                data-field="concurrency"
                type="text"
                inputMode="numeric"
                value={concurrency}
                maxLength={8}
                placeholder={`1–${CODEX_PELICAN_MAX_CONCURRENCY}`}
                disabled={busy}
                aria-invalid={fieldError === 'concurrency'}
                aria-describedby={fieldError === 'concurrency' ? 'pelican-concurrency-error' : undefined}
                onChange={(event) => { concurrencyManuallyEdited.current = true; setConcurrency(event.target.value); fieldChanged(); }}
              />
              {fieldError === 'concurrency' && (
                <span id="pelican-concurrency-error" className="pelican-field-error" role="alert">
                  {t('pelican.error.invalidConcurrency')}
                </span>
              )}
            </label>
          </div>
          <p className="pelican-muted">{t('pelican.deliveryHelp')}</p>
        </>
      ) : (
        <>
          <p className="pelican-muted">{t('pelican.fingerprint.description')}</p>

          <div className="pelican-fp-bank-bar">
            <div className="pelican-fp-bank-info">
              <strong>{t('pelican.fingerprint.bankTitle')}</strong>
              <span className="pelican-muted">
                {dataLoading
                  ? t('common.loading')
                  : dataStatus?.ready
                    ? t('pelican.fingerprint.bankReady', {
                      models: dataStatus.modelCount ?? 0,
                      date: dataStatus.builtAt ? dataStatus.builtAt.slice(0, 10) : '—',
                    })
                    : t('pelican.fingerprint.bankWillDownload')}
              </span>
            </div>
            <button
              type="button"
              className="btn btn-secondary"
              disabled={busy || dataRefreshing}
              onClick={() => void handleRefreshData()}
            >
              <RefreshCw size={13} className={dataRefreshing ? 'pelican-spinner' : undefined} />
              {dataStatus?.ready ? t('pelican.fingerprint.bankRefresh') : t('pelican.fingerprint.bankDownloadNow')}
            </button>
          </div>

          <div className="pelican-fp-source-tabs">
            <button
              type="button"
              className={`btn pelican-tab${!providerMode ? ' is-active' : ''}`}
              disabled={busy}
              onClick={() => setSourceMode?.('accounts')}
            >
              {t('pelican.fingerprint.sourceAccounts')} ({selectedIds.length})
            </button>
            <button
              type="button"
              className={`btn pelican-tab${providerMode ? ' is-active' : ''}`}
              disabled={busy}
              onClick={() => setSourceMode?.('providers')}
            >
              {t('pelican.fingerprint.sourceProviders')} ({providerTargets.length})
            </button>
            <span className="pelican-muted pelican-fp-mixed-hint">{t('pelican.fingerprint.mixedBatchHint')}</span>
          </div>

          <div className="pelican-fields pelican-fp-fields">
            {(!providerMode || selectedIds.length > 0) && (
              <label>{t('pelican.fingerprint.accountModel')}
                <input
                  data-field="model"
                  value={model}
                  maxLength={128}
                  disabled={busy}
                  aria-invalid={fieldError === 'model'}
                  onChange={(event) => { setModel(event.target.value); fieldChanged(); }}
                />
                {fieldError === 'model' && <span className="pelican-field-error" role="alert">{t('pelican.required')}</span>}
                {presets.length > 0 && (
                  <SingleSelectDropdown
                    value={presets.find((preset) => preset.model === model)?.id ?? ''}
                    options={presets.map((preset) => ({ value: preset.id, label: preset.name }))}
                    placeholder={t('pelican.model')}
                    ariaLabel={t('pelican.model')}
                    disabled={busy}
                    onChange={(id) => {
                      const preset = presets.find((entry) => entry.id === id);
                      if (preset) { setModel(preset.model); fieldChanged(); }
                    }}
                  />
                )}
              </label>
            )}
            <label>{t('pelican.effort')}
              <SingleSelectDropdown
                value={fingerprintEffort}
                ariaLabel={t('pelican.effort')}
                disabled={busy}
                options={[
                  { value: '', label: t('pelican.fingerprint.effortDefault') },
                  { value: 'none', label: t('pelican.fingerprint.effortNone') },
                  { value: 'minimal', label: t('pelican.fingerprint.effortMinimal') },
                  ...['low', 'medium', 'high', 'xhigh', 'max', 'ultra'].map((value) => ({
                    value,
                    label: t(`codex.wakeup.reasoningEfforts.${value}`),
                  })),
                ]}
                onChange={(value) => { setFingerprintEffort(value); fieldChanged(); }}
              />
            </label>
            <label>{t('pelican.concurrency')}
              <input
                data-field="concurrency"
                type="text"
                inputMode="numeric"
                value={concurrency}
                maxLength={8}
                placeholder={`1–${CODEX_PELICAN_MAX_CONCURRENCY}`}
                disabled={busy}
                aria-invalid={fieldError === 'concurrency'}
                aria-describedby={fieldError === 'concurrency' ? 'pelican-concurrency-error' : undefined}
                onChange={(event) => { concurrencyManuallyEdited.current = true; setConcurrency(event.target.value); fieldChanged(); }}
              />
              {fieldError === 'concurrency' && (
                <span id="pelican-concurrency-error" className="pelican-field-error" role="alert">
                  {t('pelican.error.invalidConcurrency')}
                </span>
              )}
            </label>
          </div>
        </>
      )}

      {showProviderPicker && (
        <PelicanProviderSetup
          busy={busy}
          invalid={fieldError === 'providers'}
          mask={mask}
          onValidChange={setProvidersValid}
          onChange={fieldChanged}
        />
      )}

      {showAccountPicker && (
        <>
          <div className="pelican-section-heading">
            <strong>{t('pelican.accounts')} ({selectedIds.length}/{eligible.length})</strong>
            <button
              type="button"
              className="btn btn-secondary"
              disabled={busy || !filtered.length}
              onClick={() => {
                const allSelected = filtered.every(({ account }) => selected.has(account.id));
                updateSelectedAccounts((previous) => {
                  const next = new Set(previous);
                  filtered.forEach(({ account }) => (allSelected ? next.delete(account.id) : next.add(account.id)));
                  return next;
                });
                fieldChanged();
              }}
            >
              {t('common.selectAll')}
            </button>
          </div>
          <input
            type="search"
            value={search}
            placeholder={t('pelican.search')}
            aria-label={t('pelican.search')}
            onChange={(event) => setSearch(event.target.value)}
          />
          <div className="pelican-account-list" data-field="accounts" tabIndex={-1} aria-invalid={fieldError === 'accounts'}>
            {!eligible.length && <p>{t('pelican.emptyAccounts')}</p>}
            {filtered.map(({ account, context }) => (
              <label className="pelican-account-choice" key={account.id}>
                <input
                  type="checkbox"
                  checked={selected.has(account.id)}
                  disabled={busy}
                  onChange={() => {
                    updateSelectedAccounts((previous) => {
                      const next = new Set(previous);
                      if (next.has(account.id)) next.delete(account.id);
                      else next.add(account.id);
                      return next;
                    });
                    fieldChanged();
                  }}
                />
                <span className="pelican-account-identity">
                  <span>{mask(account.email || account.id)}</span>
                  {context.length > 0 && <small className="pelican-account-context">{context.map(mask).join(' · ')}</small>}
                  {account.tags?.length ? <small className="pelican-account-tags">{account.tags.join(' · ')}</small> : null}
                </span>
                <PelicanAccountSummary account={account} />
              </label>
            ))}
          </div>
          {fieldError === 'accounts' && <span className="pelican-field-error" role="alert">{t('pelican.selectAccounts')}</span>}
          <p className="pelican-muted">{t('pelican.accountHelp')}</p>
        </>
      )}

      {fingerprintMode && (
        <details className="pelican-fp-advanced" open={fingerprintOptions.image || fingerprintOptions.tokenizer}>
          <summary>{t('pelican.fingerprint.advancedOptions')}</summary>
          <div className="pelican-fp-option-list">
            <label className="pelican-fp-option-row">
              <input
                type="checkbox"
                checked={fingerprintOptions.image}
                disabled={busy}
                onChange={(event) => {
                  updateFingerprintOptions?.({ image: event.target.checked });
                  fieldChanged();
                }}
              />
              <span>
                <strong>{t('pelican.fingerprint.imageModeLabel')}</strong>
                <small className="pelican-muted">{t('pelican.fingerprint.imageModeHelp')}</small>
              </span>
            </label>
            <label className="pelican-fp-option-row">
              <input
                type="checkbox"
                checked={fingerprintOptions.tokenizer}
                disabled={busy}
                onChange={(event) => {
                  updateFingerprintOptions?.({ tokenizer: event.target.checked });
                  fieldChanged();
                }}
              />
              <span>
                <strong>{t('pelican.fingerprint.tokenizerOptionLabel')}</strong>
                <small className="pelican-muted">{t('pelican.fingerprint.tokenizerOptionHelp')}</small>
              </span>
            </label>
          </div>
        </details>
      )}

      <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />

      <div className="pelican-actions pelican-setup-footer">
        {fingerprintMode && (
          <span className="pelican-muted pelican-fp-cost-summary">
            {t('pelican.fingerprint.requestSummary', {
              targets: totalFingerprintTargets,
              requests: mainRequestsCount,
            })}
            {fingerprintOptions.tokenizer && totalFingerprintTargets > 0
              ? ` · ${t('pelican.fingerprint.probeExtraSummary', { max: totalFingerprintTargets * 22 })}`
              : ''}
          </span>
        )}
        <button className="btn btn-primary" type="submit" disabled={busy}>
          {preparingImages
            ? t('pelican.fingerprint.preparingImages')
            : busy
              ? t('common.loading')
              : fingerprintMode
                ? t('pelican.fingerprint.startAction')
                : t('pelican.start')}
        </button>
      </div>
    </form>
  );
}
