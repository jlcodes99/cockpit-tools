import { useId, type Ref } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, RefreshCw } from 'lucide-react';

interface Props {
  inputRef: Ref<HTMLInputElement>;
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  submitting: boolean;
  ready: boolean;
  completed?: boolean;
}

export function AntigravityAuthorizationCode({
  inputRef, value, onChange, onSubmit, submitting, ready, completed,
}: Props) {
  const { t } = useTranslation();
  const id = useId();
  const disabled = !ready || !value.trim() || submitting || completed;
  return (
    <div className="oauth-link antigravity-auth-code">
      <label htmlFor={id}>{t('common.shared.oauth.codeLabel')}</label>
      <input
        id={id}
        ref={inputRef}
        type="text"
        autoComplete="off"
        spellCheck={false}
        value={value}
        onChange={event => onChange(event.target.value)}
        placeholder={t('accounts.oauth.unifiedCallbackPlaceholder')}
        readOnly={submitting || completed}
        onKeyDown={event => {
          if (event.key !== 'Enter' || event.nativeEvent.isComposing) return;
          event.preventDefault();
          if (!disabled) onSubmit();
        }}
      />
      <button type="button" className="btn btn-primary" onClick={onSubmit} disabled={disabled}>
        {submitting ? <RefreshCw size={16} className="loading-spinner" /> : <Check size={16} />}
        {t(submitting ? 'accounts.oauth.authorizing' : 'common.shared.oauth.confirmCode')}
      </button>
    </div>
  );
}
