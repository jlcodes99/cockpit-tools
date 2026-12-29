import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { isCodexApiKeyAccount, type CodexAccount } from '../../types/codex';
import './CodexAppEnhancementSettings.css';

interface EnhancementConfig {
  codex_app_api_quota_compat_enabled: boolean;
  codex_app_native_predictions_enabled: boolean;
  codex_app_ssh_predictions_enabled: boolean;
}

const DEFAULTS: EnhancementConfig = {
  codex_app_api_quota_compat_enabled: true,
  codex_app_native_predictions_enabled: true,
  codex_app_ssh_predictions_enabled: false,
};
const KEY = 'settings.general.codexEnhancements.';
const SWITCHES = [
  ['codex_app_api_quota_compat_enabled', 'quotaCompat'],
  ['codex_app_native_predictions_enabled', 'nativePredictions'],
] as const;

type Choice = 'inherit' | 'allow' | 'deny';
type Target = { scope: 'subscription' | 'api' } | { scope: 'provider' | 'account'; id: string };
interface PredictionSettings {
  enabled: boolean;
  policy: {
    subscription: Choice;
    api: Choice;
    providers: Record<string, Choice>;
    accounts: Record<string, Choice>;
  };
}

async function boundedInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      invoke<T>(command, args),
      new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new Error('common.configSaveTimeout')), 10_000);
      }),
    ]);
  } finally {
    if (timer) clearTimeout(timer);
  }
}

/** Load once per settings surface, never once per account row. */
export function useCodexPredictionRules(active: boolean) {
  const [settings, setSettings] = useState<PredictionSettings>();
  const [error, setError] = useState('');
  const [pending, setPending] = useState(false);
  const generation = useRef(0);
  const saving = useRef(false);
  const reloadAfterSave = useRef(false);
  const load = useCallback(async () => {
    if (saving.current) {
      reloadAfterSave.current = true;
      return;
    }
    const id = ++generation.current;
    setPending(true);
    setError('');
    try {
      const next = await boundedInvoke<PredictionSettings>('get_codex_prediction_settings');
      if (id === generation.current) setSettings(next);
    } catch (cause) {
      if (id === generation.current) setError(String(cause));
    } finally {
      if (id === generation.current) setPending(false);
    }
  }, []);
  useEffect(() => {
    if (!active) return;
    void load();
    const refresh = () => void load();
    const otherRulesUpdated = () => {
      // The saving surface already has the atomic result from the command.
      if (!saving.current) void load();
    };
    window.addEventListener('config-updated', refresh);
    window.addEventListener('codex-prediction-rules-updated', otherRulesUpdated);
    return () => {
      reloadAfterSave.current = false;
      generation.current += 1;
      window.removeEventListener('config-updated', refresh);
      window.removeEventListener('codex-prediction-rules-updated', otherRulesUpdated);
    };
  }, [active, load]);
  const save = async (target: Target, choice: string) => {
    if (!active || saving.current || pending || !settings?.enabled) return;
    saving.current = true;
    const id = ++generation.current;
    setPending(true);
    setError('');
    try {
      const next = await boundedInvoke<PredictionSettings>('set_codex_prediction_policy', { target, choice });
      if (id === generation.current) setSettings(next);
      window.dispatchEvent(new Event('codex-prediction-rules-updated'));
    } catch (cause) {
      if (id === generation.current) setError(String(cause));
    } finally {
      saving.current = false;
      if (id === generation.current) setPending(false);
      if (reloadAfterSave.current) {
        reloadAfterSave.current = false;
        void load();
      }
    }
  };
  return { settings, error, pending, load, save };
}

type Rules = ReturnType<typeof useCodexPredictionRules>;

export function CodexPredictionChoice({ rules, target, label, disabled }: {
  rules: Rules; target: Target; label: string; disabled?: boolean;
}) {
  const { t } = useTranslation();
  const policy = rules.settings?.policy;
  const choice = target.scope === 'provider' ? policy?.providers[target.id]
    : target.scope === 'account' ? policy?.accounts[target.id]
    : target.scope === 'api' ? policy?.api : policy?.subscription;
  return (
    <div className="codex-prediction-choice">
      <span title={label}>{label}</span>
      <SingleSelectDropdown variant="compact" value={choice ?? 'inherit'} ariaLabel={label}
        disabled={disabled || rules.pending || !rules.settings?.enabled}
        options={(['inherit', 'allow', 'deny'] as const).map(value => ({
          value, label: t(KEY + 'predictions.' + value),
        }))}
        menuWidth={210} onChange={value => void rules.save(target, value)} />
    </div>
  );
}

export function CodexPredictionDefaults({ rules, accounts, disabled, onError }: {
  rules: Rules; accounts?: CodexAccount[]; disabled?: boolean; onError?: (error: string | null) => void;
}) {
  const { t } = useTranslation();
  const message = rules.error ? t(KEY + 'configFailed', {
    error: rules.error.includes('common.configSaveTimeout') ? t('common.configSaveTimeout') : rules.error,
  }) : '';
  const feedback = useRef<HTMLDivElement>(null);
  const reported = useRef(false);
  useEffect(() => {
    if (onError && (message || reported.current)) {
      onError(message || null);
      reported.current = Boolean(message);
    }
    if (message && !onError) {
      const disclosure = feedback.current?.closest('details');
      if (disclosure) disclosure.open = true;
      feedback.current?.scrollIntoView({ block: 'nearest' });
    }
  }, [message, onError]);
  const providers = new Map<string, string>();
  for (const account of accounts ?? []) {
    const id = account.api_provider_id?.trim();
    if (id && isCodexApiKeyAccount(account) && (id.startsWith('cmp_') || id.startsWith('preset_'))) {
      providers.set(id, account.api_provider_name?.trim() || id);
    }
  }
  return (
    <div className="codex-prediction-defaults">
      {rules.settings && <div className="codex-prediction-options">
        {(['subscription', 'api'] as const).map(scope => (
          <CodexPredictionChoice key={scope} rules={rules} disabled={disabled}
            label={t(KEY + 'predictions.' + scope)} target={{ scope }} />
        ))}
        {[...providers].map(([id, name]) => (
          <CodexPredictionChoice key={id} rules={rules} disabled={disabled}
            label={name} target={{ scope: 'provider', id }} />
        ))}
      </div>}
      {rules.settings && <p>{t(KEY + (rules.settings.enabled ? 'predictions.hint' : 'predictions.off'))}</p>}
      {rules.pending && !rules.settings && <span role="status">{t('common.loading')}</span>}
      {message && <div ref={feedback} className="codex-app-enhancements-error" role="alert">
        {!onError && <span>{message}</span>}
        <button className="btn btn-secondary compact" type="button" disabled={rules.pending}
          onClick={() => void rules.load()}>{t('common.retry')}</button>
      </div>}
    </div>
  );
}

/** Shared by the general page and Codex quick settings; saves only its own changed fields. */
export function CodexAppEnhancementSettings({ variant = 'settings', onError }: {
  variant?: 'settings' | 'quick';
  /** Quick settings keeps non-field errors in its fixed dialog error area. */
  onError?: (message: string | null) => void;
}) {
  const { t } = useTranslation();
  const [config, setConfig] = useState(DEFAULTS);
  const [loading, setLoading] = useState(true);
  const [loaded, setLoaded] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const busy = useRef(false);
  const revision = useRef(0);
  const alive = useRef(true);
  const reportedError = useRef(false);
  const errorRef = useRef<HTMLDivElement>(null);
  const descriptionId = useId();
  const quick = variant === 'quick';
  const predictions = useCodexPredictionRules(true);

  const load = useCallback(async () => {
    if (busy.current) return;
    const current = ++revision.current;
    setLoading(true);
    setError('');
    try {
      const value = await boundedInvoke<Partial<EnhancementConfig>>('get_general_config');
      if (!alive.current || current !== revision.current) return;
      const next = { ...DEFAULTS, ...value };
      setConfig(next);
      setLoaded(true);
    } catch (cause) {
      if (alive.current && current === revision.current) setError(String(cause));
    } finally {
      if (alive.current && current === revision.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    void load();
    const updated = () => { void load(); };
    window.addEventListener('config-updated', updated);
    return () => {
      alive.current = false;
      revision.current += 1;
      window.removeEventListener('config-updated', updated);
    };
  }, [load]);

  const errorMessage = error ? t(KEY + 'configFailed', {
    error: error.includes('common.configSaveTimeout') ? t('common.configSaveTimeout') : error,
  }) : '';

  useEffect(() => {
    if (onError && (errorMessage || reportedError.current)) {
      onError(errorMessage || null);
      reportedError.current = Boolean(errorMessage);
    }
  }, [errorMessage, onError]);

  useEffect(() => {
    if (error && !onError) errorRef.current?.scrollIntoView({ block: 'nearest' });
  }, [error, onError]);

  const save = async (updates: Partial<EnhancementConfig>) => {
    if (!loaded || busy.current || loading) return;
    busy.current = true;
    revision.current += 1;
    setSaving(true);
    setError('');
    try {
      await boundedInvoke('patch_general_config', { updates });
      if (!alive.current) return;
      setConfig(previous => ({ ...previous, ...updates }));
      window.dispatchEvent(new Event('config-updated'));
    } catch (cause) {
      if (alive.current) setError(String(cause));
    } finally {
      busy.current = false;
      if (alive.current) setSaving(false);
    }
  };

  const disabled = !loaded || loading || saving;
  const sshAllowed = config.codex_app_native_predictions_enabled && !!predictions.settings
    && predictions.settings.policy.api !== 'deny';

  return (
    <div className={`codex-app-enhancements codex-app-enhancements--${variant}`}>
      {SWITCHES.map(([field, label]) => (
        <div key={field} className="codex-app-enhancement-option">
          <div className={quick ? 'qs-row' : 'settings-row'}>
            <div className={quick ? 'qs-row-label' : 'row-label'}>
              <div className={quick ? undefined : 'row-title'}>{t(KEY + label)}</div>
              {!quick && <div id={`${descriptionId}-${label}`} className="row-desc">{t(KEY + label + 'Desc')}</div>}
            </div>
            <div className={quick ? 'qs-row-control' : 'row-control'}>
              <label className={quick ? 'qs-switch' : 'switch'}>
                <input type="checkbox" checked={config[field]} disabled={disabled}
                  aria-label={t(KEY + label)}
                  aria-describedby={`${descriptionId}-${label}`}
                  onChange={event => void save({ [field]: event.target.checked })} />
                <span className={quick ? 'qs-switch-slider' : 'slider'} />
              </label>
            </div>
          </div>
          {quick && <div id={`${descriptionId}-${label}`} className="qs-hint">{t(KEY + label + 'Desc')}</div>}
          {field === 'codex_app_native_predictions_enabled' && (
            <div className="codex-tab-settings" role="group" aria-label={t(KEY + label)}>
              <CodexPredictionDefaults rules={predictions} disabled={disabled || !config[field]} onError={onError} />
              <div className="codex-ssh-predictions">
                <div>
                  <div id={descriptionId + '-ssh-title'}>{t(KEY + 'predictions.ssh')}</div>
                  <p id={descriptionId + '-ssh-hint'}>{t(KEY + 'predictions.sshHint')}</p>
                </div>
                <label className={quick ? 'qs-switch' : 'switch'}>
                  <input type="checkbox" checked={sshAllowed && config.codex_app_ssh_predictions_enabled}
                    disabled={disabled || predictions.pending || !sshAllowed}
                    aria-labelledby={descriptionId + '-ssh-title'} aria-describedby={descriptionId + '-ssh-hint'}
                    onChange={event => void save({ codex_app_ssh_predictions_enabled: event.target.checked })} />
                  <span className={quick ? 'qs-switch-slider' : 'slider'} />
                </label>
              </div>
            </div>
          )}
        </div>
      ))}
      {(loading || saving) && <div className="codex-app-enhancements-status" role="status">{t(saving ? 'common.saving' : 'common.loading')}</div>}
      {error && <div ref={errorRef} className="codex-app-enhancements-error" role="alert">
        {!onError && <span>{errorMessage}</span>}
        <button type="button" className="btn btn-secondary" disabled={saving || loading} onClick={() => { void load(); }}>{t('common.retry')}</button>
      </div>}
    </div>
  );
}
