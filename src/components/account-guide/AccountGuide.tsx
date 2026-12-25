import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { CircleHelp, X } from 'lucide-react';
import {
  actionKey, autoEnabled, initialStep, methodKey, pageForAccount, readProgress,
  replayGuide, setAutoEnabled, subscribeGuide, takeGuideRequest, writeProgress,
  type AccountRef, type GuidePlatform, type GuideStep,
} from './model';
import { placeGuide } from './placement';
import './guide.css';

interface GuideProps {
  platform: GuidePlatform;
  ready: boolean;
  active?: boolean;
  accounts: readonly AccountRef[];
  currentId?: string | null;
  items?: readonly AccountRef[];
  pagination?: { pageSize: number; currentPage: number; setCurrentPage: (page: number) => void };
  open: boolean;
  close: () => void;
  busy?: boolean;
  picker?: boolean;
}

export function EmptyGuide({ platform }: Pick<GuideProps, 'platform'>) {
  const { t } = useTranslation();
  return (
    <button type="button" className="btn btn-secondary account-guide-replay" onClick={() => replayGuide(platform)}>
      <CircleHelp size={15} />{t('accountGuide.title')}
    </button>
  );
}

export function GuideAutoSwitch() {
  const { t } = useTranslation();
  const [auto, setAuto] = useState(autoEnabled);
  return (
    <button type="button" role="switch" aria-checked={auto} className="account-guide-auto btn btn-ghost"
      onClick={() => { setAutoEnabled(!auto); setAuto(!auto); }}>
      <span aria-hidden="true" />{t('accountGuide.auto')}
    </button>
  );
}

function visible(selector: string) {
  return Array.from(document.querySelectorAll<HTMLElement>(selector))
    .find(node => node.getClientRects().length > 0);
}

export function AccountGuide(props: GuideProps) {
  return <GuideSession key={props.platform} {...props} />;
}

function GuideSession({
  platform, ready, active = true, accounts, currentId, items, pagination, open, close, busy, picker,
}: GuideProps) {
  const { t } = useTranslation();
  const [state, setState] = useState<GuideStep>({ step: 'idle' });
  const [dismissed, setDismissed] = useState(false);
  const [staysOpen, setStaysOpen] = useState(false);
  const [preview, setPreview] = useState(false);
  const [targetState, setTargetState] = useState<'missing' | 'disabled' | 'available' | 'current'>('available');
  const button = useRef<HTMLButtonElement>(null);
  const bubble = useRef<HTMLDivElement>(null);
  const highlight = useRef<HTMLDivElement>(null);
  const entered = useRef(false);
  const positioned = useRef<string | null>(null);
  const linked = platform === 't3code' || platform === 'orca';
  const id = state.step === 'switch' ? state.id : null;
  const methods = state.step === 'add' && (open || preview);
  const saved = state.step === 'switch' && open && staysOpen;
  const current = (id ? id === currentId : targetState === 'current') && !picker && platform !== 'claude_cli'
    && actionKey(platform) !== 'launch';
  const showing = active && state.step !== 'idle' && !(methods && open && dismissed)
    && (!open || (!busy && (methods || saved)));

  useEffect(() => {
    if (!active) {
      entered.current = false;
      setState({ step: 'idle' });
      return;
    }
    if (entered.current || !ready) return;
    entered.current = true;
    const manual = takeGuideRequest(platform);
    const progress = readProgress(platform);
    const initial = initialStep(progress, accounts, autoEnabled(), manual);
    if (!manual && open && initial.step !== 'add') return;
    if (initial.step === 'add' && progress.stage === 'new') writeProgress(platform, { stage: 'started' });
    setState(initial);
  }, [accounts, active, open, platform, ready]);

  useEffect(() => {
    setDismissed(false);
    setPreview(false);
    setStaysOpen(false);
  }, [open, active]);

  useLayoutEffect(() => subscribeGuide(event => {
    if (!active || event.platform !== platform) return;
    if (event.action === 'replay') {
      entered.current = true;
      setPreview(false);
      setDismissed(false);
      setState({ step: 'add' });
      if (readProgress(platform).stage === 'new') writeProgress(platform, { stage: 'started' });
    } else if (event.action === 'added' && open && (state.step === 'add' || state.step === 'switch')) {
      setStaysOpen(event.staysOpen);
      writeProgress(platform, { stage: 'switch', id: event.id });
      setState({ step: 'switch', id: event.id });
    } else if (event.action === 'used' && state.step === 'switch' && (!id || id === event.id)) {
      writeProgress(platform, { stage: 'complete' });
      setState({ step: 'done' });
    }
  }), [active, id, open, platform, state.step]);

  useLayoutEffect(() => {
    if (!id) positioned.current = null;
    if (!showing || open || !id || !pagination || !items || positioned.current === id) return;
    const targetPage = pageForAccount(items, id, pagination.pageSize);
    if (targetPage === null) return;
    positioned.current = id;
    if (targetPage !== pagination.currentPage) pagination.setCurrentPage(targetPage);
  }, [id, items, open, pagination, showing]);

  useLayoutEffect(() => {
    const card = bubble.current;
    const ring = highlight.current;
    const help = button.current;
    if (!showing || !card || !ring || !help) return;
    let frame = 0;
    let last: HTMLElement | undefined;
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(measure);
    };
    const resize = new ResizeObserver(schedule);
    const attributes = new MutationObserver(schedule);
    const measure = () => {
      frame = 0;
      const tabs = open ? visible('[data-guide-methods]') : undefined;
      const blocked = Array.from(document.querySelectorAll<HTMLElement>('.modal-overlay, [aria-modal="true"]'))
        .some(node => node.getClientRects().length && !node.contains(tabs ?? null));
      if (blocked || (open && !tabs) || !help.getClientRects().length) {
        card.hidden = ring.hidden = true;
        return;
      }
      let target: HTMLElement | undefined = tabs;
      if (!open) {
        if (state.step === 'add') target = visible('[data-guide-add]');
        else if (state.step === 'switch') {
          const available = '[data-guide-use]:not(:disabled)';
          const other = currentId ? available + `:not([data-guide-use="${CSS.escape(currentId)}"])` : available;
          target = id
            ? visible(`[data-guide-use="${CSS.escape(id)}"]`)
            : visible(other) ?? visible(available) ?? visible('[data-guide-use]');
        } else target = help;
      }
      setTargetState(!target ? 'missing'
        : currentId && target.dataset.guideUse === currentId ? 'current'
        : target.matches(':disabled') ? 'disabled' : 'available');
      const anchor = target ?? help;
      if (last !== anchor) {
        if (last) resize.unobserve(last);
        last = anchor;
        resize.observe(anchor);
        attributes.disconnect();
        attributes.observe(anchor, { attributes: true, attributeFilter: ['disabled', 'hidden'] });
        if (target && state.step !== 'done') anchor.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
      }
      const rect = anchor.getBoundingClientRect();
      card.hidden = false;
      const width = window.innerWidth;
      const height = window.innerHeight;
      const inView = rect.bottom > 0 && rect.top < height && rect.right > 0 && rect.left < width;
      ring.hidden = !target || !inView || state.step === 'done';
      if (!ring.hidden) Object.assign(ring.style, {
        top: `${rect.top - 4}px`, left: `${rect.left - 4}px`,
        width: `${rect.width + 8}px`, height: `${rect.height + 8}px`,
      });
      const toolbar = !open && state.step === 'add' ? anchor.closest<HTMLElement>('.toolbar') : null;
      const bounds = toolbar?.getBoundingClientRect() ?? rect;
      const cardHeight = card.scrollHeight + 2;
      const pos = placeGuide({ top: bounds.top, bottom: bounds.bottom, left: rect.left, width: rect.width },
        card.offsetWidth, cardHeight, width, height, Boolean(toolbar));
      if (!inView || pos.maxHeight < 110) {
        ring.hidden = true;
        pos.top = 12;
        pos.maxHeight = height - 24;
      }
      Object.assign(card.style, { left: `${pos.left}px`, top: `${pos.top}px`, maxHeight: `${pos.maxHeight}px` });
    };
    const pick = (event: MouseEvent) => {
      if (methods && open && event.target instanceof Element &&
        event.target.closest('button, input, textarea, a') && last?.closest('.modal-overlay')?.contains(event.target)) {
        setDismissed(true);
      }
    };
    const observer = new MutationObserver(schedule);
    // Add dialogs are portaled and a launch dialog can temporarily cover the target.
    observer.observe(document.body, { subtree: true, childList: true });
    resize.observe(card);
    window.addEventListener('resize', schedule);
    document.addEventListener('scroll', schedule, true);
    document.addEventListener('click', pick, true);
    document.addEventListener('animationend', schedule, true);
    measure();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      attributes.disconnect();
      resize.disconnect();
      window.removeEventListener('resize', schedule);
      document.removeEventListener('scroll', schedule, true);
      document.removeEventListener('click', pick, true);
      document.removeEventListener('animationend', schedule, true);
    };
  }, [showing, id, currentId, methods, open, state.step]);

  function exit(result: 'complete' | 'skipped' | 'later') {
    if (result !== 'later' && readProgress(platform).stage !== 'complete') {
      writeProgress(platform, { stage: result });
    }
    setState({ step: 'idle' });
  }
  const viewAction = () => {
    if (open) close();
    if (!saved) setState({ step: 'switch', id: null });
  };
  const done = state.step === 'done';
  const action = picker ? 'picker' : actionKey(platform);
  const title = done ? 'complete' : saved ? 'added' : methods ? 'method'
    : state.step === 'add' ? (linked ? 'link' : 'add') : current ? 'current' : 'use';
  const description = done ? 'replayHint' : saved ? 'saved' : methods ? `methods.${methodKey(platform)}`
    : state.step === 'add' ? (linked && targetState === 'missing' ? 'methods.link' : linked ? 'linkHint' : 'addHint')
    : current ? 'currentHint' : targetState === 'missing' ? 'hidden'
    : targetState === 'disabled' ? 'disabled' : `actions.${action}`;
  const label = t('accountGuide.title');
  return (
    <>
      <button ref={button} type="button" className="btn btn-secondary icon-only account-guide-help"
        aria-label={label} title={label} onClick={() => replayGuide(platform)}>
        <CircleHelp size={15} />
      </button>
      {showing && createPortal(
        <>
          <div ref={highlight} className="account-guide-ring" aria-hidden="true" />
          <div ref={bubble} className="account-guide-bubble" role="region" aria-label={label} aria-live="polite">
            <div className="account-guide-heading">
              <strong>{t(`accountGuide.${title}`)}</strong>
              {!done && <span>{methods ? 2 : state.step === 'add' ? 1 : 3} / 3</span>}
              <button type="button" className="btn btn-ghost icon-only" aria-label={t('common.close')}
                onClick={() => exit(done ? 'complete' : 'skipped')}><X size={15} /></button>
            </div>
            <p>{t(`accountGuide.${description}`)}</p>
            {state.step === 'add' && !methods && (
              <GuideAutoSwitch />
            )}
            <div className="account-guide-actions">
              {!done && <button type="button" className="btn btn-ghost btn-sm" onClick={() => exit(id ? 'later' : 'skipped')}>
                {t(id ? 'accountGuide.later' : 'accountGuide.skip')}
              </button>}
              {state.step === 'add' && !methods && accounts.length > 0 && (
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => setPreview(true)}>
                  {t('accountGuide.method')}
                </button>
              )}
              {methods && !open && <button type="button" className="btn btn-secondary btn-sm"
                onClick={() => setPreview(false)}>{t('common.back')}</button>}
              {methods && open && <button type="button" className="btn btn-secondary btn-sm"
                onClick={() => setDismissed(true)}>{t('common.gotIt')}</button>}
              {(saved || (methods && accounts.length > 0)) && (
                <button type="button" className="btn btn-primary btn-sm" onClick={viewAction}>{t('accountGuide.showAction')}</button>
              )}
              {(done || (state.step === 'switch' && !open)) && (
                <button type="button" className="btn btn-primary btn-sm" onClick={() => exit('complete')}>
                  {t(done ? 'common.gotIt' : 'accountGuide.finish')}
                </button>
              )}
            </div>
          </div>
        </>, document.body,
      )}
    </>
  );
}
