import { createContext } from 'react';
import type { ReactNode } from 'react';
import { ArrowRightLeft, RotateCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';

// The provider owns the action, including its disabled conditions, notices and launch flow.
// A summary row only changes which of the existing controls to display.
export const WorkspaceActionMode = createContext<'detail' | 'switch' | 'refresh'>('detail');

interface ActionProps {
  mode: 'switch' | 'refresh';
  onActivate?: () => void;
  busy: boolean;
  disabled?: boolean;
  label?: string;
  icon?: ReactNode;
}

export function WorkspaceQuickAction({ mode, onActivate, busy, disabled, label, icon }: ActionProps) {
  const { t } = useTranslation();
  if (!onActivate) return null;
  const refresh = mode === 'refresh';
  const title = label ?? t(refresh ? 'common.refresh' : 'dashboard.switch');
  return (
    <button type="button" className={`workspace-plain-btn workspace-quick-${mode}`}
      aria-label={title} title={title} aria-busy={busy} disabled={busy || disabled} onClick={onActivate}>
      {busy || refresh ? <RotateCw size={15} className={busy ? 'loading-spinner' : undefined} /> :
        icon ?? <ArrowRightLeft size={15} />}
      <span className="workspace-truncate">{title}</span>
    </button>
  );
}
