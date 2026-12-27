import { useLayoutEffect, useRef } from 'react';
import { Ellipsis } from 'lucide-react';

// Keep a prefix of whole values. Only reserve the indicator when something is hidden.
export function fitCardValues(width: number, ends: number[], indicator: number, total = ends.length) {
  const last = ends[ends.length - 1] ?? 0;
  if (last <= width && total === ends.length) return { visible: last, hidden: 0 };
  const firstHidden = ends.findIndex(end => end + indicator > width);
  const count = firstHidden === -1 ? ends.length : firstHidden;
  return { visible: ends[count - 1] ?? 0, hidden: total - count };
}

export function CodexCardInlineValues({ values, kind }: { values: string[]; kind: 'tags' | 'stats' }) {
  const tags = kind === 'tags';
  const slot = useRef<HTMLSpanElement>(null);
  const line = useRef<HTMLSpanElement>(null);
  const indicator = useRef<HTMLSpanElement>(null);
  const items = tags ? values.slice(0, 8) : values;
  const total = values.length;
  const signature = JSON.stringify(items);
  useLayoutEffect(() => {
    const root = slot.current;
    const strip = line.current;
    if (!root || !strip) return;
    // The slot and the intrinsic line have independent sizes. Clipping its parent
    // cannot resize either observed element, even at a fractional zoom boundary.
    function fit() {
      if (!root || !strip) return;
      const width = root.getBoundingClientRect().width;
      if (!width) return;
      const rect = strip.getBoundingClientRect();
      const rtl = tags && getComputedStyle(strip).direction === 'rtl';
      const ends = Array.from(strip.children, child => {
        const item = child.getBoundingClientRect();
        return rtl ? rect.right - item.left : item.right - rect.left;
      });
      const space = tags ? 26 + 7 * String(total).length : 16;
      const { visible, hidden } = fitCardValues(width, ends, space, total);
      root.style.setProperty('--codex-inline-size', (visible / width * 100) + '%');
      root.toggleAttribute('data-more', hidden > 0);
      if (indicator.current) indicator.current.dataset.moreCount = '+' + hidden;
    }
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(root);
    observer.observe(strip);
    return () => observer.disconnect();
  }, [signature, total, tags]);
  return <span ref={slot} className={tags ? 'codex-card-tag-slot' : 'codex-stats-slot'}
    dir={tags ? undefined : 'ltr'} title={tags ? values.join(' · ') : undefined} aria-hidden="true">
    <span className="codex-inline-clip">
      <span className="codex-inline-line" ref={line}>
        {items.map((value, i) => <span key={i} className={tags ? 'tag-pill' : undefined}>{value}</span>)}
      </span>
    </span>
    {tags ? <span ref={indicator} className="tag-pill codex-tags-more" /> : <Ellipsis size={14} />}
  </span>;
}
