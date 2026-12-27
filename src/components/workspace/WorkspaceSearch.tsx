import { useTranslation } from 'react-i18next';
import { Search, X } from 'lucide-react';
import { searchKeys, searchShortcut } from './workspaceShortcuts';

export function WorkspaceSearch({ label, value, onChange }: {
  label: string; value: string; onChange: (value: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="workspace-search">
      <Search size={16} aria-hidden />
      <input aria-label={label} placeholder={label} title={`${label} · ${searchShortcut}`} aria-keyshortcuts={searchKeys} type="text" autoComplete="off"
        spellCheck={false} value={value} onChange={event => onChange(event.target.value)}
        onKeyDown={event => {
          if (event.key === 'Escape' && !event.nativeEvent.isComposing) onChange('');
        }} />
      {value && <button type="button" className="workspace-icon-btn" title={t('common.clear')}
        aria-label={t('common.clear')} onClick={() => onChange('')}><X size={14} /></button>}
    </div>
  );
}
