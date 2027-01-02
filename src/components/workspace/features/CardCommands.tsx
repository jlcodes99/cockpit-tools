import { useInterfaceLayout } from '../../layout/InterfaceLayout';
import { cloneElement, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { actionElements, QuickActions } from '../../quick-actions/QuickActions';

// The primary action and contextual warnings stay with the card. All optional
// commands retain the platform's original handlers, busy and disabled states.
export function CardCommands({ children, className, label, card = true, platform }: {
  children: ReactNode; className: string; label?: string; card?: boolean; platform: string;
}) {
  const { t } = useTranslation();
  const { classic } = useInterfaceLayout();
  // Provider commands share their row with the instance picker in both layouts.
  const provider = platform === 'codex.providers';
  if (classic && !provider) return <div className={className}>{children}</div>;
  const fixed: ReactNode[] = [];
  const commands: ReactNode[] = [];
  for (const child of actionElements(children)) {
    const props = child.props;
    if (props['data-quick']) {
      commands.push(child);
    } else if (card && (props['data-guide-use'] !== undefined || props['data-card-primary'])) {
      fixed.push(cloneElement(child, { key: 'primary' }, props.children,
        <span className="workspace-truncate">{label ?? t('dashboard.switch')}</span>));
    } else {
      fixed.push(cloneElement(child, { key: child.key ?? fixed.length }));
    }
  }
  const variant = card ? 'card' : 'row';
  return <div className={card ? className + ' workspace-card-commands' : className}>
    {fixed}
    <QuickActions scope={platform + '.' + variant} variant={variant}
      priority={provider ? ['test', 'refresh', 'edit', 'panel', 'config'] : undefined}>
      {commands}
    </QuickActions>
  </div>;
}
