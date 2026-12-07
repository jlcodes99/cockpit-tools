import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ChevronDown,
  CircleAlert,
  Eye,
  EyeOff,
  FileText,
  Globe,
  LayoutGrid,
  List,
  Play,
  Plus,
  RefreshCw,
  RotateCw,
  Search,
  ShieldCheck,
  Tag,
  Trash2,
  UsersRound,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { AccountLastUsed } from '../../components/AccountLastUsed';
import { AccountOverviewToolbar } from '../../components/AccountOverviewToolbar';
import { AccountRecycleBinModal } from '../../components/AccountRecycleBinModal';
import { AccountSelectionToolbar } from '../../components/AccountSelectionToolbar';
import { ProviderAccountProxyButton } from '../../components/codex/ProviderAccountProxyButton';
import { GeminiAccountDetailModal, GeminiAccountDialog } from '../../components/gemini/GeminiAccountDetailModal';
import { GeminiAccountNoteModal } from '../../components/gemini/GeminiAccountNoteModal';
import { GeminiAddAccountModal } from '../../components/gemini/GeminiAddAccountModal';
import { GeminiQuotaSection, GeminiTierBadge } from '../../components/gemini/GeminiQuotaSection';
import { MultiSelectFilterDropdown } from '../../components/MultiSelectFilterDropdown';
import { PaginationControls } from '../../components/PaginationControls';
import { PlatformOverviewTabsHeader } from '../../components/platform/PlatformOverviewTabsHeader';
import { QuickSettingsPopover } from '../../components/QuickSettingsPopover';
import { ResponsiveDisclosure } from '../../components/ResponsiveDisclosure';
import { TagEditModal } from '../../components/TagEditModal';
import { useDropdownPanelPlacement } from '../../hooks/useDropdownPanelPlacement';
import {
  buildGeminiAccountPresentation,
  getGeminiAccountIdentity,
  getGeminiTierBadge,
} from '../../presentation/geminiAccountPresentation';
import type { GeminiDesktopAccount } from '../../types/geminiDesktop';
import { GEMINI_NO_TAG, GEMINI_UNKNOWN_PLAN } from './geminiAccountOverviewModel';
import type { GeminiAccountsController } from './useGeminiAccountsController';

const PLATFORM = 'gemini_desktop';
const FLOW_NOTICE_COLLAPSED_KEY = 'agtools.gemini_desktop.flow_notice_collapsed';

function readFlowNoticeCollapsed(): boolean {
  try {
    const raw = localStorage.getItem(FLOW_NOTICE_COLLAPSED_KEY);
    return raw === null ? true : raw === '1';
  } catch {
    return true;
  }
}

function GeminiDeleteDialog({ ids, controller, onClose }: {
  ids: string[];
  controller: GeminiAccountsController;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const targets = controller.accounts.filter(({ id }) => ids.includes(id));

  const confirm = async () => {
    if (busy) return;
    setBusy(true);
    setFailed(false);
    try {
      await controller.deleteAccounts(ids);
      onClose();
    } catch {
      setFailed(true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <GeminiAccountDialog
      title={t('common.confirmDelete')}
      onClose={onClose}
      closeDisabled={busy}
      error={failed ? t('geminiDesktop.deleteFailed') : null}
      footer={(
        <>
          <button type="button" className="btn btn-secondary" disabled={busy} onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="btn btn-danger" disabled={busy} onClick={() => void confirm()}>
            {t(busy ? 'common.processing' : 'common.delete')}
          </button>
        </>
      )}
    >
      <p>{t(ids.length === 1 ? 'accounts.deleteConfirm.single' : 'accounts.deleteConfirm.multi', { count: ids.length })}</p>
      <div className="gemini-desktop-delete-list">
        {targets.map((account) => {
          const email = controller.mask(getGeminiAccountIdentity(account)) || t('common.unknown');
          return (
            <div className="gemini-desktop-identity" key={account.id}>
              <strong className="gemini-desktop-ellipsis" title={email}>{email}</strong>
              <GeminiTierBadge
                tier={getGeminiTierBadge(account)}
                workspace={account.is_workspace_user ?? account.usage?.is_workspace_user ?? false}
              />
            </div>
          );
        })}
      </div>
    </GeminiAccountDialog>
  );
}

export function GeminiAccountsOverviewView({ controller }: { controller: GeminiAccountsController }) {
  const { t, i18n } = useTranslation();
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const { grouping, prefs, setPreference, pagination, dialog, setDialog } = controller;

  const [isFlowNoticeCollapsed, setIsFlowNoticeCollapsed] = useState<boolean>(readFlowNoticeCollapsed);
  const [showTagFilter, setShowTagFilter] = useState(false);
  const tagFilterRef = useRef<HTMLDivElement | null>(null);
  const {
    panelRef: tagFilterPanelRef,
    panelPlacement: tagFilterPanelPlacement,
    scrollContainerStyle: tagFilterScrollStyle,
  } = useDropdownPanelPlacement(tagFilterRef, showTagFilter, controller.tags.length);

  useEffect(() => {
    try {
      localStorage.setItem(FLOW_NOTICE_COLLAPSED_KEY, isFlowNoticeCollapsed ? '1' : '0');
    } catch {
      // ignore storage errors
    }
  }, [isFlowNoticeCollapsed]);

  useEffect(() => {
    if (!showTagFilter) return;
    const onPointerDown = (event: MouseEvent) => {
      if (tagFilterRef.current?.contains(event.target as Node)) return;
      setShowTagFilter(false);
    };
    const timer = window.setTimeout(() => document.addEventListener('mousedown', onPointerDown), 0);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener('mousedown', onPointerDown);
    };
  }, [showTagFilter]);

  const closeDialog = () => setDialog(null);
  const dialogAccount = dialog && 'accountId' in dialog
    ? controller.accounts.find(({ id }) => id === dialog.accountId)
    : undefined;

  const usesAccountPicker = controller.clientInfo?.account_picker === true;
  const isWindowsClientAuth = controller.clientInfo?.auth_flow === 'windows_client';
  const pickerAvailable = usesAccountPicker && controller.clientInfo?.status === 'available';
  const switchLabel = t(usesAccountPicker ? 'geminiDesktop.openAccountPicker'
    : controller.clientInfo?.native_account_management === false
      ? 'geminiDesktop.nativeAccountManagementUnavailable'
      : controller.launchOnSwitch ? 'geminiDesktop.switchAndLaunch' : 'common.shared.switchAccount');
  const isList = prefs.view === 'list';
  const activeFilterCount = prefs.plans.length + prefs.tags.length;
  const hasFilters = Boolean(activeFilterCount > 0 || controller.search.trim() || grouping.activeGroupId);

  const planFilterOptions = useMemo(() => {
    const entries = Array.from(controller.planCounts.entries()).sort(([a], [b]) => {
      if (a === GEMINI_UNKNOWN_PLAN) return 1;
      if (b === GEMINI_UNKNOWN_PLAN) return -1;
      return a.localeCompare(b);
    });
    return entries.map(([value, count]) => ({
      value,
      label: `${value === GEMINI_UNKNOWN_PLAN ? t('common.unknown') : value} (${count})`,
    }));
  }, [controller.planCounts, t]);

  const recycleBinButton = (
    <button
      type="button"
      className="btn btn-secondary account-overview-recycle"
      title={t('common.recycleBin.title')}
      aria-label={t('common.recycleBin.title')}
      onClick={() => setDialog({ kind: 'recycle' })}
    >
      <Trash2 size={14} />
      <span>{t('common.recycleBin.title')}</span>
    </button>
  );

  const resolveGroupLabel = (tag: string) => (
    tag === GEMINI_NO_TAG ? t('accounts.untagged') : controller.mask(tag)
  );

  const renderCard = (account: GeminiDesktopAccount, groupKey?: string) => {
    const presentation = buildGeminiAccountPresentation(
      account,
      locale,
      controller.lastSuccessfulUsage[account.id],
    );
    const email = controller.mask(getGeminiAccountIdentity(account)) || t('common.unknown');
    const isSelected = controller.selected.has(account.id);
    const isCurrent = controller.currentAccountId === account.id;
    const isSwitching = controller.switchingAccountId === account.id;
    const isRefreshing = controller.refreshingAccountId === account.id;
    const busy = isSwitching || isRefreshing;
    const missingWindowsSession = isWindowsClientAuth && !account.has_local_snapshot;
    const needsAuth = presentation.status === 'pending' || presentation.status === 'reauth' || missingWindowsSession;
    const canSwitchSnapshot = isWindowsClientAuth
      ? account.has_local_snapshot
      : (account.has_local_snapshot || account.has_refresh_token);
    const switchDisabled = controller.busy !== null || (usesAccountPicker
      ? !pickerAvailable
      : controller.clientInfo?.native_account_management !== true
        || presentation.status === 'pending'
        || !canSwitchSnapshot);
    const accountTags = account.tags.map((tag) => tag.trim()).filter(Boolean);
    const visibleTags = accountTags.slice(0, 2);
    const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
    const noteText = account.note ? controller.mask(account.note) : null;
    const noteButtonLabel = noteText ?? t(account.has_sensitive_note ? 'accounts.accountNote.short' : 'accounts.accountNote.addShort');
    const refreshAtMs = presentation.usage?.fetched_at ? presentation.usage.fetched_at * 1000 : null;
    const authorize = () => setDialog({ kind: 'add', target: account });

    return (
      <div
        key={groupKey ? `${groupKey}-${account.id}` : account.id}
        className={`ghcp-account-card ${isCurrent ? 'current' : ''} ${isSelected ? 'selected' : ''}`}
        aria-busy={busy}
      >
        <div className="card-top">
          <div className="card-select">
            <input
              type="checkbox"
              checked={isSelected}
              aria-label={email}
              onChange={() => controller.toggleSelected(account.id)}
            />
          </div>
          <span className="account-email" title={email}>{email}</span>
          {isCurrent && (
            <span className="current-tag">{t('accounts.status.current')}</span>
          )}
          {needsAuth && (
            <button
              type="button"
              className="status-pill warning gemini-desktop-auth-pill"
              title={t(presentation.status === 'pending' ? 'geminiDesktop.authorize' : 'common.reauthorize')}
              onClick={authorize}
            >
              {t(presentation.status === 'pending'
                ? 'geminiDesktop.authorizationPending'
                : 'geminiDesktop.authorizationRequired')}
            </button>
          )}
          <GeminiTierBadge tier={presentation.tier} workspace={presentation.workspace} />
        </div>

        <div className="provider-account-proxy-row gemini-desktop-meta-row">
          <button
            type="button"
            className={`gemini-desktop-note-chip ${noteText || account.has_sensitive_note ? 'has-note' : 'empty-note'}`}
            title={noteText ?? t('accounts.accountNote.title')}
            disabled={!controller.hasLoadedAccounts}
            onClick={() => setDialog({ kind: 'note', accountId: account.id })}
          >
            <FileText size={12} aria-hidden="true" />
            <span>{noteButtonLabel}</span>
          </button>
          <ProviderAccountProxyButton platform={PLATFORM} accountId={account.id} />
        </div>

        {accountTags.length > 0 && (
          <div className="card-tags">
            {visibleTags.map((tag, idx) => {
              const maskedTag = controller.mask(tag);
              return (
                <span key={`${account.id}-${tag}-${idx}`} className="tag-pill" title={maskedTag}>
                  {maskedTag}
                </span>
              );
            })}
            {moreTagCount > 0 && <span className="tag-pill more">+{moreTagCount}</span>}
          </div>
        )}

        <div className="ghcp-quota-section">
          <GeminiQuotaSection presentation={presentation} />
        </div>

        <div className="gemini-desktop-card-time">
          <AccountLastUsed
            accountId={account.id}
            lastSwitchedAt={account.last_switched_at}
            createdAt={account.created_at}
            formatDate={controller.formatDate}
            refreshAt={refreshAtMs}
          />
        </div>

        <div className="card-footer">
          <div className="card-actions">
            <button
              type="button"
              className={`card-action-btn ${!usesAccountPicker && !isCurrent ? 'success' : ''}`}
              onClick={() => void (usesAccountPicker ? controller.openAccountPicker(account.id) : controller.switchAccount(account.id))}
              disabled={switchDisabled}
              title={switchLabel}
              aria-label={switchLabel}
            >
              {isSwitching ? <RefreshCw size={14} className="loading-spinner" /> : usesAccountPicker ? <UsersRound size={14} /> : <Play size={14} />}
            </button>
            <button
              type="button"
              className="card-action-btn"
              onClick={() => void controller.refresh(account.id)}
              disabled={controller.busy !== null || !account.has_refresh_token}
              title={t('common.shared.refreshQuota')}
              aria-label={t('common.shared.refreshQuota')}
            >
              <RotateCw size={14} className={isRefreshing ? 'loading-spinner' : undefined} />
            </button>
            <ResponsiveDisclosure variant="card">
              {needsAuth && (
                <button
                  type="button"
                  className="card-action-btn"
                  onClick={authorize}
                  title={t(presentation.status === 'pending' ? 'geminiDesktop.authorize' : 'common.reauthorize')}
                  aria-label={t(presentation.status === 'pending' ? 'geminiDesktop.authorize' : 'common.reauthorize')}
                >
                  <ShieldCheck size={14} />
                </button>
              )}
              <button
                type="button"
                className="card-action-btn"
                onClick={() => setDialog({ kind: 'detail', accountId: account.id })}
                title={t('accounts.actions.viewDetails')}
                aria-label={t('accounts.actions.viewDetails')}
              >
                <FileText size={14} />
              </button>
              <button
                type="button"
                className="card-action-btn"
                onClick={() => setDialog({ kind: 'tags', ids: [account.id] })}
                title={t('accounts.editTags')}
                aria-label={t('accounts.editTags')}
              >
                <Tag size={14} />
              </button>
              <button
                type="button"
                className="card-action-btn danger"
                disabled={controller.busy !== null}
                onClick={() => setDialog({ kind: 'delete', ids: [account.id] })}
                title={t('common.delete')}
                aria-label={t('common.delete')}
              >
                <Trash2 size={14} />
              </button>
            </ResponsiveDisclosure>
          </div>
        </div>
      </div>
    );
  };

  const renderTableRow = (account: GeminiDesktopAccount) => {
    const presentation = buildGeminiAccountPresentation(
      account,
      locale,
      controller.lastSuccessfulUsage[account.id],
    );
    const email = controller.mask(getGeminiAccountIdentity(account)) || t('common.unknown');
    const isSelected = controller.selected.has(account.id);
    const isCurrent = controller.currentAccountId === account.id;
    const isSwitching = controller.switchingAccountId === account.id;
    const isRefreshing = controller.refreshingAccountId === account.id;
    const busy = isSwitching || isRefreshing;
    const missingWindowsSession = isWindowsClientAuth && !account.has_local_snapshot;
    const needsAuth = presentation.status === 'pending' || presentation.status === 'reauth' || missingWindowsSession;
    const canSwitchSnapshot = isWindowsClientAuth
      ? account.has_local_snapshot
      : (account.has_local_snapshot || account.has_refresh_token);
    const switchDisabled = controller.busy !== null || (usesAccountPicker
      ? !pickerAvailable
      : controller.clientInfo?.native_account_management !== true
        || presentation.status === 'pending'
        || !canSwitchSnapshot);
    const accountTags = account.tags.map((tag) => tag.trim()).filter(Boolean);
    const visibleTags = accountTags.slice(0, 2);
    const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
    const refreshAtMs = presentation.usage?.fetched_at ? presentation.usage.fetched_at * 1000 : null;
    const authorize = () => setDialog({ kind: 'add', target: account });

    return (
      <tr key={account.id} className={`${isCurrent ? 'current-row' : ''} ${isSelected ? 'selected-row' : ''}`} aria-busy={busy}>
        <td>
          <input
            type="checkbox"
            checked={isSelected}
            aria-label={email}
            onChange={() => controller.toggleSelected(account.id)}
          />
        </td>
        <td>
          <div className="table-email-cell">
            <span className="table-email" title={email}>{email}</span>
            {isCurrent && <span className="current-tag">{t('accounts.status.current')}</span>}
            {needsAuth && (
              <button
                type="button"
                className="status-pill warning gemini-desktop-auth-pill"
                onClick={authorize}
              >
                {t(presentation.status === 'pending'
                  ? 'geminiDesktop.authorizationPending'
                  : 'geminiDesktop.authorizationRequired')}
              </button>
            )}
          </div>
          {accountTags.length > 0 && (
            <div className="card-tags">
              {visibleTags.map((tag, idx) => {
                const maskedTag = controller.mask(tag);
                return (
                  <span key={`${account.id}-${tag}-${idx}`} className="tag-pill" title={maskedTag}>
                    {maskedTag}
                  </span>
                );
              })}
              {moreTagCount > 0 && <span className="tag-pill more">+{moreTagCount}</span>}
            </div>
          )}
        </td>
        <td>
          <GeminiTierBadge tier={presentation.tier} workspace={presentation.workspace} />
        </td>
        <td>
          <GeminiQuotaSection presentation={presentation} compact />
        </td>
        <td>
          <AccountLastUsed
            accountId={account.id}
            lastSwitchedAt={account.last_switched_at}
            createdAt={account.created_at}
            formatDate={controller.formatDate}
            refreshAt={refreshAtMs}
          />
        </td>
        <td className="sticky-action-cell table-action-cell">
          <div className="action-buttons">
            <button
              type="button"
              className={`action-btn ${!usesAccountPicker && !isCurrent ? 'success' : ''}`}
              onClick={() => void (usesAccountPicker ? controller.openAccountPicker(account.id) : controller.switchAccount(account.id))}
              disabled={switchDisabled}
              title={switchLabel}
              aria-label={switchLabel}
            >
              {isSwitching ? <RefreshCw size={14} className="loading-spinner" /> : usesAccountPicker ? <UsersRound size={14} /> : <Play size={14} />}
            </button>
            <button
              type="button"
              className="action-btn"
              onClick={() => void controller.refresh(account.id)}
              disabled={controller.busy !== null || !account.has_refresh_token}
              title={t('common.shared.refreshQuota')}
            >
              <RotateCw size={14} className={isRefreshing ? 'loading-spinner' : undefined} />
            </button>
            <ResponsiveDisclosure variant="row">
              {needsAuth && (
                <button
                  type="button"
                  className="action-btn"
                  onClick={authorize}
                  title={t(presentation.status === 'pending' ? 'geminiDesktop.authorize' : 'common.reauthorize')}
                >
                  <ShieldCheck size={14} />
                </button>
              )}
              <button
                type="button"
                className="action-btn"
                onClick={() => setDialog({ kind: 'detail', accountId: account.id })}
                title={t('accounts.actions.viewDetails')}
              >
                <FileText size={14} />
              </button>
              <button
                type="button"
                className="action-btn"
                onClick={() => setDialog({ kind: 'tags', ids: [account.id] })}
                title={t('accounts.editTags')}
              >
                <Tag size={14} />
              </button>
              <button
                type="button"
                className="action-btn danger"
                disabled={controller.busy !== null}
                onClick={() => setDialog({ kind: 'delete', ids: [account.id] })}
                title={t('common.delete')}
              >
                <Trash2 size={14} />
              </button>
            </ResponsiveDisclosure>
          </div>
        </td>
      </tr>
    );
  };

  return (
    <div className="ghcp-accounts-page gemini-desktop-page">
      <PlatformOverviewTabsHeader platform={PLATFORM} active="overview" tabs={['overview']} />

      <div className={`ghcp-flow-notice ${isFlowNoticeCollapsed ? 'collapsed' : ''}`} role="note">
        <button
          type="button"
          className="ghcp-flow-notice-toggle"
          onClick={() => setIsFlowNoticeCollapsed((prev) => !prev)}
        >
          <div className="ghcp-flow-notice-title">
            <CircleAlert size={16} />
            <span>{t('geminiDesktop.flowNoticeTitle')}</span>
          </div>
          <ChevronDown
            size={16}
            className={`ghcp-flow-notice-arrow ${isFlowNoticeCollapsed ? 'collapsed' : ''}`}
          />
        </button>
        {!isFlowNoticeCollapsed && (
          <div className="ghcp-flow-notice-body">
            <div className="ghcp-flow-notice-desc">{t('geminiDesktop.flowNoticeDesc')}</div>
            <ul className="ghcp-flow-notice-list">
              <li>{t('geminiDesktop.flowNoticePermission')}</li>
              <li>{t('geminiDesktop.flowNoticeNetwork')}</li>
              <li>{t('geminiDesktop.sessionCloud')}</li>
              <li>{t('geminiDesktop.sessionCodeMode')}</li>
            </ul>
          </div>
        )}
      </div>

      {controller.error && (
        <div className="message-bar error" role="alert">
          <span>{t('geminiDesktop.accountsLoadFailed')}</span>
          <button
            type="button"
            className="btn btn-secondary icon-only"
            disabled={controller.loading}
            onClick={() => void controller.fetchAccounts(true)}
            title={t('common.retry')}
            aria-label={t('common.retry')}
          >
            <RefreshCw size={14} className={controller.loading ? 'loading-spinner' : undefined} />
          </button>
        </div>
      )}

      {controller.feedback && (
        <div
          className={`message-bar ${controller.feedback.kind === 'info' ? '' : controller.feedback.kind}`}
          role={controller.feedback.kind === 'error' ? 'alert' : 'status'}
        >
          <span>{controller.feedback.text}</span>
          <button type="button" onClick={controller.clearFeedback} aria-label={t('common.close')}>
            <X size={14} />
          </button>
        </div>
      )}

      <AccountOverviewToolbar>
        <div className="toolbar-left">
          <div className="search-box">
            <Search size={16} className="search-icon" aria-hidden="true" />
            <input
              type="text"
              placeholder={t('common.shared.search')}
              aria-label={t('common.shared.search')}
              value={controller.search}
              onChange={(event) => controller.setQuery(event.target.value)}
            />
          </div>
          <div className="view-switcher">
            <button
              type="button"
              className={`view-btn ${isList ? 'active' : ''}`}
              onClick={() => setPreference('view', 'list')}
              title={t('common.shared.view.list')}
              aria-label={t('common.shared.view.list')}
            >
              <List size={16} />
            </button>
            <button
              type="button"
              className={`view-btn ${!isList ? 'active' : ''}`}
              onClick={() => setPreference('view', 'cards')}
              title={t('common.shared.view.grid')}
              aria-label={t('common.shared.view.grid')}
            >
              <LayoutGrid size={16} />
            </button>
          </div>
          <ResponsiveDisclosure
            variant="filters"
            label={activeFilterCount > 0 ? t('common.activeFilters', { count: activeFilterCount }) : t('accounts.filterLabel')}
            showLabel
          >
            <MultiSelectFilterDropdown
              options={planFilterOptions}
              selectedValues={prefs.plans}
              allLabel={t('common.shared.filter.all', { count: controller.groupedAccounts.length })}
              filterLabel={t('common.shared.filterLabel')}
              clearLabel={t('accounts.clearFilter')}
              emptyLabel={t('common.none')}
              ariaLabel={t('common.shared.columns.plan')}
              onToggleValue={controller.togglePlanFilter}
              onClear={() => setPreference('plans', [])}
            />
            <div className="tag-filter" ref={tagFilterRef}>
              <button
                type="button"
                className={`tag-filter-btn ${prefs.tags.length > 0 ? 'active' : ''}`}
                onClick={() => setShowTagFilter((prev) => !prev)}
              >
                <Tag size={14} />
                {prefs.tags.length > 0
                  ? `${t('accounts.filterTagsCount')}(${prefs.tags.length})`
                  : t('accounts.filterTags')}
              </button>
              {showTagFilter && (
                <div
                  ref={tagFilterPanelRef}
                  className={`tag-filter-panel ${tagFilterPanelPlacement === 'top' ? 'open-top' : ''}`}
                >
                  {controller.tags.length === 0 ? (
                    <div className="tag-filter-empty">{t('accounts.noAvailableTags')}</div>
                  ) : (
                    <>
                      <div className="tag-filter-header">
                        <label className="group-toggle">
                          <input
                            type="checkbox"
                            checked={prefs.groupByTag}
                            onChange={() => setPreference('groupByTag', !prefs.groupByTag)}
                          />{' '}
                          {t('accounts.groupByTag')}
                        </label>
                      </div>
                      <div className="tag-filter-list" style={tagFilterScrollStyle}>
                        {controller.tags.map((tag) => (
                          <label key={tag} className="tag-filter-item">
                            <input
                              type="checkbox"
                              checked={prefs.tags.includes(tag)}
                              onChange={() => controller.toggleTagFilter(tag)}
                            />
                            <span>{controller.mask(tag)}</span>
                          </label>
                        ))}
                      </div>
                      <div className="tag-filter-actions">
                        <button
                          type="button"
                          className="tag-filter-action-btn"
                          disabled={controller.tags.every((tag) => prefs.tags.includes(tag))}
                          onClick={() => setPreference('tags', [...controller.tags])}
                        >
                          {t('common.selectAll')}
                        </button>
                        {prefs.tags.length > 0 && (
                          <button
                            type="button"
                            className="tag-filter-clear"
                            onClick={() => setPreference('tags', [])}
                          >
                            {t('common.shared.clear')}
                          </button>
                        )}
                      </div>
                    </>
                  )}
                </div>
              )}
            </div>
          </ResponsiveDisclosure>
        </div>

        <div className="toolbar-right">
          <button
            type="button"
            className="btn btn-primary icon-only"
            onClick={() => setDialog({ kind: 'add' })}
            title={t('common.shared.addAccount')}
            aria-label={t('common.shared.addAccount')}
          >
            <Plus size={14} />
          </button>
          {usesAccountPicker && (
            <button type="button" className="btn btn-secondary icon-only"
              onClick={() => void controller.openAccountPicker()}
              disabled={!pickerAvailable || controller.busy !== null}
              title={t('geminiDesktop.accountPickerHelp')} aria-label={switchLabel}>
              {controller.switchingAccountId === 'picker'
                ? <RefreshCw size={14} className="loading-spinner" />
                : <UsersRound size={14} />}
            </button>
          )}
          <button
            type="button"
            className="btn btn-secondary icon-only"
            onClick={() => void controller.refresh()}
            disabled={controller.busy !== null || controller.accounts.length === 0}
            title={t('common.shared.refreshAll')}
            aria-label={t('common.shared.refreshAll')}
          >
            <RefreshCw size={14} className={controller.refreshingAll ? 'loading-spinner' : undefined} />
          </button>
          <ResponsiveDisclosure>
            <button
              type="button"
              className="btn btn-secondary icon-only"
              onClick={controller.togglePrivacy}
              title={t(controller.privacy ? 'privacy.showSensitive' : 'privacy.hideSensitive')}
              aria-label={t(controller.privacy ? 'privacy.showSensitive' : 'privacy.hideSensitive')}
            >
              {controller.privacy ? <EyeOff size={14} /> : <Eye size={14} />}
            </button>
            <QuickSettingsPopover type={PLATFORM} />
          </ResponsiveDisclosure>
        </div>
      </AccountOverviewToolbar>

      {(controller.accounts.length > 0 || grouping.groups.length > 0) && (
        <AccountSelectionToolbar
          selectedCount={controller.selectedIds.length}
          allSelected={controller.allPaginatedSelected}
          hasSelectedInScope={controller.paginatedIds.some((id) => controller.selected.has(id))}
          disabled={controller.paginatedIds.length === 0}
          onToggleSelectAll={controller.toggleSelectAllPage}
          onClearSelection={controller.clearSelection}
          grouping={grouping}
          accounts={controller.accounts}
          selectedIds={controller.selectedIds}
          alwaysActions={recycleBinButton}
          actions={(
            <>
              <button
                type="button"
                className="btn btn-secondary icon-only"
                onClick={() => setDialog({ kind: 'tags', ids: controller.selectedIds })}
                disabled={controller.selectedIds.length === 0}
                title={`${t('accounts.editTags')} (${controller.selectedIds.length})`}
                aria-label={`${t('accounts.editTags')} (${controller.selectedIds.length})`}
              >
                <Tag size={14} />
              </button>
              <button
                type="button"
                className="btn btn-danger icon-only"
                onClick={() => setDialog({ kind: 'delete', ids: controller.selectedIds })}
                disabled={controller.busy !== null || controller.selectedIds.length === 0}
                title={`${t('common.delete')} (${controller.selectedIds.length})`}
                aria-label={`${t('common.delete')} (${controller.selectedIds.length})`}
              >
                <Trash2 size={14} />
              </button>
            </>
          )}
        />
      )}

      {controller.loading && controller.accounts.length === 0 ? (
        <div className="loading-container">
          <RefreshCw size={24} className="loading-spinner" />
          <p>{t('common.loading')}</p>
        </div>
      ) : controller.accounts.length === 0 ? (
        <div className="empty-state">
          <Globe size={48} aria-hidden="true" />
          <h3>{t('common.shared.empty.title')}</h3>
          <p>{t('geminiDesktop.flowNoticeDesc')}</p>
          <div className="gemini-desktop-empty-actions">
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => setDialog({ kind: 'add' })}
            >
              <Plus size={16} />
              {t('common.shared.addAccount')}
            </button>
            {recycleBinButton}
          </div>
        </div>
      ) : controller.filtered.length === 0 ? (
        <div className="empty-state">
          <h3>{t('accounts.noMatch.title')}</h3>
          <p>{t('accounts.noMatch.desc')}</p>
          {hasFilters && (
            <div className="gemini-desktop-empty-actions">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => {
                  setPreference('plans', []);
                  setPreference('tags', []);
                  controller.setQuery('');
                  controller.selectGroup(null);
                }}
              >
                {t('accounts.clearFilter')}
              </button>
              {recycleBinButton}
            </div>
          )}
        </div>
      ) : !isList ? (
        <div className="grid-view-container">
          {prefs.groupByTag ? (
            <div className="tag-group-list">
              {controller.groups.map((group) => {
                const key = group.tag ?? GEMINI_NO_TAG;
                return (
                  <div key={key} className="tag-group-section">
                    <div className="tag-group-header">
                      <span className="tag-group-title">{resolveGroupLabel(key)}</span>
                      <span className="tag-group-count">{group.accounts.length}</span>
                    </div>
                    <div className="tag-group-grid ghcp-accounts-grid">
                      {group.accounts.map((account) => renderCard(account, key))}
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="ghcp-accounts-grid">
              {pagination.pageItems.map((account) => renderCard(account))}
            </div>
          )}
        </div>
      ) : (
        <div className={`account-table-container${prefs.groupByTag ? ' grouped' : ''}`}>
          <table className="account-table">
            <thead>
              <tr>
                <th style={{ width: 40 }}>
                  <input
                    type="checkbox"
                    checked={controller.allPaginatedSelected}
                    aria-label={t('common.selectAll')}
                    onChange={controller.toggleSelectAllPage}
                  />
                </th>
                <th style={{ width: 240 }}>{t('common.shared.columns.email')}</th>
                <th style={{ width: 120 }}>{t('common.shared.columns.plan')}</th>
                <th>{t('instances.labels.quota')}</th>
                <th style={{ width: 150 }}>{t('accounts.lastSwitchTime')}</th>
                <th className="sticky-action-header table-action-header">
                  {t('common.shared.columns.actions')}
                </th>
              </tr>
            </thead>
            <tbody>
              {prefs.groupByTag
                ? controller.groups.map((group) => {
                    const key = group.tag ?? GEMINI_NO_TAG;
                    return [
                      <tr key={`group-${key}`} className="tag-group-row">
                        <td colSpan={6}>
                          <div className="tag-group-header">
                            <span className="tag-group-title">{resolveGroupLabel(key)}</span>
                            <span className="tag-group-count">{group.accounts.length}</span>
                          </div>
                        </td>
                      </tr>,
                      ...group.accounts.map(renderTableRow),
                    ];
                  })
                : pagination.pageItems.map(renderTableRow)}
            </tbody>
          </table>
        </div>
      )}

      {controller.filtered.length > 0 && (
        <PaginationControls
          totalItems={pagination.totalItems}
          currentPage={pagination.currentPage}
          totalPages={pagination.totalPages}
          pageSize={pagination.pageSize}
          pageSizeOptions={pagination.pageSizeOptions}
          rangeStart={pagination.rangeStart}
          rangeEnd={pagination.rangeEnd}
          canGoPrevious={pagination.canGoPrevious}
          canGoNext={pagination.canGoNext}
          onPageSizeChange={pagination.setPageSize}
          onPreviousPage={pagination.goToPreviousPage}
          onNextPage={pagination.goToNextPage}
        />
      )}

      {dialog?.kind === 'add' && (
        <GeminiAddAccountModal
          target={dialog.target}
          mask={controller.mask}
          onClose={closeDialog}
        />
      )}

      {dialog?.kind === 'detail' && dialogAccount && (
        <GeminiAccountDetailModal
          account={dialogAccount}
          needsLocalSessionAuth={isWindowsClientAuth && !dialogAccount.has_local_snapshot}
          lastSuccessfulUsage={controller.lastSuccessfulUsage[dialogAccount.id]}
          mask={controller.mask}
          onClose={closeDialog}
          onAuthorize={() => setDialog({ kind: 'add', target: dialogAccount })}
        />
      )}

      {dialog?.kind === 'note' && dialogAccount && (
        <GeminiAccountNoteModal
          account={dialogAccount}
          maskedEmail={controller.mask(getGeminiAccountIdentity(dialogAccount)) || t('common.unknown')}
          onClose={closeDialog}
          onSave={(note) => controller.saveNote(dialogAccount.id, note)}
        />
      )}

      {dialog?.kind === 'tags' && (
        <TagEditModal
          isOpen
          initialTags={
            dialog.ids.length === 1
              ? controller.accounts.find(({ id }) => id === dialog.ids[0])?.tags ?? []
              : []
          }
          onClose={closeDialog}
          onSave={async (tags) => {
            try {
              await controller.saveTags(dialog.ids, tags);
            } catch {
              throw new Error(t('geminiDesktop.tagsSaveFailed'));
            }
          }}
        />
      )}

      {dialog?.kind === 'delete' && (
        <GeminiDeleteDialog ids={dialog.ids} controller={controller} onClose={closeDialog} />
      )}

      {dialog?.kind === 'recycle' && (
        <AccountRecycleBinModal
          platform={PLATFORM}
          maskAccountText={controller.mask}
          onClose={closeDialog}
          onRestored={() => controller.accountsChanged('restore')}
        />
      )}
    </div>
  );
}
