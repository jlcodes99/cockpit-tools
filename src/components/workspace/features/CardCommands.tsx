import { Children, cloneElement, isValidElement, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { ResponsiveDisclosure } from '../../ResponsiveDisclosure';

type Command = { children?: ReactNode; 'data-guide-use'?: string; 'data-card-more'?: boolean; 'data-card-primary'?: boolean };

// The platform still supplies every handler, disabled state and busy indicator.
// Keep source order and original markup outside the card view.
export function CardCommands({ children, className, label, card = true }: {
  children: ReactNode; className: string; label?: string; card?: boolean;
}) {
  const { t } = useTranslation();
  if (!card) return <div className={className}>{children}</div>;
  const menu: ReactNode[] = [];
  const inline: ReactNode[] = [];
  for (const child of Children.toArray(children)) {
    if (isValidElement<Command>(child) && child.props['data-card-more']) {
      menu.push(child);
    } else if (isValidElement<Command>(child) && (child.props['data-guide-use'] !== undefined || child.props['data-card-primary'])) {
      inline.push(cloneElement(child, {}, child.props.children,
        <span className="workspace-truncate">{label ?? t('dashboard.switch')}</span>));
    } else {
      inline.push(child);
    }
  }
  return <div className={className + ' workspace-card-commands'}>
    {inline}
    {menu.length > 0 && <ResponsiveDisclosure variant="row">{menu}</ResponsiveDisclosure>}
  </div>;
}
