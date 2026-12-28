import {
  Children, Fragment, cloneElement, isValidElement, useCallback, useId, useLayoutEffect,
  useMemo, useRef, useState, type CSSProperties, type ReactElement, type ReactNode, type RefObject,
} from 'react';
import { createPortal } from 'react-dom';
import { CircleAlert, Ellipsis, Pin, PinOff, SlidersHorizontal } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { saveDurableUiSetting } from '../../utils/durableUiSettings';
import { fitActions, orderedActions, placeAction, placementOf, readLayout, type ActionLayout } from './layout';
import { QuickActionEditor } from './QuickActionEditor';
import { QuickActionPopup } from './QuickActionPopup';

type Variant = 'toolbar' | 'card' | 'row' | 'service' | 'preview' | 'tools' | 'instance' | 'compact' | 'resource';
type ActionProps = {
  'data-quick'?: string;
  'data-guide-use'?: string;
  'data-card-primary'?: boolean;
  'data-quick-label'?: string;
  'data-quick-menu'?: boolean;
  'data-quick-alternate'?: boolean;
  'data-quick-text'?: boolean;
  'aria-label'?: string;
  title?: string;
  children?: ReactNode;
};
type Command = {
  id: string;
  label: string;
  button: ReactElement<ActionProps>;
  text: boolean;
  sample: ReactNode;
  manual: boolean;
};

interface Props {
  /** Platform and surface, never an account or instance id. */
  scope: string;
  variant: Variant;
  children: ReactNode;
  priority?: readonly string[];
  triggerLabel?: string;
}

export function actionElements(children: ReactNode): ReactElement<ActionProps>[] {
  const items: ReactElement<ActionProps>[] = [];
  Children.forEach(children, child => {
    if (!isValidElement<ActionProps>(child)) return;
    if (child.type === Fragment) items.push(...actionElements(child.props.children));
    else items.push(child);
  });
  return items;
}

function buttonText(children: ReactNode): string {
  return Children.toArray(children).map(child =>
    typeof child === 'string' || typeof child === 'number' ? child :
      isValidElement<ActionProps>(child) && child.type === 'span' ? buttonText(child.props.children) : '',
  ).join('').trim();
}

function command(button: Command['button'], variant: Variant): Command {
  const props = button.props;
  const id = props['data-quick']!;
  const caption = buttonText(props.children);
  const label = props['data-quick-label'] || caption || props['aria-label'] || props.title || '';
  const text = variant === 'preview' || variant === 'tools' || !!props['data-quick-text'];
  // Preserve inline spans (e.g. reserved width for a changing selection count).
  // Replace the icon with a size-equivalent box, never a second live control.
  const sample = text && Children.map(props.children, child =>
    isValidElement(child) && child.type !== 'span' ? <i /> : child);
  return {
    id, label, button, text, sample,
    manual: !!props['data-quick-menu'],
  };
}

function useFittingActions(items: Command[], layout: ActionLayout) {
  const strip = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const [visible, setVisible] = useState<string[]>([]);
  const dimensions = JSON.stringify(items.map(item => [
    item.id, placementOf(layout, item), item.text && item.label,
  ]));
  useLayoutEffect(() => {
    const root = strip.current;
    const more = trigger.current;
    if (!root || !more) return;
    const samples = Array.from(root.querySelectorAll<HTMLElement>('[data-quick-sample]'));
    function measure() {
      if (!root || !more) return;
      const space = root.getBoundingClientRect().width;
      const size = more.getBoundingClientRect().width;
      if (!space || !size) return;
      const gap = parseFloat(getComputedStyle(root).columnGap) || 0;
      const widths = new Map(items.map(item => [item.id, size]));
      for (const el of samples) widths.set(el.dataset.quickSample!, el.getBoundingClientRect().width);
      const next = fitActions(items, layout, widths, space, size, gap);
      setVisible(prev => prev.length === next.length && prev.every((id, i) => id === next[i]) ? prev : next);
    }
    // Only the independent space and label samples are observed. Showing a button
    // cannot request more space, so even at a breakpoint the strip stays stable.
    const observer = new ResizeObserver(measure);
    observer.observe(root);
    observer.observe(more);
    samples.forEach(el => observer.observe(el));
    measure();
    return () => observer.disconnect();
  }, [dimensions, layout]);
  return { strip, trigger, visible };
}

// Settings and quota history own dialogs. Moving a component between two React
// subtrees unmounts it, which used to close an open dialog on window resize.
// Keep a single React portal per control and move only its DOM host.
function PersistentControl({ item, slots, inline, close }: {
  item: Command;
  slots: RefObject<Map<string, HTMLSpanElement>>;
  inline: boolean;
  close: (restore: boolean) => void;
}) {
  const [host] = useState(() => document.createElement('span'));
  useLayoutEffect(() => {
    const slot = slots.current.get(item.id);
    slot?.appendChild(host);
    return () => host.remove();
  }, [host, inline, item.id, slots]);
  return createPortal(
    <span className="quick-control" onClick={event => {
      if (!inline && event.target instanceof Element && host.contains(event.target) && event.target.closest('button')) {
        close(host.contains(document.activeElement));
      }
    }}>{item.button}</span>,
    host,
  );
}

const defaultPriority = ['pin', 'refresh', 'cli', 'edit', 'privacy', 'groups', 'tags', 'note'];

export function QuickActions({ scope, variant, children, priority = defaultPriority, triggerLabel }: Props) {
  const { t } = useTranslation();
  const key = `agtools.quick_actions.v1.${scope}` as const;
  const saved = useDurableUiSetting(key);
  const layout = useMemo(() => readLayout(saved), [saved]);
  const items = orderedActions(actionElements(children).map(el => command(el, variant)), layout, priority);
  const { strip, trigger, visible } = useFittingActions(items, layout);
  const [mode, setMode] = useState<'menu' | 'edit' | null>(null);
  const [failed, setFailed] = useState(false);
  const menuId = useId();
  const slots = useRef(new Map<string, HTMLSpanElement>());
  const slot = (id: string, label: string) => <span className="quick-slot" title={label} ref={node => {
    if (node) slots.current.set(id, node);
    else slots.current.delete(id);
  }} />;
  const close = useCallback((restore: boolean) => {
    setMode(null);
    if (restore && trigger.current?.isConnected) trigger.current.focus({ preventScroll: true });
  }, [trigger]);

  const latestChange = useRef(0);
  const change = (value: ActionLayout) => {
    const sequence = ++latestChange.current;
    setFailed(false);
    void saveDurableUiSetting(key, JSON.stringify(value), true).catch(() => {
      if (latestChange.current === sequence) setFailed(true);
    });
  };
  const inline = items.filter(item => visible.includes(item.id));
  // A split button can already offer the same command in its launch menu.
  const overflow = items.filter(item => !visible.includes(item.id) && !item.button.props['data-quick-alternate']);
  const customize = t('common.quickActions.customize');
  const title = failed ? t('common.quickActions.failed') : overflow.length ? t('common.moreActions') : customize;
  const editing = mode === 'edit' || (mode === 'menu' && !overflow.length);
  const count = items.filter(item => {
    const placement = placementOf(layout, item);
    return placement === 'pin' || (placement === 'auto' && layout.autoFill);
  }).length;
  const controls = items.filter(item => typeof item.button.type !== 'string');
  if (!items.length) return null;
  return (
    <div className={`quick-strip quick-strip--${variant} responsive-disclosure--row`} data-quick-scope={scope}
      ref={strip} style={{ '--quick-count': count } as CSSProperties}>
      {items.some(item => item.text) && (
        <div className="quick-samples" aria-hidden="true">
          {items.map(item => item.text && (
            <span key={item.id} data-quick-sample={item.id} className="quick-sample">
              {item.sample}
            </span>
          ))}
        </div>
      )}
      {inline.map(({ id, text, button, label }) => (
        <span key={id} className={text ? 'quick-inline is-text' : 'quick-inline'} data-quick-visible={id}>
          {button.type === 'button'
            ? cloneElement(button, { title: button.props.title || label, 'aria-label': button.props['aria-label'] || label })
            : slot(id, label)}
        </span>
      ))}
      <button type="button" ref={trigger} className="btn btn-secondary icon-only responsive-disclosure-trigger quick-trigger"
        data-error={failed || undefined} title={title} aria-label={triggerLabel ?? title} aria-expanded={!!mode} aria-controls={mode ? menuId : undefined}
        onClick={() => mode ? close(true) : setMode(overflow.length ? 'menu' : 'edit')}>
        {failed ? <CircleAlert size={16} /> : <Ellipsis size={16} />}
      </button>
      {(mode || overflow.some(item => typeof item.button.type !== 'string')) && typeof document !== 'undefined' && (
        <QuickActionPopup id={menuId} label={editing ? customize : title} trigger={trigger}
          mode={editing ? 'edit' : mode} close={close}>
          {failed && <div className="quick-error" role="alert">{t('common.quickActions.failed')}</div>}
          {editing && <QuickActionEditor items={items} visible={visible} layout={layout} change={change} done={() => close(true)} />}
          <div className="quick-choices" hidden={editing}>
            {overflow.map(({ id, label, button }) => {
              const pinned = layout.pinned.includes(id);
              const pinTitle = t(pinned ? 'common.quickActions.unpin' : 'common.quickActions.pin');
              return (
                <div key={id} className="quick-choice" data-quick-choice={id}>
                  <div className="quick-command"
                    onClick={event => {
                      if (event.target instanceof Element && event.currentTarget.contains(event.target) &&
                        event.target.closest('button')) {
                        close(event.currentTarget.contains(document.activeElement));
                      }
                    }}>
                    {typeof button.type !== 'string' ? slot(id, label) : !buttonText(button.props.children)
                      ? cloneElement(button, {}, button.props.children, <span>{label}</span>)
                      : button}
                  </div>
                  <button type="button" className="quick-tool quick-pin" title={pinTitle} aria-label={pinTitle + ' · ' + label}
                    aria-pressed={pinned} onClick={() => change(placeAction(layout, id, pinned ? 'auto' : 'pin'))}>
                    {pinned ? <PinOff size={15} /> : <Pin size={15} />}
                  </button>
                </div>
              );
            })}
          </div>
          {!editing && <button type="button" className="quick-customize" onClick={() => setMode('edit')}>
            <SlidersHorizontal size={15} />{customize}
          </button>}
        </QuickActionPopup>
      )}
      {typeof document !== 'undefined' && controls.map(item => (
        <PersistentControl key={item.id} item={item} slots={slots} inline={visible.includes(item.id)} close={close} />
      ))}
    </div>
  );
}
