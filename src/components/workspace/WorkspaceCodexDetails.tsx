import type { ReactNode } from 'react';
import { ChevronRight } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { workspaceMessage } from './workspaceAccountModel';

interface DetailsProps {
  mask: (value: string) => string;
  summary?: string | null;
  tags?: string[];
  hiddenTags?: number;
  children: ReactNode;
}

// Retain the existing editors, proxy actions and credential controls inside the row.
export function WorkspaceCodexDetails({ mask, summary, tags, hiddenTags, children }: DetailsProps) {
  const { t } = useTranslation();
  const text = workspaceMessage(summary ?? '', mask);
  return (
    <details className="workspace-codex-details">
      <summary title={text || t('common.detail')}>
        <ChevronRight size={13} aria-hidden />
        <span>{t('common.detail')}</span>
        {text && <span className="workspace-truncate">{text}</span>}
        {tags && tags.length > 0 && <span className="workspace-detail-tags">
          {tags.map((tag, index) => <span key={index} className="workspace-truncate tag-pill" title={tag}>{tag}</span>)}
          {!!hiddenTags && <span className="tag-pill">+{hiddenTags}</span>}
        </span>}
      </summary>
      {children}
    </details>
  );
}
