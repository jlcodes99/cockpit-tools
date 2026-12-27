import { ArrowRight, Check, LoaderCircle, Settings } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { DialogFrame } from '../DialogFrame';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { useInterfaceLayout } from './InterfaceLayout';
import type { InterfaceLayout } from '../../utils/interfaceLayout';

// Schematic previews use the active palette and never read account data.
function LayoutPreview({ classic }: { classic: boolean }) {
  const surface = 'var(--bg-surface)';
  const accent = 'var(--ws-ink)';
  const text = 'var(--ws-quiet)';
  return (
    <svg className="interface-layout-preview" viewBox="0 0 254 136" fill="none" aria-hidden="true">
      <rect width="254" height="136" fill="var(--bg-tertiary)" />
      <rect width="51" height="136" fill={classic ? 'var(--ws-ground)' : 'var(--ws-rail)'} />
      <rect x="6" y="9" width="10" height="10" rx="3" fill={accent} />
      <rect x="20" y="12" width="22" height="4" rx="2" fill={text} />
      <rect x="5" y="26" width="41" height="10" rx="3" fill={surface} />
      <rect x="5" y="43" width="41" height="11" rx="3" fill="var(--ws-active)" />
      {[0, 1, 2, 3, 4, 5].map(i => (
        <g transform={'translate(9 ' + (47 + 14 * i) + ')'} key={i} fill={i === 0 ? accent : text} opacity={i === 0 ? 1 : .44}>
          <circle cx="2" cy="1.5" r="2.3" />
          <rect x="9" width={i % 2 ? 18 : 24} height="3" rx="1.5" />
        </g>
      ))}
      <rect x="61" y="12" width="35" height="6" rx="3" fill={text} />
      <rect x="222" y="12" width="22" height="6" rx="3" fill={accent} opacity=".68" />
      {classic ? <>
        {[0, 1, 2, 3].map(i => (
          <g transform={'translate(' + (61 + 47 * i) + ' 26)'} key={i}>
            <rect width="42" height="22" rx="4" fill={surface} />
            <circle cx="10" cy="11" r="5" fill={i % 2 ? 'var(--accent)' : 'var(--primary)'} opacity=".54" />
            <rect x="20" y="7" width="15" height="3" rx="1.5" fill={text} opacity=".4" />
            <rect x="20" y="13" width="9" height="3" rx="1.5" fill={text} />
          </g>
        ))}
        {[0, 1].map(i => (
          <g transform={'translate(' + (61 + 94 * i) + ' 54)'} key={i}>
            <rect width="89" height="72" rx="6" fill={surface} />
            <rect x="8" y="9" width="40" height="4" rx="2" fill={text} />
            <rect x="63" y="8" width="18" height="6" rx="3" fill="var(--ws-active)" />
            {[0, 1].map(j => (
              <g transform={'translate(8 ' + (23 + 15 * j) + ')'} key={j}>
                <rect width="19" height="3" rx="1.5" fill={text} opacity=".5" />
                <rect y="6" width="73" height="3" rx="1.5" fill="var(--bg-tertiary)" />
                <rect y="6" width={i === j ? 57 : 33} height="3" rx="1.5" fill={i === j ? 'var(--success)' : 'var(--warning)'} />
              </g>
            ))}
            {[0, 1, 2, 3, 4, 5].map(x => <rect key={x} x={8 + 13 * x} y="56" width="9" height="8" rx="2" fill="var(--bg-tertiary)" />)}
          </g>
        ))}
      </> : <>
        <rect x="61" y="26" width="183" height="54" rx="6" fill="var(--ws-instrument)" />
        <rect x="71" y="36" width="43" height="3" rx="1.5" fill="var(--ws-signal)" />
        <rect x="71" y="46" width="60" height="6" rx="3" fill="var(--ws-instrument-text)" />
        <rect x="71" y="62" width="33" height="8" rx="2" fill="var(--ws-instrument-text)" opacity=".8" />
        {[0, 1].map(i => <g transform={'translate(' + (170 + i * 43) + ' 54)'} key={i} strokeWidth="4" strokeLinecap="round">
          <path d="M-12 9 A15 15 0 1 1 12 9" stroke="var(--ws-instrument-text)" opacity=".18" />
          <path d="M-12 9 A15 15 0 1 1 12 9" stroke={i ? 'var(--warning)' : 'var(--ws-signal)'}
            pathLength={100} strokeDasharray={i ? '50 100' : '82 100'} />
        </g>)}
        {[0, 1].map(i => <g transform={'translate(61 ' + (86 + 22 * i) + ')'} key={i}>
          <rect width="183" height="18" rx="4" fill={surface} />
          <rect x="8" y="7" width={48 + i * 7} height="4" rx="2" fill={text} opacity=".66" />
          <rect x="81" y="7" width="50" height="4" rx="2" fill="var(--bg-tertiary)" />
          <rect x="81" y="7" width={41 - 15 * i} height="4" rx="2" fill={i ? 'var(--warning)' : 'var(--success)'} />
          <rect x="151" y="5" width="25" height="8" rx="3" fill="var(--ws-active)" />
        </g>)}
      </>}
    </svg>
  );
}

export function InterfaceLayoutDialog() {
  const { t } = useTranslation();
  const { classic, failed, saving, choose, dismiss } = useInterfaceLayout();
  const current = classic ? 'classic' : 'modern';
  function select(layout: InterfaceLayout) {
    if (current === layout && !failed) dismiss();
    else choose(layout);
  }
  return (
    <div className="modal-overlay">
      <DialogFrame className="modal interface-layout-dialog" title={t('interfaceLayout.choose')} onClose={dismiss}>
        <div className="modal-body" aria-busy={saving}>
          <ModalErrorMessage message={failed ? t('workspaceUi.saveFailed') : null} />
          <p className="interface-layout-shared">{t('interfaceLayout.shared')}</p>
          <div className="interface-layout-choices">
            {(['classic', 'modern'] as const).map(layout => {
              const active = current === layout;
              const label = t(layout === 'classic' ? 'interfaceLayout.classic' : 'interfaceLayout.modern');
              const Icon = active ? saving ? LoaderCircle : Check : ArrowRight;
              return (
                <button key={layout} type="button" className="interface-layout-choice" aria-pressed={active}
                  title={label} disabled={saving} onClick={() => select(layout)}>
                  <LayoutPreview classic={layout === 'classic'} />
                  <span className="interface-layout-name">
                    <strong>{label}</strong>
                    <Icon aria-hidden size={16} className={active && saving ? 'spin' : undefined} />
                  </span>
                  <span className="interface-layout-caption">
                    {t(layout === 'classic' ? 'interfaceLayout.classicSummary' : 'interfaceLayout.modernSummary')}
                  </span>
                </button>
              );
            })}
          </div>
          <p className="interface-layout-hint"><Settings size={14} aria-hidden />{t('interfaceLayout.hint')}</p>
        </div>
      </DialogFrame>
    </div>
  );
}
