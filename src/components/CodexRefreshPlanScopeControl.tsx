import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { useCodexAccountStore } from '../stores/useCodexAccountStore';
import { isStandardCodexOAuthAccount } from '../types/codex';
import {
  ALL_CODEX_AUTO_REFRESH_PLAN_KEYS,
  buildCodexAutoRefreshPlanOptions,
  sanitizeCodexAutoRefreshPlanKeys,
} from '../utils/codexAutoRefreshPlanScope';
import './codex/CodexApiSetting.css';
import './CodexRefreshPlanScopeControl.css';

export function CodexRefreshPlanScopeControl({ value, onChange, disabled = false }: {
  value?: readonly string[];
  onChange: (value: string[]) => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  const accounts = useCodexAccountStore((state) => state.accounts);
  const options = useMemo(() => buildCodexAutoRefreshPlanOptions(
    accounts.filter(isStandardCodexOAuthAccount),
  ), [accounts]);
  const selected = sanitizeCodexAutoRefreshPlanKeys(value);
  return <div className="codex-api-setting codex-refresh-scope">
    <div className="codex-refresh-scope-heading">
      <strong className="codex-api-setting-title">{t('codex.autoRefreshScope.label')}</strong>
      <div className="codex-refresh-scope-actions">
        <button type="button" className="workspace-plain-btn" disabled={disabled || selected.length === options.length}
          onClick={() => onChange([...ALL_CODEX_AUTO_REFRESH_PLAN_KEYS])}>{t('common.selectAll')}</button>
        <button type="button" className="workspace-plain-btn" disabled={disabled || selected.length === 0}
          onClick={() => onChange([])}>{t('common.clearAll')}</button>
      </div>
    </div>
    <p className="codex-refresh-scope-description">{t('codex.autoRefreshScope.description')}</p>
    <div className="codex-refresh-scope-options" role="group" aria-label={t('codex.autoRefreshScope.label')}>
      {options.map(({ key, count }) => (
        <label key={key} className="codex-refresh-scope-option">
          <input
            type="checkbox"
            checked={selected.includes(key)}
            disabled={disabled}
            onChange={event => onChange(sanitizeCodexAutoRefreshPlanKeys(
              event.target.checked ? [...selected, key] : selected.filter(item => item !== key),
            ))}
          />
          <span>{t('codex.autoRefreshScope.plans.' + key)}</span>
          <span className="codex-refresh-scope-count">{count}</span>
        </label>
      ))}
    </div>
  </div>;
}
