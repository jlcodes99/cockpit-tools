import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useStore, type StoreApi } from 'zustand';
import { ChevronDown } from 'lucide-react';
import type { Account } from '../types/account';
import type { CodexAccount } from '../types/codex';
import { getPlatformPlanBadge, platformPlanBadgeClasses } from '../presentation/platformPlanBadge';
import { resolveCodexAccountDisplayName } from '../utils/codexAccountDisplayName';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue, PRIVACY_MODE_CHANGED_EVENT } from '../utils/privacy';
import { SingleSelectDropdown } from './SingleSelectDropdown';
import {
  ACCOUNT_REFRESH_OVERRIDES_KEY, loadAccountRefreshOverrides, refreshLimit,
  removeAccountRefreshOverride, sanitizeCurrentAccountRefreshMinutes, setAccountRefreshMinutes,
  type CurrentAccountRefreshPlatform,
} from '../utils/currentAccountRefresh';
import { subscribeDurableUiSetting } from '../utils/durableUiSettings';
import { useGitHubCopilotAccountStore } from '../stores/useGitHubCopilotAccountStore';
import { useWindsurfAccountStore } from '../stores/useWindsurfAccountStore';
import { useKiroAccountStore } from '../stores/useKiroAccountStore';
import { useCursorAccountStore } from '../stores/useCursorAccountStore';
import { useGrokAccountStore } from '../stores/useGrokAccountStore';
import { useClaudeAccountStore } from '../stores/useClaudeAccountStore';
import { useCodebuddyAccountStore } from '../stores/useCodebuddyAccountStore';
import { useCodebuddyCnAccountStore } from '../stores/useCodebuddyCnAccountStore';
import { useMinimaxCodeAccountStore } from '../stores/useMinimaxCodeAccountStore';
import { useQoderAccountStore } from '../stores/useQoderAccountStore';
import { useZcodeAccountStore } from '../stores/useZcodeAccountStore';
import { useT3codeAccountStore } from '../stores/useT3codeAccountStore';
import { useTraeAccountStore } from '../stores/useTraeAccountStore';
import { useZedAccountStore } from '../stores/useZedAccountStore';
import { getGitHubCopilotAccountDisplayEmail } from '../types/githubCopilot';
import { getWindsurfAccountDisplayEmail } from '../types/windsurf';
import { getKiroAccountDisplayEmail } from '../types/kiro';
import { getCursorAccountDisplayEmail } from '../types/cursor';
import { getGrokAccountDisplayEmail } from '../types/grok';
import { getClaudeAccountDisplayEmail } from '../types/claude';
import { getCodebuddyAccountDisplayEmail } from '../types/codebuddy';
import { getMinimaxCodeAccountDisplayEmail } from '../types/minimaxCode';
import { getQoderAccountDisplayEmail } from '../types/qoder';
import { getZcodeAccountDisplayEmail } from '../types/zcode';
import { getT3codeAccountDisplayEmail } from '../types/t3code';
import {
  getTraeAccountDisplayEmail,
  getTraeAccountPlatformId,
} from '../types/trae';
import { getZedAccountDisplayEmail } from '../types/zed';
import { useQoderCnAccountStore } from '../stores/useQoderCnAccountStore';
import { useWorkbuddyAccountStore } from '../stores/useWorkbuddyAccountStore';
import { useWorkbuddyAiAccountStore } from '../stores/useWorkbuddyAiAccountStore';
import { getWorkbuddyAccountDisplayEmail } from '../types/workbuddy';
import './AccountRefreshSettings.css';

type Owner = Exclude<CurrentAccountRefreshPlatform, 'ghcp' | 'claude'> | 'github-copilot' | 'claude_manager';
type AccountModel = Parameters<typeof getPlatformPlanBadge<Owner>>[1] & { id: string };
type DisplayRow = { account: AccountModel; email: string; label?: string };
type Target = { platform: CurrentAccountRefreshPlatform; quick?: boolean };
type Store<T> = Pick<StoreApi<{
  accounts: T[]; loading: boolean; error: string | null; fetchAccounts: () => Promise<void>;
}>, 'subscribe' | 'getState' | 'getInitialState'>;
const presets = [1, 2, 5, 10, 15];

// Settings and quick settings share the app's existing account stores. Only mount the selected platform.
export function AccountRefreshSettings({ platform, quick, antigravityAccounts, codexAccounts }: Target & {
  antigravityAccounts: Account[];
  codexAccounts: CodexAccount[];
}) {
  const { t } = useTranslation();
  const fromStore = <T extends AccountModel,>(store: Store<T>, email: (account: T) => string, include?: (account: T) => boolean) =>
    <ProviderRefreshSettings platform={platform} quick={quick} store={store} email={email} include={include} />;
  switch (platform) {
    case 'antigravity':
      return <RefreshList platform={platform} quick={quick}
        rows={antigravityAccounts.map(account => ({ account, email: account.email }))} />;
    case 'codex':
      return <RefreshList platform={platform} quick={quick} rows={codexAccounts.map(account => ({
        account, email: account.email, label: resolveCodexAccountDisplayName(account, t('common.apiKeyAccount')),
      }))} />;
    case 'claude': return fromStore(useClaudeAccountStore, getClaudeAccountDisplayEmail);
    case 'ghcp': return fromStore(useGitHubCopilotAccountStore, getGitHubCopilotAccountDisplayEmail);
    case 'windsurf': return fromStore(useWindsurfAccountStore, getWindsurfAccountDisplayEmail);
    case 'kiro': return fromStore(useKiroAccountStore, getKiroAccountDisplayEmail);
    case 'cursor': return fromStore(useCursorAccountStore, getCursorAccountDisplayEmail);
    case 'grok': return fromStore(useGrokAccountStore, getGrokAccountDisplayEmail);
    case 'codebuddy': return fromStore(useCodebuddyAccountStore, getCodebuddyAccountDisplayEmail);
    case 'codebuddy_cn': return fromStore(useCodebuddyCnAccountStore, getCodebuddyAccountDisplayEmail);
    case 'minimaxcode': return fromStore(useMinimaxCodeAccountStore, getMinimaxCodeAccountDisplayEmail);
    case 'qoder': return fromStore(useQoderAccountStore, getQoderAccountDisplayEmail);
    case 'zcode': return fromStore(useZcodeAccountStore, getZcodeAccountDisplayEmail);
    case 't3code': return fromStore(useT3codeAccountStore, getT3codeAccountDisplayEmail);
    case 'zed': return fromStore(useZedAccountStore, getZedAccountDisplayEmail);
    case 'qoder_cn': return fromStore(useQoderCnAccountStore, getQoderAccountDisplayEmail);
    case 'workbuddy': return fromStore(useWorkbuddyAccountStore, getWorkbuddyAccountDisplayEmail);
    case 'workbuddy_ai': return fromStore(useWorkbuddyAiAccountStore, getWorkbuddyAccountDisplayEmail);
    case 'trae':
    case 'trae_cn':
    case 'trae_solo':
    case 'trae_solo_cn':
      return fromStore(useTraeAccountStore, account => account.email || getTraeAccountDisplayEmail(account),
        account => getTraeAccountPlatformId(account) === platform);
  }
}

function ProviderRefreshSettings<T extends AccountModel>({ platform, quick, store, email, include }: Target & {
  store: Store<T>; email: (account: T) => string; include?: (account: T) => boolean;
}) {
  const { t } = useTranslation();
  const accounts = useStore(store, state => state.accounts);
  const loading = useStore(store, state => state.loading);
  const error = useStore(store, state => state.error);
  useEffect(() => {
    const state = store.getState();
    if (!state.accounts.length && !state.loading) void state.fetchAccounts();
  }, [store]);
  if (!accounts.length && (loading || error)) {
    return <div className={quick ? 'qs-section' : 'settings-row'}>
      <span className={quick ? 'qs-section-header' : 'row-title'}>{t('settings.general.accountLevelRefreshTitle')}</span>
      {loading ? <span role="status">{t('common.loading')}</span> : <>
        <span className="refresh-settings-error" role="alert">{error}</span>
        <button type="button" className="btn btn-secondary" onClick={() => void store.getState().fetchAccounts()}>{t('common.retry')}</button>
      </>}
    </div>;
  }
  const visible = include ? accounts.filter(include) : accounts;
  return <RefreshList platform={platform} quick={quick} rows={visible.map(account => ({ account, email: email(account) }))} />;
}

function RefreshList({ platform, quick, rows }: Target & { rows: DisplayRow[] }) {
  const { t } = useTranslation();
  const [overrides, setOverrides] = useState(loadAccountRefreshOverrides);
  const [privateMode, setPrivateMode] = useState(isPrivacyModeEnabledByDefault);
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<string>();
  useEffect(() => {
    const reload = () => setOverrides(loadAccountRefreshOverrides());
    const unsubscribe = subscribeDurableUiSetting(ACCOUNT_REFRESH_OVERRIDES_KEY, reload);
    const updatePrivacy = () => setPrivateMode(isPrivacyModeEnabledByDefault());
    window.addEventListener(PRIVACY_MODE_CHANGED_EVENT, updatePrivacy);
    reload();
    return () => {
      unsubscribe();
      window.removeEventListener(PRIVACY_MODE_CHANGED_EVENT, updatePrivacy);
    };
  }, []);

  if (!rows.length) return null;
  const owner = platform === 'ghcp' ? 'github-copilot' : platform === 'claude' ? 'claude_manager' : platform;
  const values = overrides[platform] ?? {};
  const count = rows.filter(({ email }) => values[email] !== undefined).length;
  const minutes = t('settings.general.minutes');
  return (
    <div className={`refresh-settings ${quick ? 'qs-section' : 'settings-row'}`}>
      <div className={quick ? undefined : 'row-label'}>
        <div className={quick ? 'qs-section-header' : 'row-title'}>{t('settings.general.accountLevelRefreshTitle')}</div>
        <div className={quick ? 'qs-hint' : 'row-desc'}>{t('settings.general.accountLevelRefreshDesc')}</div>
      </div>
      <button type="button" className="btn btn-secondary refresh-settings-toggle" aria-expanded={open}
        onClick={() => setOpen(!open)}>
        {open ? t('common.collapse') : count ? t('settings.general.accountLevelRefreshSummaryActive', { count })
          : t('settings.general.accountLevelRefreshSummary')}
        <ChevronDown size={14} aria-hidden />
      </button>
      {open && <div className="refresh-settings-list">
        {rows.map(({ account, email, label }) => {
          const name = maskSensitiveValue(label || email, privateMode) || t('common.unknown');
          const badge = getPlatformPlanBadge(owner, account, t);
          const value = values[email];
          const intervals = value > 0 && !presets.includes(value) ? [...presets, value] : presets;
          return (
            <div key={account.id} className="refresh-settings-item">
              <span className="refresh-settings-account">
                <span className="refresh-settings-name" dir="auto" title={name}>{name}</span>
                <span className={platformPlanBadgeClasses(owner, badge.className)} title={badge.title || badge.label}>{badge.label}</span>
              </span>
              {editing === account.id ? (
                <div className={quick ? 'qs-inline-input' : 'settings-inline-input'}>
                  <input type="number" min={1} max={refreshLimit(platform)} autoFocus aria-label={name}
                    className={quick ? 'qs-select qs-select--input-mode qs-select--with-unit' : 'settings-select settings-select--input-mode settings-select--with-unit'}
                    defaultValue={value > 0 ? value : 1}
                    onKeyDown={event => {
                      if (event.key === 'Enter') {
                        event.preventDefault();
                        event.currentTarget.blur();
                      }
                    }}
                    onBlur={event => {
                      const raw = event.target.value;
                      if (raw) setAccountRefreshMinutes(platform, email, sanitizeCurrentAccountRefreshMinutes(raw, platform));
                      setEditing(undefined);
                    }}
                  />
                  <span className={quick ? 'qs-input-unit' : 'settings-input-unit'}>{minutes}</span>
                </div>
              ) : (
                <SingleSelectDropdown
                  className={quick ? 'qs-dropdown' : 'settings-dropdown settings-dropdown--compact'}
                  value={value === undefined ? 'inherit' : String(value)}
                  ariaLabel={name}
                  onChange={next => {
                    if (next === 'custom') setEditing(account.id);
                    else if (next === 'inherit') removeAccountRefreshOverride(platform, email);
                    else setAccountRefreshMinutes(platform, email, Number(next));
                  }}
                  options={[
                    { value: 'inherit', label: t('settings.general.accountLevelRefreshInherit') },
                    { value: '-1', label: t('settings.general.autoRefreshDisabled') },
                    ...intervals.map(n => ({ value: String(n), label: `${n} ${minutes}` })),
                    { value: 'custom', label: t('settings.general.autoRefreshCustom') },
                  ]}
                />
              )}
            </div>
          );
        })}
      </div>}
    </div>
  );
}
