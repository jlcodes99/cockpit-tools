import { ChevronDown, ListFilter } from 'lucide-react';
import { useTranslation } from 'react-i18next';

interface Props {
  models: { id: string; name: string }[];
  selectedIds: readonly string[];
  onChange: (ids: string[]) => void;
  disabled?: boolean;
}

export function CodexVisibleModelPicker({ models, selectedIds, onChange, disabled }: Props) {
  const { t } = useTranslation();
  const selected = new Set(selectedIds);
  const count = models.filter(({ id }) => selected.has(id)).length;
  if (!models.length) return null;
  return (
    <details className="codex-visible-models">
      <summary>
        <span>{t('codex.modelManagement.selectVisible')}</span>
        <span className="codex-visible-models-count">{count}/{models.length}</span>
        <ChevronDown size={15} aria-hidden="true" />
      </summary>
      <div className="codex-visible-models-content">
        <button type="button" className="btn btn-secondary btn-sm"
          onClick={() => onChange(models.map(({ id }) => id))}
          disabled={disabled || count === models.length}>
          {t('common.selectAll')}
        </button>
        <div className="codex-visible-models-options">
          {models.map(({ id, name }) => {
            const checked = selected.has(id);
            return (
              <div key={id} className="codex-visible-models-option">
                <label className="codex-launch-preview-checkbox" title={id === name ? id : `${name} · ${id}`}>
                  <input type="checkbox" checked={checked} disabled={disabled || (checked && count === 1)}
                    onChange={() => {
                      if (checked) selected.delete(id);
                      else selected.add(id);
                      onChange(models.filter(({ id: candidate }) => selected.has(candidate)).map(({ id: candidate }) => candidate));
                    }} />
                  <span>{name || id}</span>
                </label>
                <button type="button" className="btn btn-ghost btn-sm"
                  title={t('codex.modelManagement.onlyThisModel', { model: name || id })}
                  aria-label={t('codex.modelManagement.onlyThisModel', { model: name || id })}
                  disabled={disabled || (checked && count === 1)} onClick={() => onChange([id])}>
                  <ListFilter size={14} aria-hidden="true" />
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </details>
  );
}
