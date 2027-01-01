import { useLayoutEffect, useRef, useState } from 'react';
import './DialogSectionNav.css';

/** Place just before .modal-body. Headings stay mounted for search and field validation. */
export function DialogSectionNav({ label }: { label: string }) {
  const nav = useRef<HTMLElement>(null);
  const anchors = useRef<HTMLElement[]>([]);
  const [labels, setLabels] = useState<string[]>([]);
  const [current, setCurrent] = useState(0);
  const jump = useRef<{ index: number; top: number } | null>(null);

  // The parent can change the visible sections, for example when editing a scheduled task.
  useLayoutEffect(() => {
    const body = nav.current?.nextElementSibling;
    if (!(body instanceof HTMLElement)) return;
    anchors.current = Array.from(body.querySelectorAll<HTMLElement>('[data-dialog-section]'));
    const next = anchors.current.map(section => section.dataset.dialogSection!);
    if (next.length !== labels.length || next.some((name, index) => name !== labels[index])) {
      jump.current = null;
      setLabels(next);
    }
  });

  useLayoutEffect(() => {
    const body = nav.current?.nextElementSibling;
    if (!(body instanceof HTMLElement)) return;
    const update = () => {
      if (jump.current && Math.abs(body.scrollTop - jump.current.top) < 1) {
        setCurrent(jump.current.index);
        return;
      }
      jump.current = null;
      const start = body.getBoundingClientRect().top + 36;
      const atEnd = body.scrollTop > 0 && body.scrollHeight - body.clientHeight - body.scrollTop < 2;
      let index = 0;
      anchors.current.forEach((section, i) => {
        if (atEnd || section.getBoundingClientRect().top <= start) index = i;
      });
      setCurrent(index);
    };
    update();
    body.addEventListener('scroll', update, { passive: true });
    window.addEventListener('resize', update);
    return () => {
      body.removeEventListener('scroll', update);
      window.removeEventListener('resize', update);
    };
  }, [labels]);

  function reveal(index: number) {
    const bar = nav.current;
    if (bar && bar.scrollWidth > bar.clientWidth) {
      bar.children[index]?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
  }

  useLayoutEffect(() => reveal(current), [current, labels]);

  function goTo(index: number) {
    const body = nav.current?.nextElementSibling;
    const target = anchors.current[index];
    if (!(body instanceof HTMLElement) || !target) return;
    const offset = target.getBoundingClientRect().top - body.getBoundingClientRect().top;
    body.scrollTop = index === 0 ? 0 : body.scrollTop + offset - 14;
    // Consecutive sections near the end can share the same maximum scroll position.
    jump.current = { index, top: body.scrollTop };
    setCurrent(index);
  }

  return (
    <nav ref={nav} className="dialog-section-nav" aria-label={label} hidden={labels.length < 2}>
      {labels.map((name, index) => (
        <button type="button" key={index} title={name} onClick={() => goTo(index)}
          onFocus={event => {
            // Moving a pointer target before click would interrupt the selection.
            if (event.currentTarget.matches(':focus-visible')) reveal(index);
          }}
          aria-current={index === current ? 'location' : undefined}>
          {name}
        </button>
      ))}
    </nav>
  );
}
