import { useLayoutEffect, useRef, useState } from 'react';

const MIN_SCALE = 0.85;
const SCALE_EPSILON = 0.004;
const SCROLL_EPSILON = 4;
const MAX_LAYOUT_CHANGES = 4;
const DEFAULT_LAYOUT = { scale: 1, needsScroll: false };
const SCROLLABLE_LAYOUT = { scale: MIN_SCALE, needsScroll: true };

interface ClassicNavOptions {
  isClassicLayout: boolean;
  classicCollapsed: boolean;
  classicScaleContentKey: string;
  isRemoteEnvironment: boolean;
  shouldShowUpdateActionEntry: boolean;
}

function measureLayout(nav: HTMLElement, items: HTMLElement, current: typeof DEFAULT_LAYOUT) {
  const first = items.firstElementChild;
  const last = items.lastElementChild;
  const style = window.getComputedStyle(items);
  const contentHeight = first && last
    ? last.getBoundingClientRect().bottom - first.getBoundingClientRect().top
      + parseFloat(style.paddingTop) + parseFloat(style.paddingBottom)
    : 0;

  // Flex layout already reserves the switcher, update entry, margins and footer.
  const requiredHeight = nav.clientHeight - items.clientHeight + contentHeight;
  if (!Number.isFinite(requiredHeight)) throw new Error('Invalid sidebar height');
  const fit = requiredHeight > 0 ? current.scale * nav.clientHeight / requiredHeight : 1;
  const scale = Math.max(MIN_SCALE, Math.min(1, fit));
  if (Math.abs(scale - current.scale) > SCALE_EPSILON) {
    return { scale: Number(scale.toFixed(5)), needsScroll: current.needsScroll };
  }
  return { scale: current.scale, needsScroll: items.scrollHeight - items.clientHeight > SCROLL_EPSILON };
}

export function useClassicNavScale({
  isClassicLayout,
  classicCollapsed,
  classicScaleContentKey,
  isRemoteEnvironment,
  shouldShowUpdateActionEntry,
}: ClassicNavOptions) {
  const sideNavRef = useRef<HTMLElement>(null);
  const navItemsRef = useRef<HTMLDivElement>(null);
  const [layout, setLayout] = useState(DEFAULT_LAYOUT);
  const applied = useRef(layout);
  useLayoutEffect(() => {
    applied.current = layout;
  }, [layout]);

  useLayoutEffect(() => {
    if (!isClassicLayout) {
      setLayout(DEFAULT_LAYOUT);
      return;
    }
    const nav = sideNavRef.current;
    const items = navItemsRef.current;
    if (!nav || !items || typeof window === 'undefined') return;

    let frame: number | undefined;
    let width = window.innerWidth;
    let height = window.innerHeight;
    let changes = 0;
    let stopped = false;

    function scheduleMeasure() {
      // Only a real viewport change or a new menu layout may restart adaptation.
      if (stopped && width === window.innerWidth && height === window.innerHeight) return;
      if (frame === undefined) frame = window.requestAnimationFrame(measure);
    }

    function stopAdapting(reason: unknown) {
      stopped = true;
      setLayout(SCROLLABLE_LAYOUT);
      console.warn('[SideNav] Using a scrollable sidebar for this layout', reason);
    }

    const measure = () => {
      frame = undefined;
      // WebView2 reports a tiny viewport when minimized.
      if (window.innerWidth < 320 || window.innerHeight < 200) return;
      if (width !== window.innerWidth || height !== window.innerHeight) {
        width = window.innerWidth;
        height = window.innerHeight;
        changes = 0;
        stopped = false;
      }
      if (stopped) return;

      const current = applied.current;
      let next: typeof DEFAULT_LAYOUT;
      try {
        if (nav.clientHeight <= 0) return;
        next = measureLayout(nav, items, current);
        if (!Number.isFinite(next.scale) || next.scale < MIN_SCALE || next.scale > 1) {
          throw new Error('Invalid sidebar scale');
        }
      } catch (error) {
        stopAdapting(error);
        return;
      }
      if (next.scale === current.scale && next.needsScroll === current.needsScroll) return;
      // Observer callbacks caused by our own changes share the same limit.
      if (changes >= MAX_LAYOUT_CHANGES) {
        stopAdapting('Sidebar layout did not converge');
        return;
      }
      changes++;
      setLayout(next);
      if (next.scale !== current.scale) scheduleMeasure();
    };

    // Scale changes must never synchronously re-enter this layout effect.
    measure();
    window.addEventListener('resize', scheduleMeasure);
    const resizeObserver = typeof ResizeObserver !== 'undefined'
      ? new ResizeObserver(scheduleMeasure)
      : null;
    resizeObserver?.observe(nav);
    resizeObserver?.observe(items);
    const mutationObserver = typeof MutationObserver !== 'undefined'
      ? new MutationObserver(scheduleMeasure)
      : null;
    mutationObserver?.observe(items, { childList: true, subtree: true });

    return () => {
      if (frame !== undefined) window.cancelAnimationFrame(frame);
      window.removeEventListener('resize', scheduleMeasure);
      resizeObserver?.disconnect();
      mutationObserver?.disconnect();
    };
  }, [
    classicCollapsed,
    classicScaleContentKey,
    isClassicLayout,
    isRemoteEnvironment,
    shouldShowUpdateActionEntry,
  ]);

  return {
    sideNavRef,
    navItemsRef,
    classicAdaptiveScale: layout.scale,
    classicNavNeedsScroll: layout.needsScroll,
  };
}
