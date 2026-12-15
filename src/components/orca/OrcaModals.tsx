import { getSnapshotPlanBadge } from '../../presentation/platformPlanBadge';
import { useCallback, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import {
  AlertTriangle,
  Check,
  ExternalLink,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  Trash2,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import type { Page } from '../../types/navigation';
import type {
  OrcaDriverKind,
  OrcaEnvVar,
  OrcaProviderBindingView,
  OrcaWorkspaceView,
} from '../../types/orca';
import { normalizeCodexSwitchError } from '../../utils/codexSwitchAuthFailure';
import { formatQoderError } from '../../utils/qoderErrors';
import { ModalErrorMessage, useModalErrorState } from '../ModalErrorMessage';
import { PlatformLaunchPathField } from '../PlatformLaunchPathField';
import { formatAccountLabel, T3codeQuotaSection } from '../t3code/t3codePresentation';
import { getAvailableOrcaAccounts, getOrcaPlatformSpec } from './orcaPlatformRegistry';
import { orcaCodexSwitchCancelled } from './useOrcaWorkspaceController';

export type OrcaModalState =
  | { kind: 'add'; driver: OrcaDriverKind }
  | { kind: 'switch'; binding: OrcaProviderBindingView }
  | { kind: 'runtime'; driver: OrcaDriverKind }
  | { kind: 'remove'; binding: OrcaProviderBindingView };

interface OrcaModalsProps {
  modal: OrcaModalState;
  suspended: boolean;
  workspace: OrcaWorkspaceView | null;
  gatewayName: string;
  maskAccountText: (value?: string | null) => string;
  renderPlanBadge: (
    driver: OrcaDriverKind,
    id?: string,
    plan?: string,
    apiService?: boolean,
  ) => ReactNode;
  onClose: () => void;
  onAdd: (driver: OrcaDriverKind, accountId: string) => Promise<unknown>;
  onSwitch: (binding: OrcaProviderBindingView, accountId: string) => Promise<unknown>;
  onRemove: (binding: OrcaProviderBindingView) => Promise<unknown>;
  onSaveRuntime: (
    driver: OrcaDriverKind,
    commandOverride: string,
    extraArgs: string,
    extraEnv: OrcaEnvVar[],
  ) => Promise<unknown>;
  onNavigate?: (page: Page) => void;
}

export function OrcaModals({
  modal,
  suspended,
  workspace,
  gatewayName,
  maskAccountText,
  renderPlanBadge,
  onClose,
  onAdd,
  onSwitch,
  onRemove,
  onSaveRuntime,
  onNavigate,
}: OrcaModalsProps) {
  const { t } = useTranslation();
  const driver: OrcaDriverKind =
    modal.kind === 'add' || modal.kind === 'runtime' ? modal.driver : modal.binding.driver;
  const spec = getOrcaPlatformSpec(driver);
  const existingRuntime = workspace?.runtimeOverrides?.[driver];

  const [busy, setBusy] = useState(false);
  const [pathSaving, setPathSaving] = useState(false);
  const [search, setSearch] = useState('');
  const [selectedId, setSelectedId] = useState('');
  const [missingCli, setMissingCli] = useState<
    'codebuddy_cli' | 'qoder_cli' | 'qoder_cn_cli' | null
  >(null);

  const [commandOverride, setCommandOverride] = useState(existingRuntime?.commandOverride ?? '');
  const [extraArgs, setExtraArgs] = useState(existingRuntime?.extraArgs ?? '');
  const [extraEnv, setExtraEnv] = useState<OrcaEnvVar[]>(
    existingRuntime?.extraEnv?.length ? existingRuntime.extraEnv : [],
  );

  const modalError = useModalErrorState();
  const dialogRef = useRef<HTMLFormElement>(null);

  const isAdd = modal.kind === 'add';
  const isSwitch = modal.kind === 'switch';
  const isRuntime = modal.kind === 'runtime';
  const isRemove = modal.kind === 'remove';
  const pickingAccount = isAdd || isSwitch;

  const accounts = pickingAccount
    ? getAvailableOrcaAccounts(
        workspace,
        driver,
        isSwitch ? modal.binding.boundAccountId : undefined,
      )
    : [];
  const query = search.trim().toLowerCase();
  const matches = accounts.filter((account) =>
    !query || formatAccountLabel(account, gatewayName, maskAccountText).toLowerCase().includes(query)
    || account.planBadge?.toLowerCase().includes(query)
    || (!account.isApiService && getSnapshotPlanBadge(driver, account.id, account.planBadge, t).label.toLowerCase().includes(query)),
  );
  const selected = accounts.some((account) => account.id === selectedId);
  const disabled = busy || pathSaving;

  const actionTitle = t(
    isAdd
      ? 't3code.providerWorkspace.addAccount'
      : isSwitch
        ? 't3code.providerWorkspace.switchAccount'
        : isRuntime
          ? 'orca.runtimeModal.title'
          : 't3code.overview.removeAccount',
  );
  const HeaderIcon = isAdd
    ? Plus
    : isSwitch
      ? RefreshCw
      : isRuntime
        ? Settings2
        : AlertTriangle;

  const close = useCallback(() => {
    if (!disabled) onClose();
  }, [disabled, onClose]);

  useEscCloseTopmost(!suspended, close, dialogRef);
  useModalFocusTrap(dialogRef, true, true, !suspended);

  const submit = async () => {
    if (busy || (pickingAccount && !selected)) return;
    modalError.clear();
    setBusy(true);
    try {
      if (isAdd) {
        await onAdd(driver, selectedId);
      } else if (isSwitch) {
        await onSwitch(modal.binding, selectedId);
      } else if (isRuntime) {
        await onSaveRuntime(driver, commandOverride, extraArgs, extraEnv);
      } else {
        await onRemove(modal.binding);
      }
      onClose();
    } catch (error) {
      setBusy(false);
      if (error === orcaCodexSwitchCancelled) return;
      const message = String(error).replace(/^Error:\s*/, '');
      if (pickingAccount && message === 'CLI_PATH_NOT_FOUND:codebuddy_cli') {
        setMissingCli('codebuddy_cli');
      } else if (pickingAccount && message === 'CLI_PATH_NOT_FOUND:qoder_cn_cli') {
        setMissingCli('qoder_cn_cli');
      } else if (pickingAccount && message === 'CLI_PATH_NOT_FOUND:qoder_cli') {
        setMissingCli('qoder_cli');
      } else if (driver === 'qoder' || driver === 'qoder_cn') {
        modalError.report(formatQoderError(error, driver === 'qoder_cn' ? 'cn' : 'global'));
      } else if (driver === 'codex') {
        modalError.report(normalizeCodexSwitchError(error).message);
      } else {
        modalError.report(message);
      }
    }
  };

  if (typeof document === 'undefined') return null;

  return createPortal(
    <div className="modal-overlay orca-modal-overlay" inert={suspended}>
      <form
        className={`modal orca-dialog${isRemove ? ' is-compact' : ''}`}
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="orca-dialog-title"
        onSubmit={(event) => {
          event.preventDefault();
          if (!disabled) void submit();
        }}
      >
        <div className="modal-header orca-dialog-header">
          <div className="orca-dialog-title-wrap">
            <span
              className={`orca-dialog-title-icon${isRemove ? ' is-danger' : ''}`}
              aria-hidden="true"
            >
              <HeaderIcon size={17} />
            </span>
            <h2 id="orca-dialog-title">
              {actionTitle} · {spec.label}
            </h2>
          </div>
          <button
            className="modal-close"
            type="button"
            aria-label={t('common.close')}
            disabled={disabled}
            onClick={close}
          >
            <X size={16} />
          </button>
        </div>

        <div className="modal-body orca-dialog-body">
          <ModalErrorMessage message={modalError.message} scrollKey={modalError.scrollKey} />
          {missingCli && (
            <PlatformLaunchPathField
              target={missingCli}
              recovery
              disabled={busy}
              onSaving={setPathSaving}
              onSaved={() => {
                setMissingCli(null);
                void submit();
              }}
            />
          )}

          {pickingAccount ? (
            <div className="orca-switch-picker">
              {(accounts.length > 0 || onNavigate) && (
                <div className="orca-switch-picker-top">
                  {accounts.length > 0 && (
                    <div className="search-box orca-modal-search">
                      <Search size={15} className="search-icon" />
                      <input
                        type="search"
                        value={search}
                        disabled={disabled}
                        aria-label={t('common.search')}
                        placeholder={t('common.search')}
                        onChange={(event) => {
                          setSearch(event.target.value);
                          setSelectedId('');
                          modalError.clear();
                        }}
                      />
                    </div>
                  )}
                  {onNavigate && (
                    <button
                      type="button"
                      data-guide-methods={(isAdd && !matches.length) || undefined} className="btn btn-secondary btn-sm orca-inline-link-btn"
                      disabled={disabled}
                      onClick={() => {
                        onClose();
                        onNavigate(spec.navPage);
                      }}
                    >
                      <ExternalLink size={13} />
                      <span>{t('t3code.overview.goAddSourceAccount', { platform: spec.label })}</span>
                    </button>
                  )}
                </div>
              )}

              {matches.length > 0 ? (
                <div
                  className="orca-picker-list"
                  role="group"
                  aria-label={t('t3code.providerWorkspace.platformAccount')}
                >
                  {matches.map((account) => {
                    const isSelected = account.id === selectedId;
                    const label = formatAccountLabel(account, gatewayName, maskAccountText);
                    return (
                      <button
                        key={account.id}
                        type="button"
                        data-guide-methods={isAdd || undefined} aria-pressed={isSelected}
                        disabled={disabled}
                        className={`orca-picker-option${isSelected ? ' is-selected' : ''}`}
                        onClick={() => {
                          modalError.clear();
                          setSelectedId(account.id);
                        }}
                      >
                        <span className="orca-picker-option-head">
                          <span
                            className={`orca-picker-radio${isSelected ? ' is-checked' : ''}`}
                            aria-hidden="true"
                          >
                            {isSelected && <Check size={12} className="orca-picker-check" />}
                          </span>
                          <span className="orca-picker-option-name" title={label}>
                            {label}
                          </span>
                          {renderPlanBadge(
                            driver,
                            account.id,
                            account.planBadge,
                            account.isApiService,
                          )}
                        </span>
                        <div className="orca-picker-option-quota">
                          <T3codeQuotaSection
                            driver={driver}
                            windows={account.windows}
                            quotaSummaryGroups={account.quotaSummaryGroups}
                            providerQuota={account.providerQuota}
                            allowQuotaOverflow={account.isApiService}
                            compact
                            emptyLabel={t('t3code.quotaQuery.empty')}
                          />
                        </div>
                      </button>
                    );
                  })}
                </div>
              ) : (
                <div className="orca-picker-empty-box">
                  <p className="orca-picker-empty">
                    {t(
                      accounts.length
                        ? 'common.shared.noMatch.title'
                        : 't3code.providerWorkspace.noAccounts',
                    )}
                  </p>
                </div>
              )}
            </div>
          ) : isRuntime ? (
            <div className="orca-runtime-form">
              <div className="orca-form-field">
                <label className="orca-form-label" htmlFor="orca-runtime-cmd">
                  {t('orca.runtimeModal.commandPath')}
                </label>
                <p className="orca-form-desc">{t('orca.runtimeModal.commandPathDesc')}</p>
                <input
                  id="orca-runtime-cmd"
                  type="text"
                  className="settings-input"
                  value={commandOverride}
                  disabled={disabled}
                  placeholder={t('orca.runtimeModal.commandPathPlaceholder')}
                  onChange={(e) => {
                    modalError.clear();
                    setCommandOverride(e.target.value);
                  }}
                />
              </div>

              <div className="orca-form-field">
                <label className="orca-form-label" htmlFor="orca-runtime-args">
                  {t('orca.runtimeModal.extraArgs')}
                </label>
                <p className="orca-form-desc">{t('orca.runtimeModal.extraArgsDesc')}</p>
                <input
                  id="orca-runtime-args"
                  type="text"
                  className="settings-input"
                  value={extraArgs}
                  disabled={disabled}
                  placeholder="--full-auto"
                  onChange={(e) => {
                    modalError.clear();
                    setExtraArgs(e.target.value);
                  }}
                />
              </div>

              <div className="orca-form-field">
                <div className="orca-env-header">
                  <div>
                    <div className="orca-form-label">{t('orca.runtimeModal.extraEnv')}</div>
                    <p className="orca-form-desc">{t('orca.runtimeModal.extraEnvDesc')}</p>
                  </div>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={disabled}
                    onClick={() => {
                      modalError.clear();
                      setExtraEnv((prev) => [...prev, { name: '', value: '' }]);
                    }}
                  >
                    <Plus size={13} aria-hidden="true" />
                    <span>{t('orca.runtimeModal.addEnv')}</span>
                  </button>
                </div>

                {extraEnv.length > 0 && (
                  <div className="orca-env-list">
                    {extraEnv.map((row, idx) => (
                      <div key={idx} className="orca-env-row">
                        <input
                          type="text"
                          className="settings-input orca-env-key"
                          placeholder="KEY"
                          value={row.name}
                          disabled={disabled}
                          onChange={(e) => {
                            const val = e.target.value;
                            setExtraEnv((prev) =>
                              prev.map((item, i) =>
                                i === idx ? { ...item, name: val } : item,
                              ),
                            );
                          }}
                        />
                        <input
                          type="text"
                          className="settings-input orca-env-val"
                          placeholder="VALUE"
                          value={row.value}
                          disabled={disabled}
                          onChange={(e) => {
                            const val = e.target.value;
                            setExtraEnv((prev) =>
                              prev.map((item, i) =>
                                i === idx ? { ...item, value: val } : item,
                              ),
                            );
                          }}
                        />
                        <button
                          type="button"
                          className="btn btn-secondary icon-only"
                          disabled={disabled}
                          aria-label={t('common.delete')}
                          onClick={() =>
                            setExtraEnv((prev) => prev.filter((_, i) => i !== idx))
                          }
                        >
                          <Trash2 size={14} aria-hidden="true" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          ) : (
            <div className="orca-confirm-card">
              <div className="orca-confirm-account">
                <span className="orca-confirm-account-name">
                  {modal.binding.boundIsApiService
                    ? gatewayName
                    : maskAccountText(
                        modal.binding.boundAccountEmail || modal.binding.displayName,
                      )}
                </span>
                {renderPlanBadge(
                  modal.binding.driver,
                  modal.binding.boundAccountId,
                  modal.binding.boundAccountPlan,
                  modal.binding.boundIsApiService,
                )}
              </div>
              <p className="orca-confirm-text">
                {t('orca.overview.removeConfirmDesc', {
                  name: modal.binding.boundIsApiService
                    ? gatewayName
                    : maskAccountText(
                        modal.binding.boundAccountEmail || modal.binding.displayName,
                      ),
                })}
              </p>
            </div>
          )}
        </div>

        <div className="modal-footer orca-dialog-footer">
          <button type="button" className="btn btn-secondary" disabled={disabled} onClick={close}>
            {t('common.cancel')}
          </button>
          <button
            type="submit"
            className={`btn ${isRemove ? 'btn-danger' : 'btn-primary'}`}
            disabled={disabled || (pickingAccount && !selected)}
          >
            {busy && <RefreshCw size={14} className="loading-spinner" />}
            <span>
              {isRemove
                ? t('t3code.overview.removeAccount')
                : isRuntime
                  ? t('common.save')
                  : actionTitle}
            </span>
          </button>
        </div>
      </form>
    </div>,
    document.body,
  );
}
