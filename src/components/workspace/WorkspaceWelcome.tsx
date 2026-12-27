import { useInterfaceLayout } from '../layout/InterfaceLayout';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowLeft, ArrowRight, Check, X } from 'lucide-react';
import {
  areDurableUiSettingsHydrated, hydrateDurableUiSettings, saveDurableUiSetting, WORKSPACE_GUIDE_KEY,
} from '../../utils/durableUiSettings';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import type { Page } from '../../types/navigation';
import { useWorkspace } from './WorkspaceProvider';
import { WorkspaceMark } from './WorkspaceMark';
import { jumpShortcut } from './workspaceShortcuts';
import './workspaceWelcome.css';

const steps = [
  { title: 'workspaceUi.tourHome', body: 'workspaceUi.tourHomeBody', label: 'workspaceUi.home' },
  { title: 'workspaceUi.compareCurrent', body: 'workspaceUi.guideCompare', label: 'workspaceUi.compare' },
  { title: 'workspaceUi.pin', body: 'workspaceUi.guidePins', label: 'workspaceUi.pin' },
] as const;

type WelcomeProps = { remote: boolean; onNavigate: (page: Page) => void };

// Let the main window render while waiting for the saved completion flag.
export function WorkspaceWelcome(props: WelcomeProps) {
  const { guideRequested, requestGuide } = useWorkspace();
  const { resolved, showChoice } = useInterfaceLayout();
  const seen = useDurableUiSetting(WORKSPACE_GUIDE_KEY) === '1';
  const [ready, setReady] = useState(areDurableUiSettingsHydrated);
  const [firstVisit, setFirstVisit] = useState(() => ready && !seen);
  useEffect(() => {
    if (ready && !seen) setFirstVisit(true);
  }, [ready, seen]);
  useEffect(() => {
    if (ready) return;
    let mounted = true;
    void hydrateDurableUiSettings().then(() => {
      if (mounted) setReady(true);
    }).catch(error => console.warn('[Workspace] Could not load guide progress', error));
    return () => { mounted = false; };
  }, [ready]);
  // Never start the workspace tour before an upgrading user picks a layout.
  if (showChoice || (!guideRequested && (!resolved || !firstVisit))) return null;
  return (
    <WorkspaceTour key={props.remote ? 'remote' : 'local'} {...props} seen={seen} onClose={() => {
      setFirstVisit(false);
      requestGuide(false);
    }} />
  );
}

// The three small diagrams mirror the controls described below. No account data is used.
function TourDiagram({ index }: { index: number }) {
  return (
    <svg className="workspace-tour-diagram" width="84" height="44" viewBox="0 0 84 44"
      fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {index === 0 && <>
        <path d="M7 6h13m6 0h12m6 0h10" opacity=".45" />
        <path d="M7 6h13" />
        {[23, 61].map((x, i) => <g key={x} transform={`translate(${x},27)`}>
          <path d="M-10 10a14 14 0 1 1 20 0" opacity=".28" strokeWidth="3" />
          <path d="M-10 10a14 14 0 1 1 20 0" pathLength="100" strokeWidth="3"
            strokeDasharray={i ? '45 100' : '78 100'} />
          <path d={i ? 'M0 2l-2-8' : 'M0 2l7-5'} />
          <circle cy="2" r="1.5" />
        </g>)}
      </>}
      {index === 1 && [4, 46].map((x, i) => <g key={x} transform={`translate(${x},5)`}>
        <rect width="34" height="34" rx="4" opacity=".46" strokeWidth="1.5" />
        <path d="M6 9l2 2 4-5M17 9h10" />
        <path d="M6 19h22M6 26h22" opacity=".27" />
        <path d={i ? 'M6 19h9M6 26h17' : 'M6 19h18M6 26h12'} />
      </g>)}
      {index === 2 && <>
        <rect x="6" y="5" width="72" height="34" rx="4" opacity=".42" strokeWidth="1.5" />
        <path d="M33 6v32M13 13h13M13 21h13M13 29h9" opacity=".48" />
        <path d="M13 21h13M63 17l-7-7m6 6-4 4 1 6-12-12 6 1 4-4m-4 9-7 7" />
      </>}
    </svg>
  );
}

type Finish = 'close' | 'home';

export function WorkspaceTour({ remote, onNavigate, onClose, seen }: WelcomeProps & {
  seen: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { setView } = useWorkspace();
  const title = useId();
  const text = useId();
  const [step, setStep] = useState(0);
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const writing = useRef(false);
  const mounted = useRef(false);
  const last = remote || step === steps.length - 1;
  const current = remote ? { title: 'workspaceUi.remoteJumpHint', body: 'workspaceUi.tourRemote' } : steps[step];
  function goToStep(value: number) {
    setStep(value);
    setFailed(false);
  }
  useLayoutEffect(() => {
    const node = dialog.current!;
    mounted.current = true;
    node.showModal();
    return () => { mounted.current = false; node.close(); };
  }, []);
  useLayoutEffect(() => { if (body.current) body.current.scrollTop = 0; }, [step]);

  function finish(destination: Finish) {
    if (writing.current) {
      if (destination === 'close') onClose();
      return;
    }
    const leave = () => {
      onClose();
      if (destination === 'home' && !remote) {
        setView('home');
        onNavigate('dashboard');
      }
    };
    if (seen || (failed && destination !== 'home')) { leave(); return; }
    writing.current = true;
    setFailed(false);
    setSaving(true);
    void saveDurableUiSetting(WORKSPACE_GUIDE_KEY, '1').then(() => {
      if (mounted.current) leave();
    }).catch(error => {
      console.warn('[Workspace] Guide completion was not saved', error);
      if (mounted.current) {
        writing.current = false;
        setSaving(false);
        setFailed(true);
      }
    });
  }

  useModalFocusTrap(dialog, true, false);
  useEscCloseTopmost(true, () => finish('close'), dialog);
  return (
    <dialog ref={dialog} className="modal workspace-tour" aria-modal="true" aria-labelledby={title} aria-describedby={text}
      onCancel={event => { event.preventDefault(); finish('close'); }}>
      <header className="workspace-tour-header">
        <WorkspaceMark size={27} /><strong>{t('workspaceUi.intro')}</strong>
        <button type="button" className="workspace-icon-btn" title={t('common.close')}
          aria-label={t('common.close')} onClick={() => finish('close')}><X size={17} /></button>
      </header>
      <div className="modal-body workspace-tour-body" ref={body}>
        {!remote && <div className="workspace-tour-steps">
          {steps.map((item, i) => {
            return (
              <button type="button" key={item.title}
                className="workspace-plain-btn workspace-tour-step" aria-label={t(item.title)} title={t(item.title)}
                aria-current={i === step ? 'step' : undefined} disabled={saving} onClick={() => goToStep(i)}>
                <TourDiagram index={i} />
                <span className="workspace-truncate">{i < step && <Check size={13} />}{t(item.label)}</span>
              </button>
            );
          })}
        </div>}
        <div className="workspace-tour-copy" aria-live="polite">
          <h2 id={title}>{t(current.title)}</h2>
          <p id={text}>{t(current.body, { shortcut: jumpShortcut })}</p>
        </div>
      </div>
      <footer className="workspace-tour-footer">
        {failed && <p role="alert">{t('workspaceUi.saveFailed')}</p>}
        <button type="button" className="workspace-plain-btn workspace-tour-skip" onClick={() => finish('close')}>
          {t(seen || failed ? 'common.close' : 'accountGuide.skip')}
        </button>
        {!remote && <span aria-hidden="true" dir="ltr">{step + 1} / {steps.length}</span>}
        {step > 0 && <button type="button" className="workspace-icon-btn" title={t('common.back')}
          aria-label={t('common.back')} disabled={saving} onClick={() => goToStep(step - 1)}><ArrowLeft size={16} /></button>}
        <button type="button" className="btn btn-primary" disabled={saving} aria-busy={saving}
          onClick={() => last ? finish(seen || remote ? 'close' : 'home') : goToStep(step + 1)}>
          {t(last ? seen || remote ? 'common.done' : 'workspaceUi.openHome' : 'workspaceUi.next')}
          {last && (seen || remote) ? <Check size={16} /> : <ArrowRight size={16} />}
        </button>
      </footer>
    </dialog>
  );
}
