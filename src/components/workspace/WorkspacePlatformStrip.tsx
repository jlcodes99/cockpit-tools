import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { platformStripLimit } from './workspaceOverviewModel';
import { focusWorkspaceTab } from './workspaceShortcuts';
import './workspacePlatformStrip.css';

interface PlatformStripProps<Id extends string> {
  options: { id: Id; label: string; icon: ReactNode }[];
  active: Id;
  onChange: (id: Id) => void;
  label: string;
  moreLabel?: string;
  disabled?: boolean;
}

export function WorkspacePlatformStrip<Id extends string>({
  options, active, onChange, label, moreLabel, disabled,
}: PlatformStripProps<Id>) {
  const { t } = useTranslation();
  const track = useRef<HTMLDivElement>(null);
  const [limit, setLimit] = useState(0);
  const order = options.map(item => item.id).join(',');
  const activeIndex = options.findIndex(item => item.id === active);
  useLayoutEffect(() => {
    const row = track.current;
    if (!row) return;
    const tabs = Array.from(row.children);
    const fit = () => {
      const gap = parseFloat(getComputedStyle(row).columnGap);
      const widths = tabs.map(tab => tab.getBoundingClientRect().width);
      setLimit(platformStripLimit(widths, activeIndex, row.getBoundingClientRect().width, gap));
    };
    fit();
    // Hidden tabs retain their intrinsic widths. The visible count never sizes the track.
    const observer = new ResizeObserver(fit);
    observer.observe(row);
    tabs.forEach(tab => observer.observe(tab));
    return () => observer.disconnect();
  }, [activeIndex, order]);

  return (
    <div className="workspace-platform-strip" role="group" aria-label={label}>
      <div ref={track} className="workspace-platform-track" onKeyDown={focusWorkspaceTab}>
        {options.map((item, index) => (
          <button type="button" key={item.id} className="workspace-plain-btn workspace-platform-tab"
            data-overflow={index >= limit && index !== activeIndex || undefined}
            disabled={disabled || (index >= limit && index !== activeIndex)}
            onClick={() => onChange(item.id)} aria-pressed={item.id === active}
            aria-label={item.label} title={item.label}>
            {item.icon}<span className="workspace-truncate">{item.label}</span>
          </button>
        ))}
      </div>
      {options.length > 1 && (
        <SingleSelectDropdown className={moreLabel ? 'workspace-platform-more' : 'workspace-other-platforms'}
          variant={moreLabel ? 'compact' : 'default'}
          disabled={disabled} triggerLabel={moreLabel} ariaLabel={moreLabel ?? t('workspaceUi.allPlatforms')}
          value={active} menuWidth={252} menuMaxHeight={270}
          options={options.map(item => ({ label: item.label, value: item.id, leadingIcon: item.icon }))}
          search={{ label: t('workspaceUi.searchPlatforms'), emptyLabel: t('workspaceUi.noMatches') }}
          onChange={value => onChange(value as Id)} />
      )}
    </div>
  );
}
