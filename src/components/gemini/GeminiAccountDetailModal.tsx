import { X } from 'lucide-react';
import { useId, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { buildGeminiAccountPresentation, formatGeminiResetTime, getGeminiAccountIdentity } from '../../presentation/geminiAccountPresentation';
import type { GeminiDesktopAccount, GeminiUsageSnapshot } from '../../types/geminiDesktop';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { GeminiQuotaSection, GeminiTierBadge } from './GeminiQuotaSection';

export function GeminiAccountDialog({ title, onClose, children, footer, error, closeDisabled = false }: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  error?: string | null;
  closeDisabled?: boolean;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);
  useModalScrollLock(true);
  useModalFocusTrap(dialogRef, true);
  useEscCloseTopmost(!closeDisabled, onClose, dialogRef);

  return createPortal(
    <div className="modal-overlay gemini-desktop-overlay">
      <div ref={dialogRef} tabIndex={-1} className="modal gemini-desktop-modal" role="dialog" aria-modal="true" aria-labelledby={titleId}>
        <div className="modal-header">
          <h2 id={titleId}>{title}</h2>
          <button className="modal-close" type="button" disabled={closeDisabled} onClick={onClose} aria-label={t('common.close')}>
            <X size={18} aria-hidden="true" />
          </button>
        </div>
        <div className="modal-body">
          <ModalErrorMessage message={error} />
          {children}
        </div>
        {footer && <div className="modal-footer">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}

export function GeminiSessionBoundaries({ compact = false }: { compact?: boolean }) {
  const { t } = useTranslation();
  return (
    <div className={compact ? 'gemini-desktop-session-notes gemini-desktop-session-notes--compact' : 'gemini-desktop-session-notes'}>
      <p>{t('geminiDesktop.sessionCloud')}</p>
      <p>{t('geminiDesktop.sessionCodeMode')}</p>
      <p>{t('geminiDesktop.sessionSingleInstance')}</p>
    </div>
  );
}

export function GeminiAccountDetailModal({
  account,
  needsLocalSessionAuth = false,
  lastSuccessfulUsage,
  mask,
  onClose,
  onAuthorize,
}: {
  account: GeminiDesktopAccount;
  needsLocalSessionAuth?: boolean;
  lastSuccessfulUsage?: GeminiUsageSnapshot;
  mask: (value: string) => string;
  onClose: () => void;
  onAuthorize: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [error, setError] = useState<string | null>(null);
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const basePresentation = buildGeminiAccountPresentation(account, locale, lastSuccessfulUsage);
  const presentation = needsLocalSessionAuth && basePresentation.status !== 'pending'
    ? { ...basePresentation, status: 'reauth' as const }
    : basePresentation;
  const email = mask(getGeminiAccountIdentity(account)) || t('common.unknown');
  const alias = account.user_alias ? mask(account.user_alias) : t('common.unknown');
  const name = account.email && account.display_name ? mask(account.display_name) : null;
  return (
    <GeminiAccountDialog title={t('accounts.actions.viewDetails')} onClose={onClose} error={error}
      footer={<button className="btn btn-secondary" type="button" onClick={onClose}>{t('common.close')}</button>}>
      <div className="gemini-desktop-identity">
        <strong className="gemini-desktop-ellipsis" title={email}>{email}</strong>
        <GeminiTierBadge tier={presentation.tier} workspace={presentation.workspace} />
      </div>
      {name && <p className="gemini-desktop-ellipsis gemini-desktop-muted" title={name}>{name}</p>}
      <dl className="gemini-desktop-detail-data">
        <dt>{t('geminiDesktop.localAlias')}</dt>
        <dd className="gemini-desktop-ellipsis" title={alias}>{alias}</dd>
        <dt>{t('geminiDesktop.authSource')}</dt>
        <dd>{t(`geminiDesktop.authSources.${account.auth_source}`)}</dd>
        <dt>{t('common.shared.columns.createdAt')}</dt>
        <dd>{formatGeminiResetTime(account.created_at, locale, true) ?? '—'}</dd>
        <dt>{t('accounts.refreshTime')}</dt>
        <dd>{formatGeminiResetTime(presentation.usage?.fetched_at, locale, true) ?? '—'}</dd>
      </dl>
      <GeminiQuotaSection presentation={presentation} detailed onAuthorize={onAuthorize} onOpenError={setError} />
      <GeminiSessionBoundaries />
    </GeminiAccountDialog>
  );
}
