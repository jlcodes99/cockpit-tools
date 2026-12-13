import { useEffect, useId, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { AlertCircle, Check, FolderSymlink, Loader2, Minus, PackageOpen, PlugZap, X } from 'lucide-react';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { renderPlatformIcon } from '../../utils/platformMeta';
import { ALL_PLATFORM_IDS } from '../../types/platform';
import { SingleSelectDropdown, type SingleSelectOption } from '../SingleSelectDropdown';
import { COCKPIT_LIBRARY_SOURCE } from '../../types/clientExtensions';
import { platformAliases, type Column, type Kind, type Row, type Target } from './matrix';

export function PlatformIcon({ name, size = 18 }: { name: string; size?: number }) {
  const id = platformAliases[name] ?? ALL_PLATFORM_IDS.find((p) => p === name);
  return (
    <span className="cx-platform-icon" aria-hidden="true">
      {id ? (
        renderPlatformIcon(id, size)
      ) : name === 'plugin_cache' ? (
        <PackageOpen size={size} />
      ) : name === 'agents' ? (
        <FolderSymlink size={size} />
      ) : (
        <PlugZap size={size} />
      )}
    </span>
  );
}

export function CheckBox({
  checked,
  title,
  onClick,
  disabled,
}: {
  checked: boolean | 'mixed';
  title: string;
  onClick: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      className="cx-check"
      type="button"
      role="checkbox"
      aria-label={title}
      title={title}
      aria-checked={checked}
      disabled={disabled}
      onClick={onClick}
    >
      <span>{checked === 'mixed' ? <Minus size={12} /> : checked && <Check size={12} />}</span>
    </button>
  );
}

export function IconButton({
  label,
  children,
  onClick,
  disabled,
  pressed,
}: {
  label: string;
  children: ReactNode;
  onClick: () => void;
  disabled?: boolean;
  pressed?: boolean;
}) {
  return (
    <button
      className="cx-icon"
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      aria-pressed={pressed}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

export function targetName(target: Target, columns: Column[]) {
  const col = columns.find((c) => c.key === target.platformKey);
  return col && !target.isDefaultInstance ? col.title + ' · ' + target.displayName : target.displayName;
}

export function targetPath(t: Target, kind: Kind) {
  return (kind === 'mcp' ? t.mcpConfigPath : t.skillsDirPath) ?? '';
}

export function SourcePicker({
  row,
  targets,
  columns,
  value,
  onChange,
  disabled,
}: {
  row: Row;
  targets: Target[];
  columns: Column[];
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  const options: SingleSelectOption[] = [];
  if (row.entry.inLibrary || row.entry.isBuiltin) {
    options.push({
      value: COCKPIT_LIBRARY_SOURCE,
      label: t(
        row.entry.isBuiltin ? 'clientExtensions.common.builtin' : 'clientExtensions.library.title',
      ),
    });
  }
  for (const target of targets) {
    const site = row.sites.get(target.targetId);
    if (!site || ('inheritedFrom' in site && site.inheritedFrom)) continue;
    const text = targetName(target, columns);
    options.push({
      value: target.targetId,
      label: text,
      title: text,
      badge: !site.matchesCanonical ? (
        <span className="cx-amber">
          {t(
            site.pendingUpdate ? 'clientExtensions.library.pending' : 'clientExtensions.matrix.different',
          )}
        </span>
      ) : undefined,
      leadingIcon: <PlatformIcon name={target.platformKey} size={15} />,
    });
  }
  return (
    <SingleSelectDropdown
      className="cx-picker"
      options={options}
      value={value}
      variant="compact"
      placeholder={t('clientExtensions.matrix.pickSource')}
      menuWidth={320}
      disabled={disabled}
      ariaLabel={row.title + ' · ' + t('clientExtensions.skills.sourceTargetLabel')}
      onChange={onChange}
    />
  );
}

export function Dialog({
  title,
  onClose,
  children,
  busy = false,
  error,
  footer,
  small = false,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  busy?: boolean;
  error?: string;
  footer?: ReactNode;
  small?: boolean;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null),
    errorRef = useRef<HTMLDivElement>(null);
  const heading = useId();
  useEscCloseTopmost(true, onClose, ref);
  useEffect(() => {
    const last = document.activeElement;
    ref.current?.focus({ preventScroll: true });
    return () => {
      if (last instanceof HTMLElement && last.isConnected) last.focus({ preventScroll: true });
    };
  }, []);
  useEffect(() => {
    if (error) errorRef.current?.scrollIntoView({ block: 'nearest' });
  }, [error]);
  return createPortal(
    <div className="modal-overlay cx-overlay">
      <div
        className={'modal cx-dialog' + (small ? ' cx-short' : '')}
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-labelledby={heading}
        tabIndex={-1}
      >
        <header className="cx-dialog-head">
          <h2 title={title} id={heading}>
            {title}
          </h2>
          {busy && <Loader2 className="cx-spin" size={16} />}
          <IconButton label={t('common.close')} onClick={onClose}>
            <X size={18} />
          </IconButton>
        </header>
        <div className="modal-body cx-dialog-body">{children}</div>
        {error && (
          <div className="cx-error" ref={errorRef} role="alert">
            <AlertCircle size={16} />
            <span>{error}</span>
          </div>
        )}
        <footer className="cx-dialog-foot">
          <button type="button" className="btn btn-secondary" onClick={onClose}>
            {t(footer ? 'common.cancel' : 'common.close')}
          </button>
          {footer}
        </footer>
      </div>
    </div>,
    document.body,
  );
}
