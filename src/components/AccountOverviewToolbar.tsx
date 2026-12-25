import { createContext, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { countVisibleAccountActions } from '../utils/accountToolbarLayout';

export const AccountToolbarActionLimit = createContext<number | null>(null);

export function AccountOverviewToolbar({ children, className = '', compactBelow = 0, onCompactChange }: {
  children: ReactNode;
  className?: string;
  compactBelow?: number;
  onCompactChange?: (compact: boolean) => void;
}) {
  const toolbarRef = useRef<HTMLDivElement>(null);
  const [actionLimit, setActionLimit] = useState(Infinity);

  useLayoutEffect(() => {
    const toolbar = toolbarRef.current;
    if (!toolbar) return;

    let frame = 0;
    let observed = new Set<Element>();
    const scheduleMeasure = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(measure);
    };
    const resize = new ResizeObserver(scheduleMeasure);
    const mutations = new MutationObserver(scheduleMeasure);

    function measure() {
      const container = toolbarRef.current;
      if (!container || !container.getClientRects().length) return;

      const more = container.querySelector<HTMLElement>('.account-toolbar-more');
      if (!more) return;

      const fixed = Array.from(container.querySelectorAll<HTMLElement>(
        ':scope > :is(.toolbar-left, .toolbar-right) > :not(.account-toolbar-actions)',
      )).filter(element => element.getClientRects().length);
      const actions = Array.from(container.querySelectorAll<HTMLElement>(
        '.account-toolbar-actions .account-toolbar-action',
      )).sort((a, b) => Number(a.dataset.actionIndex) - Number(b.dataset.actionIndex));
      const elements = new Set<Element>([container, more, ...fixed, ...actions]);
      for (const element of observed) {
        if (!elements.has(element)) resize.unobserve(element);
      }
      for (const element of elements) {
        if (!observed.has(element)) resize.observe(element);
      }
      observed = elements;

      const style = getComputedStyle(container);
      const availableWidth = container.clientWidth
        - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
      const compact = availableWidth < compactBelow;
      onCompactChange?.(compact);
      if (compact) {
        setActionLimit(0);
        return;
      }
      const controlSize = parseFloat(style.getPropertyValue('--account-control-size'));
      const searchBasis = parseFloat(style.getPropertyValue('--account-search-basis'));
      const fixedWidths = fixed.map(element => element.classList.contains('search-box')
        ? Math.min(searchBasis, availableWidth)
        : element.getBoundingClientRect().width);
      const actionWidths = actions.map(element => element.querySelector(
        ':scope > .btn.icon-only, :scope > .quick-settings-wrapper > .btn.icon-only',
      ) ? controlSize : element.getBoundingClientRect().width);

      const limit = countVisibleAccountActions(
        availableWidth,
        fixedWidths,
        actionWidths,
        more.getBoundingClientRect().width,
        parseFloat(style.columnGap),
      );
      setActionLimit(limit >= actionWidths.length ? Infinity : limit);
    }

    measure();
    resize.observe(toolbar);
    mutations.observe(toolbar, { childList: true, subtree: true });
    return () => {
      cancelAnimationFrame(frame);
      resize.disconnect();
      mutations.disconnect();
    };
  }, [compactBelow, onCompactChange]);

  return (
    <AccountToolbarActionLimit.Provider value={actionLimit}>
      <div ref={toolbarRef} className={`toolbar account-overview-toolbar ${className}`.trim()}>
        {children}
      </div>
    </AccountToolbarActionLimit.Provider>
  );
}
