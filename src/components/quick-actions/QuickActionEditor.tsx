import { Fragment, useRef, useState, type PointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowDown, ArrowUp, Check, Eye, EyeOff, GripVertical, Pin, RotateCcw } from 'lucide-react';
import { Switch } from '../ui/Switch';
import { defaultLayout, placeAction, placementOf, reorderPins, type ActionLayout, type ActionSpec } from './layout';

interface EditorProps {
  items: (ActionSpec & { label: string })[];
  layout: ActionLayout;
  visible: string[];
  change: (value: ActionLayout) => void;
  done: () => void;
}

export function QuickActionEditor({ items, layout, visible, change, done }: EditorProps) {
  const { t } = useTranslation();
  const pins = items.filter(item => layout.pinned.includes(item.id)).map(item => item.id);
  function section(item: ActionSpec) {
    const position = placementOf(layout, item);
    return position === 'auto' && !layout.autoFill ? 'more' : position;
  }
  const headings = { pin: t('common.quickActions.pinned'), auto: t('common.quickActions.automatic'), more: t('common.quickActions.more') };
  const grouped = layout.autoFill
    ? [...items.filter(item => section(item) !== 'more'), ...items.filter(item => section(item) === 'more')]
    : items;
  const drag = useRef<{ from: string; to: string } | null>(null);
  const [target, setTarget] = useState<string | null>(null);

  // Pointer capture also works in Tauri windows where OS file drop owns native dragging.
  function dragOver(event: PointerEvent<HTMLButtonElement>) {
    if (!drag.current) return;
    const viewport = event.currentTarget.closest<HTMLElement>('.quick-edit-list');
    if (!viewport) return;
    const bounds = viewport.getBoundingClientRect();
    if (event.clientY < bounds.top + 20) viewport.scrollTop -= 12;
    if (event.clientY > bounds.bottom - 20) viewport.scrollTop += 12;
    const row = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>('[data-quick-pin]');
    const id = row?.dataset.quickPin;
    if (id && viewport.contains(row) && drag.current.to !== id) {
      drag.current.to = id;
      setTarget(id);
    }
  }

  function endDrag(apply: boolean) {
    const move = drag.current;
    drag.current = null;
    setTarget(null);
    if (apply && move && move.from !== move.to) change(reorderPins(layout, pins, move.from, move.to));
  }

  return (
    <>
      <div className="quick-edit-title">
        <strong>{t('common.quickActions.customize')}</strong>
        <button type="button" className="quick-link" onClick={done}><Check size={15} />{t('common.done')}</button>
      </div>
      <div className="quick-edit-list">
        {grouped.map((item, index) => {
          const { id, label } = item;
          const placement = placementOf(layout, item);
          const pinned = placement === 'pin';
          const manual = placement === 'more';
          const pinTitle = t(pinned ? 'common.quickActions.unpin' : 'common.quickActions.pin');
          const hideTitle = t(manual ? 'common.quickActions.auto' : 'common.quickActions.hide');
          const group = section(item);
          return (
            <Fragment key={id}>
              {(index === 0 || section(grouped[index - 1]) !== group) && (
                <div className="quick-section">
                  <span>{headings[group]}</span>
                  {pinned && pins.length > 1 && <span>{t('common.quickActions.reorder')}</span>}
                </div>
              )}
              <div className="quick-edit-item" data-quick-pin={pinned ? id : undefined}
                data-drop={target === id ? (index > pins.indexOf(drag.current?.from ?? '') ? 'after' : 'before') : undefined}>
                {pinned && pins.length > 1 && (
                  <button type="button" className="quick-tool quick-grip" tabIndex={-1}
                    title={t('common.quickActions.reorder')} aria-label={t('common.quickActions.reorder') + ' · ' + label}
                    onPointerDown={event => {
                      if (event.button !== 0 || !event.isPrimary) return;
                      event.currentTarget.setPointerCapture(event.pointerId);
                      drag.current = { from: id, to: id };
                    }}
                    onPointerMove={dragOver} onPointerUp={() => endDrag(true)}
                    onPointerCancel={() => endDrag(false)} onLostPointerCapture={() => endDrag(false)}>
                    <GripVertical size={15} />
                  </button>
                )}
                <span className="quick-edit-label" title={label}>{label}</span>
                {pinned && pins.length > 1 && ([-1, 1] as const).map(step => {
                  const title = t(step < 0 ? 'common.shared.sort.moveUp' : 'common.shared.sort.moveDown');
                  const Icon = step < 0 ? ArrowUp : ArrowDown;
                  return (
                    <button type="button" key={step} className="quick-tool" disabled={!pins[index + step]}
                      aria-label={title + ' · ' + label} title={title}
                      onClick={() => change(reorderPins(layout, pins, id, pins[index + step]))}>
                      <Icon size={14} />
                    </button>
                  );
                })}
                {pinned && !visible.includes(id) && (
                  <span className="quick-overflow-hint" title={t('common.quickActions.shortOnSpace')}>{t('common.moreActions')}</span>
                )}
                {!pinned && !item.manual && layout.autoFill && (
                  <button type="button" className="quick-tool" aria-pressed={!manual}
                    title={hideTitle} aria-label={hideTitle + ' · ' + label}
                    onClick={() => change(placeAction(layout, id, manual ? 'auto' : 'more'))}>
                    {manual ? <EyeOff size={15} /> : <Eye size={15} />}
                  </button>
                )}
                <button type="button" className="quick-tool quick-pin" title={pinTitle}
                  aria-label={pinTitle + ' · ' + label} aria-pressed={pinned}
                  onClick={() => change(placeAction(layout, id, pinned ? 'auto' : 'pin'))}>
                  <Pin size={15} fill={pinned ? 'currentColor' : 'none'} />
                </button>
              </div>
            </Fragment>
          );
        })}
      </div>
      <div className="quick-edit-bottom">
        <div className="quick-edit-auto">
          <span>{t('common.quickActions.fill')}</span>
          <Switch checked={layout.autoFill} aria-label={t('common.quickActions.fill')}
            onChange={event => change({ ...layout, autoFill: event.target.checked })} />
        </div>
        <button type="button" className="quick-link" onClick={() => change(defaultLayout)}>
          <RotateCcw size={14} />{t('platformLayout.reset')}
        </button>
      </div>
    </>
  );
}
