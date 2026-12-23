import { AlertTriangle } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { AntigravityLoginMode } from '../../services/accountService';
import { SingleSelectDropdown } from '../SingleSelectDropdown';

interface Props {
  value: AntigravityLoginMode;
  onChange: (mode: AntigravityLoginMode) => void;
  disabled: boolean;
}

export function AntigravityLoginModeSelect({ value, onChange, disabled }: Props) {
  const { t } = useTranslation();
  const label = t('accounts.oauth.method');
  return (
    <div className="antigravity-login-mode">
      <div className="antigravity-login-mode-row">
        <span title={label}>{label}</span>
        <SingleSelectDropdown
          variant="compact"
          ariaLabel={label}
          value={value}
          disabled={disabled}
          options={[
            { value: 'unified', label: t('accounts.oauth.unifiedRecommended') },
            { value: 'legacy', label: t('accounts.oauth.legacyCompatibility') },
          ]}
          onChange={mode => {
            if (mode === 'unified' || mode === 'legacy') onChange(mode);
          }}
        />
      </div>
      {value === 'legacy' && (
        <div className="antigravity-login-mode-warning" role="status">
          <AlertTriangle size={14} aria-hidden />
          <span>{t('accounts.oauth.legacyWarning')}</span>
        </div>
      )}
    </div>
  );
}
