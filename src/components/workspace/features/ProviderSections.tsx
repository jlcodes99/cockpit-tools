import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown } from 'lucide-react';
import { CardCommands } from './CardCommands';

export function ProviderCommands({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  return <CardCommands platform="codex.providers" className="workspace-provider-commands" label={t('codex.modelProviders.enableAndStart')}>
    {children}
  </CardCommands>;
}

export function ProviderModels({ models, onDetails, query }: {
  models: string[]; onDetails: () => void; query: string;
}) {
  const { t } = useTranslation();
  const hint = t('codex.modelProviders.modelCatalog');
  const filter = query.trim().toLowerCase();
  const first = models.find(model => model.toLowerCase().includes(filter)) ?? models[0];
  return <div className="account-sub-line codex-provider-inline-line workspace-provider-models">
    {models.length ? (
      <details>
        <summary>
          <ChevronDown size={14} /><span className="workspace-truncate" title={first}>{first}</span>
          <span className="workspace-folder-count" title={hint}>{models.length}</span>
        </summary>
        <ul aria-label={hint}>{models.map((model, i) => (
          <li key={i} title={model}>{model}</li>
        ))}</ul>
      </details>
    ) : <span className="workspace-truncate">{t('codex.modelProviders.modelCatalogEmpty')}</span>}
    <button type="button" className="codex-provider-inline-switch" onClick={onDetails}
      title={t('codex.modelProviders.usage.detailTitle')}>{t('common.detail')}</button>
  </div>;
}
