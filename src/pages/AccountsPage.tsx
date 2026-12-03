import { useDurableUiSetting } from '../hooks/useDurableUiSetting';
import { formatAntigravityAutoSwitchQuotaReason } from '../utils/antigravitySwitchHistory';
import { useLocalHistory, type LocalHistoryRead } from '../hooks/useLocalHistory';
import { useAccountsOverviewFilterState } from '../hooks/useAccountsOverviewFilterState'
import { useAccountFormLoad } from '../hooks/useAccountFormLoad'
import { isWindowsRuntime } from '../utils/windowsOperationError'
import { previewDurableUiSetting, readDurableUiSetting, saveDurableUiSetting } from '../utils/durableUiSettings';
import { loadSavedMfaRecords, subscribeMfaVault, upsertSavedMfaRecord } from '../services/mfaRecoveryService'
import { useState, useEffect, useMemo, useRef, useCallback, Fragment, MouseEvent as ReactMouseEvent } from 'react'
import { createPortal } from 'react-dom'
import {
  RefreshCw,
  Upload,
  Trash2,
  X,
  Globe,
  Check,
  Copy,
  Lock,
  AlertTriangle,
  CircleAlert,
  Play,
  RotateCw,
  GripVertical,
  Eye,
  EyeOff,
  Tag,
  FileText,
  ExternalLink,
} from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { AccountLastUsed } from '../components/AccountLastUsed'
import { AntigravityAccountLaunchDialog as AntigravityLaunchDialog } from '../components/AntigravityAccountLaunchDialog'
import { AntigravityAccountProxyButton } from '../components/antigravity/AntigravityAccountProxyButton'
import { AntigravityProxyAccountDialog } from '../components/antigravity/AntigravityProxyAccountDialog'
import { useAntigravityProxyStore } from '../stores/useAntigravityProxyStore'
import { setAntigravityRuntimeTarget, type AntigravityLaunchClient, type AntigravityRuntimeTarget } from '../utils/antigravityRuntimeTarget'
import { useAccountStore } from '../stores/useAccountStore'
import * as accountService from '../services/accountService'
import { useAntigravityDesktopUsage } from '../hooks/useAntigravityDesktopUsage'
import { Account } from '../types/account'
import { Page } from '../types/navigation'
import {
  getAntigravityTierBadge,
} from '../utils/account'
import { formatGoogleValidationUrl } from '../utils/googleValidationUrl'
import { listen, UnlistenFn } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import { open as openFileDialog } from '@tauri-apps/plugin-dialog'
import { useModalErrorState } from '../components/ModalErrorMessage'
import { useEscClose } from '../hooks/useEscClose'
import { useMfaCountdown } from '../hooks/useMfaCountdown'
import { useEnterConfirm } from '../hooks/useEnterConfirm'
import { AntigravityGcpTosBadge } from '../components/AntigravityGcpTosBadge'
import { AntigravityQuotaSection } from '../components/AntigravityQuotaSection'
import { QuotaWindowCost } from '../components/QuotaWindowCost'
import { isAntigravityAccountCostWindow, useAntigravityAccountWindowCosts } from '../hooks/useAntigravityAccountWindowCosts'
import { useAntigravityRecycleJob } from '../hooks/useAntigravityRecycleJob'
import { isAntigravityDeletionRefresh } from '../utils/accountSyncEvents'
import {
  assignAccountsToPlatformGroup,
} from '../services/platformGroupService'
import { usePlatformAccountGroups } from '../hooks/usePlatformAccountGroups'
import {
  GroupSettings,
  DisplayGroup,
  getDisplayGroups,
  calculateOverallQuota,
  calculateGroupQuota,
  updateGroupOrder
} from '../services/groupService'
import { openUrl } from '@tauri-apps/plugin-opener'
import {
  getAntigravityModelQuotaDisplayItems,
  getAntigravityQuotaDisplayItems,
  isAccountNeedsReauth,
} from '../presentation/platformAccountPresentation'
import {
  ANTIGRAVITY_RESET_SORT_PREFIX,
  DEFAULT_ANTIGRAVITY_SORT_BY,
  createAntigravityAccountComparator,
  normalizeAntigravitySortBy,
  normalizeAntigravitySortDirection,
} from '../utils/antigravityAccountSort'
import {
  mergeIdListsPreferExisting,
  subscribeUserMemory,
} from '../utils/userMemory'
import styles from '../styles/CompactView.module.css'
import { parseFileCorruptedError, type FileCorruptedError } from '../components/FileCorruptedModal'
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
  persistPrivacyModeEnabled,
  PRIVACY_MODE_CHANGED_EVENT
} from '../utils/privacy'
import { useExportJsonModal } from '../hooks/useExportJsonModal'
import type { MultiSelectFilterOption } from '../components/MultiSelectFilterDropdown'
import {
  buildPaginatedGroups,
  buildPaginationPageSizeStorageKey,
  isEveryIdSelected,
  usePagination,
} from '../hooks/usePagination'
import {
  accountMatchesTagFilters,
  accountMatchesTypeFilters,
  buildAccountTierCounts,
  buildAccountTierFilterOptions,
  collectAvailableAccountTags,
  normalizeAccountTag,
  type AccountFilterType,
} from '../utils/accountFilters'
import { formatWakeupRuntimeError } from '../utils/wakeupRuntimeError'
import {
  buildValidAccountsFilterOption,
  splitValidityFilterValues,
} from '../utils/accountValidityFilter'
import {
  FEATURE_UNLOCK_CHANGED_EVENT,
  type FeatureUnlockChangedDetail,
  isAntigravitySeamlessSwitchFeatureUnlocked,
} from '../utils/featureUnlocks'
import {
  consumeQueuedExternalProviderImportForPlatform,
  EXTERNAL_PROVIDER_IMPORT_EVENT,
  normalizeAntigravityExternalImportToken,
} from '../utils/externalProviderImport'
import {
  readAccountsOverviewFilterField,
  readAccountsOverviewFilterPersistenceEnabled,
  readAccountsOverviewFilterStringArray,
  resolveAccountSortMode,
} from '../utils/accountsOverviewFilterPersistence'
import { useAntigravityRuntimeTarget } from '../hooks/useAntigravityRuntimeTarget'
import { useRememberMfaQuery } from '../hooks/useRememberMfaQuery'
import {
  getMfaOtpToken,
  parseMfaCredentialInput,
  type MfaRecord,
} from '../utils/mfaVault'
import { findFirstMailVerificationCode } from '../utils/mailVerificationCode'
import { AccountsOverviewView } from "./AccountsOverviewView";
import { getLocalOffsetMinutes } from '../utils/localTimeZone';
import {
  ANTIGRAVITY_ACCOUNT_NOTE_MAX_LENGTH,
  ANTIGRAVITY_FILTER_FIELD_FILTER_TYPES,
  ANTIGRAVITY_FILTER_FIELD_GROUP_BY_TAG,
  ANTIGRAVITY_FILTER_FIELD_SORT_BY,
  ANTIGRAVITY_FILTER_FIELD_SORT_DIRECTION,
  ANTIGRAVITY_FILTER_FIELD_TAG_FILTER,
  ANTIGRAVITY_FILTER_FIELD_VIEW_MODE,
  ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
  ANTIGRAVITY_TOKEN_BATCH_EXAMPLE,
  ANTIGRAVITY_TOKEN_SINGLE_EXAMPLE,
  DEFAULT_FILTER_TYPES,
  DEFAULT_TAG_FILTER,
  EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM,
  buildAntigravityAccountNoteForm,
  buildAntigravityAccountNoteUpdate,
  buildVerificationHistoryMaps,
  formatAntigravityMailPreviewTime,
  formatMfaRecordOption,
  getAntigravityAccountNoteTitle,
  hasAntigravityAccountNoteDetails,
  hasAntigravityAccountNoteFormDetails,
  isPendingAntigravityAccount,
  ANTIGRAVITY_CUSTOM_SORT_ACTIVE_KEY,
  readAntigravityCustomSortOrder,
  writeAntigravityCustomSortActive,
  writeAntigravityCustomSortOrder,
  type AccountsFilterType,
  type AntigravityAccountNoteFormState,
  type AntigravityAccountNoteMailPreviewState,
  type ExtensionImportProgressPayload,
  type VerificationHistoryBatch,
  type ViewMode,
} from './antigravityAccountOverviewModel';


interface AccountsPageProps {
  onNavigate?: (page: Page) => void
}


export type { AccountsFilterType } from './antigravityAccountOverviewModel';

const readVerificationHistory = (retry: boolean): Promise<LocalHistoryRead<VerificationHistoryBatch>> =>
  invoke('wakeup_verification_load_history', { retry })

export function useAccountsPageController({ onNavigate }: AccountsPageProps) {
  const { t, i18n } = useTranslation()
  const antigravityRuntimeTarget = useAntigravityRuntimeTarget()
  const locale = i18n.language || 'zh-CN'
  const untaggedKey = '__untagged__'
  const {
    accounts,
    currentAccountsByTarget,
    loading,
    error: storeError,
    fetchAccounts,
    fetchCurrentAccount,
    refreshQuota,
    refreshAllQuotas,
    startOAuthLogin,
    switchAccount,
    updateAccountTags,
    updateAccountNotes
  } = useAccountStore()
  const proxyAccountIds = accounts.map((account) => account.id).sort().join(',')
  useEffect(() => { void useAntigravityProxyStore.getState().reload() }, [proxyAccountIds])
  const currentAccount = currentAccountsByTarget[antigravityRuntimeTarget] ?? null
  const showDesktopUsage = isWindowsRuntime()
  const { usage: desktopUsage, failed: desktopUsageFailed } = useAntigravityDesktopUsage(showDesktopUsage)
  const activeDesktopAccountIds = useMemo(
    () => desktopUsage && new Set(desktopUsage.map(({ accountId }) => accountId)),
    [desktopUsage],
  )

  const desktopMain = antigravityRuntimeTarget === 'antigravity'
    ? desktopUsage?.find((usage) => usage.isDefault)
    : undefined
  const overviewCurrentAccountId = desktopMain?.accountId ?? currentAccount?.id ?? null
  const renderDesktopUsage = (accountId: string) =>
    desktopUsage?.filter((usage) => usage.accountId === accountId).map((usage) => {
      const label = usage.isDefault
        ? t('accounts.desktopInstanceUsage.main')
        : t('accounts.desktopInstanceUsage.named', { name: usage.instanceName })
      return (
        <span
          key={usage.instanceId}
          className={`antigravity-instance-usage ${usage.isDefault ? 'is-main' : ''}`}
          title={label}
        >
          {label}
        </span>
      )
    }) ?? []

  // ─── 验证状态标记 ────────────────────────────────────────────────────
  // 优先读 disabled_reason（新版后端写入），没有则回退到验证历史（向后兼容）
  const { records: verificationBatches, refresh: loadVerificationHistory } = useLocalHistory(readVerificationHistory)
  const { statusMap: verificationStatusMap, detailMap: verificationDetailMap } = useMemo(
    () => buildVerificationHistoryMaps(verificationBatches), [verificationBatches],
  )

  const getVerificationBadge = useCallback((account: Account) => {
    // 优先从 disabled_reason 读（新版），回退到验证历史（旧数据兼容）
    const reason = account.disabled_reason || verificationStatusMap[account.id]
    if (reason === 'tos_violation') {
      return { label: t('wakeup.errorUi.tosViolationTitle', 'TOS'), className: 'is-tos-violation' }
    }
    if (reason === 'verification_required' || isAccountNeedsReauth(account, verificationStatusMap)) {
      return { label: t('accounts.status.needsReauth', '需网页验证'), className: 'is-warning' }
    }
    return null
  }, [verificationStatusMap, t])

  const resolveValidationUrl = useCallback((account: Account) => {
    let rawUrl: string | null = null
    if (account.quota_error?.validation_url) {
      rawUrl = account.quota_error.validation_url
    } else {
      const vDetail = verificationDetailMap[account.id]
      if (vDetail?.validationUrl) {
        rawUrl = vDetail.validationUrl
      } else if (account.quota_error?.message) {
        const match = account.quota_error.message.match(/https?:\/\/[^\s"'\)]+/)
        if (match) rawUrl = match[0]
      }
    }
    if (!rawUrl) return null
    return formatGoogleValidationUrl(rawUrl, account.email)
  }, [verificationDetailMap])

  const [copiedValidationUrlAccountId, setCopiedValidationUrlAccountId] = useState<string | null>(null)
  const copiedValidationUrlTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  const handleCopyValidationUrl = useCallback(async (accountId: string, url: string) => {
    try {
      await navigator.clipboard.writeText(url)
      setCopiedValidationUrlAccountId(accountId)
      if (copiedValidationUrlTimerRef.current) {
        clearTimeout(copiedValidationUrlTimerRef.current)
      }
      copiedValidationUrlTimerRef.current = setTimeout(() => {
        setCopiedValidationUrlAccountId(null)
      }, 2000)
    } catch (err) {
      console.error('Failed to copy validation URL:', err)
    }
  }, [])

  useEffect(() => {
    return () => {
      if (copiedValidationUrlTimerRef.current) {
        clearTimeout(copiedValidationUrlTimerRef.current)
      }
    }
  }, [])

  // 文件损坏错误状态
  const [fileCorruptedError, setFileCorruptedError] = useState<FileCorruptedError | null>(null)

  // 监听 store 的 error 变化，检测文件损坏
  useEffect(() => {
    if (storeError) {
      const corrupted = parseFileCorruptedError(storeError)
      if (corrupted) {
        setFileCorruptedError(corrupted)
      }
    }
  }, [storeError])

  const initialFilterPersistenceEnabled = readAccountsOverviewFilterPersistenceEnabled(
    ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
  )

  // View mode — always remember layout independently of filter-memory switch (#1200)
  const [viewMode, setViewMode] = useAccountsOverviewFilterState<ViewMode>(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_VIEW_MODE, () => {
    const saved = readAccountsOverviewFilterField<unknown>(
      ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
      ANTIGRAVITY_FILTER_FIELD_VIEW_MODE,
      'grid',
    )
    return saved === 'grid' || saved === 'list' || saved === 'compact'
      ? saved
      : 'grid'
  }, true)
  const [privacyModeEnabled, setPrivacyModeEnabled] = useState<boolean>(() =>
    isPrivacyModeEnabledByDefault()
  )

  const handleViewModeChange = (mode: ViewMode) => {
    setViewMode(mode)
  }

  const togglePrivacyMode = () => {
    setPrivacyModeEnabled((prev) => {
      const next = !prev
      persistPrivacyModeEnabled(next)
      return next
    })
  }

  const maskAccountText = useCallback(
    (value?: string | null) => maskSensitiveValue(value, privacyModeEnabled),
    [privacyModeEnabled]
  )

  // 筛选
  const [searchQuery, setSearchQuery] = useState('')
  const [filterTypes, setFilterTypes] = useAccountsOverviewFilterState<AccountsFilterType[]>(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_FILTER_TYPES, () => {
    if (initialFilterPersistenceEnabled) {
      const saved = readAccountsOverviewFilterField<unknown>(
        ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
        ANTIGRAVITY_FILTER_FIELD_FILTER_TYPES,
        null,
      )
      if (saved !== null) {
        return readAccountsOverviewFilterStringArray(
          ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
          ANTIGRAVITY_FILTER_FIELD_FILTER_TYPES,
        ) as AccountsFilterType[]
      }
    }
    return DEFAULT_FILTER_TYPES
  })
  const [tagFilter, setTagFilter] = useAccountsOverviewFilterState<string[]>(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_TAG_FILTER, () => {
    if (initialFilterPersistenceEnabled) {
      const saved = readAccountsOverviewFilterField<unknown>(
        ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
        ANTIGRAVITY_FILTER_FIELD_TAG_FILTER,
        null,
      )
      if (saved !== null) {
        return readAccountsOverviewFilterStringArray(
          ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
          ANTIGRAVITY_FILTER_FIELD_TAG_FILTER,
        )
      }
    }
    return DEFAULT_TAG_FILTER
  })
  const [groupByTag, setGroupByTag] = useAccountsOverviewFilterState<boolean>(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_GROUP_BY_TAG, () =>
    initialFilterPersistenceEnabled
      ? Boolean(
          readAccountsOverviewFilterField<unknown>(
            ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
            ANTIGRAVITY_FILTER_FIELD_GROUP_BY_TAG,
            false,
          ),
        )
      : false,
  )

  const toggleFilterTypeValue = useCallback((value: AccountsFilterType) => {
    setFilterTypes((prev) => {
      if (prev.includes(value)) {
        return prev.filter((item) => item !== value)
      }
      return [...prev, value]
    })
  }, [])

  const clearFilterTypes = useCallback(() => {
    setFilterTypes([])
  }, [])

  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [showAddModal, setShowAddModal] = useState(false)
  const [addTab, setAddTab] = useState<'oauth' | 'token' | 'import'>('oauth')
  const [refreshing, setRefreshing] = useState<Set<string>>(new Set())
  const [refreshingAll, setRefreshingAll] = useState(false)
  const [wakeupRunning, setWakeupRunning] = useState(false)
  const [switching, setSwitching] = useState<string | null>(null)
  const [launchAccountId, setLaunchAccountId] = useState<string | null>(null)
  const [importing, setImporting] = useState(false)
  const [refreshWarnings, setRefreshWarnings] = useState<
    Record<string, { kind: 'auth' | 'error'; message: string }>
  >({})
  const [refreshResult, setRefreshResult] = useState<Record<string, 'success' | 'error'>>({})
  const [message, setMessage] = useState<{
    text: string
    tone?: 'error'
  } | null>(null)
  const [includeExportSensitiveNotes, setIncludeExportSensitiveNotes] = useState(false)
  const includeExportSensitiveNotesRef = useRef(false)
  const exportAccountIdsRef = useRef<string[]>([])
  const exportSensitiveRefreshSeqRef = useRef(0)
  const [showSwitchHistoryModal, setShowSwitchHistoryModal] = useState(false)
  const [switchHistoryClearing, setSwitchHistoryClearing] = useState(false)
  const [switchHistoryClearConfirmOpen, setSwitchHistoryClearConfirmOpen] = useState(false)
  const {
    records: switchHistory, loading: switchHistoryLoading, error: switchHistoryError,
    migrationPending: switchHistoryMigrating, refresh: refreshSwitchHistory, cleared: clearVisibleSwitchHistory,
  } = useLocalHistory(accountService.loadAntigravitySwitchHistory, undefined, undefined, showSwitchHistoryModal)
  const [antigravitySeamlessSwitchUnlocked, setAntigravitySeamlessSwitchUnlocked] = useState(
    isAntigravitySeamlessSwitchFeatureUnlocked,
  )
  const [proxyDialogAccountId, setProxyDialogAccountId] = useState<string | null>(null)
  const proxyDialogAccount = useMemo(
    () => (proxyDialogAccountId ? accounts.find((account) => account.id === proxyDialogAccountId) ?? null : null),
    [accounts, proxyDialogAccountId],
  )
  const exportModal = useExportJsonModal({
    exportFilePrefix: 'accounts_export',
    exportJsonByIds: async (ids) => {
      const raw = await accountService.exportAccounts(ids)
      if (includeExportSensitiveNotesRef.current) return raw
      try {
        const parsed = JSON.parse(raw) as unknown
        const strip = (value: unknown): unknown => {
          if (Array.isArray(value)) return value.map(strip)
          if (!value || typeof value !== 'object') return value
          const copy = { ...(value as Record<string, unknown>) }
          delete copy.two_factor_secret
          delete copy.account_password
          delete copy.phone_number
          delete copy.mail_url
          return copy
        }
        return JSON.stringify(strip(parsed), null, 2)
      } catch {
        return raw
      }
    },
    onError: (error) => {
      setMessage({
        text: t('messages.exportFailed', { error: String(error) }),
        tone: 'error',
      })
    },
  })
  const exporting = exportModal.preparing
  const [addStatus, setAddStatus] = useState<
    'idle' | 'loading' | 'success' | 'error'
  >('idle')
  const [addMessage, setAddMessage] = useState('')
  const [oauthUrl, setOauthUrl] = useState('')
  const [oauthUrlCopied, setOauthUrlCopied] = useState(false)
  const [oauthCallbackInput, setOauthCallbackInput] = useState('')
  const [oauthCallbackSubmitting, setOauthCallbackSubmitting] = useState(false)
  const [oauthCallbackError, setOauthCallbackError] = useState<string | null>(null)
  const [tokenInput, setTokenInput] = useState('')
  const [deleteConfirm, setDeleteConfirm] = useState<{
    ids: string[]
  } | null>(null)
  const {
    message: deleteConfirmError,
    scrollKey: deleteConfirmErrorScrollKey,
    set: setDeleteConfirmError,
  } = useModalErrorState()
  const [tagDeleteConfirm, setTagDeleteConfirm] = useState<{
    tag: string
    count: number
  } | null>(null)
  const {
    message: tagDeleteConfirmError,
    scrollKey: tagDeleteConfirmErrorScrollKey,
    set: setTagDeleteConfirmError,
  } = useModalErrorState()
  const [deletingTag, setDeletingTag] = useState(false)

  // Quota Detail Modal
  const [showQuotaModal, setShowQuotaModal] = useState<string | null>(null)
  const [showErrorModal, setShowErrorModal] = useState<string | null>(null)
  const [showVerificationErrorModal, setShowVerificationErrorModal] = useState<string | null>(null)

  // 标签编辑弹窗
  const [showTagModal, setShowTagModal] = useState<string | null>(null)

  // 账号备注弹窗
  const [editingAccountNoteId, setEditingAccountNoteId] = useState<string | null>(null)
  const [oauthAccountNoteMode, setOauthAccountNoteMode] = useState(false)
  const [pendingOAuthAccount, setPendingOAuthAccount] = useState<Account | null>(null)
  const [pendingOAuthEmailInput, setPendingOAuthEmailInput] = useState('')
  const [savingPendingOAuthAccount, setSavingPendingOAuthAccount] = useState(false)
  const [pendingOAuthEmailError, setPendingOAuthEmailError] = useState<string | null>(null)
  const [oauthAccountNoteForm, setOauthAccountNoteForm] = useState<AntigravityAccountNoteFormState>(
    EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM,
  )
  const [editingAccountNoteForm, setEditingAccountNoteForm] = useState<AntigravityAccountNoteFormState>(
    EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM,
  )
  const [savingAccountNote, setSavingAccountNote] = useState(false)
  const [accountNoteSecretVisible, setAccountNoteSecretVisible] = useState(true)
  const [accountNotePasswordVisible, setAccountNotePasswordVisible] = useState(true)
  const [accountNoteCopiedKey, setAccountNoteCopiedKey] = useState<string | null>(null)
  const [accountNoteFieldError, setAccountNoteFieldError] = useState<string | null>(null)
  const [savedMfaRecords, setSavedMfaRecords] = useState<MfaRecord[]>([])
  useEffect(() => subscribeMfaVault(() => setSavedMfaRecords(loadSavedMfaRecords())), [])
  const [accountNoteMfaPickerOpen, setAccountNoteMfaPickerOpen] = useState(false)
  const [accountNoteMailPreview, setAccountNoteMailPreview] = useState<AntigravityAccountNoteMailPreviewState | null>(null)
  const [accountNoteMailPreviewLoading, setAccountNoteMailPreviewLoading] = useState(false)
  const [accountNoteMailPreviewError, setAccountNoteMailPreviewError] = useState<string | null>(null)
  const accountNoteMailPreviewSeqRef = useRef(0)
  const accountNoteMailPreviewSnapshotRef = useRef<{ mailUrl: string; code: string } | null>(null)
  const {
    message: accountNoteError,
    scrollKey: accountNoteErrorScrollKey,
    set: setAccountNoteError,
  } = useModalErrorState()
  const editingAccountNoteAccount = useMemo(
    () => accounts.find((account) => account.id === editingAccountNoteId) || null,
    [accounts, editingAccountNoteId]
  )
  const activeAccountNoteForm = oauthAccountNoteMode || pendingOAuthAccount ? oauthAccountNoteForm : editingAccountNoteForm
  const activeAccountNoteEmail = oauthAccountNoteMode
    ? pendingOAuthAccount?.email ?? pendingOAuthEmailInput.trim()
    : editingAccountNoteAccount?.email ?? ''

  const openPendingOAuthAccount = useCallback((account: Account) => {
    setPendingOAuthAccount(account)
    setOauthAccountNoteMode(false)
    setEditingAccountNoteId(null)
    setEditingAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
    setAccountNoteError(null)
    setShowAddModal(true)
    setAddTab('oauth')
    setOauthAccountNoteForm(buildAntigravityAccountNoteForm(account))
    setPendingOAuthEmailInput(account.email)
    setAddStatus('idle')
    setAddMessage('')
  }, [setAccountNoteError])

  const resetAccountNoteMailPreview = useCallback(() => {
    accountNoteMailPreviewSeqRef.current += 1
    accountNoteMailPreviewSnapshotRef.current = null
    setAccountNoteMailPreview(null)
    setAccountNoteMailPreviewError(null)
    setAccountNoteMailPreviewLoading(false)
  }, [])

  const fetchAccountNoteMailPreviewForUrl = useCallback(async (rawUrl: string) => {
    const mailUrl = rawUrl.trim()
    accountNoteMailPreviewSeqRef.current += 1
    const requestSeq = accountNoteMailPreviewSeqRef.current
    setAccountNoteMailPreview(null)
    setAccountNoteMailPreviewError(null)
    if (!mailUrl) {
      accountNoteMailPreviewSnapshotRef.current = null
      setAccountNoteMailPreviewLoading(false)
      return
    }
    setAccountNoteMailPreviewLoading(true)
    try {
      const response = await accountService.fetchAccountNoteMailUrl(mailUrl)
      if (accountNoteMailPreviewSeqRef.current !== requestSeq) return
      const preview = findFirstMailVerificationCode(response.body)
      if (!preview) {
        setAccountNoteMailPreviewError(t('accounts.accountNote.mailPreviewNoCode', '未匹配到连续 6 位验证码'))
        return
      }
      const previous = accountNoteMailPreviewSnapshotRef.current
      const status = previous?.mailUrl === mailUrl
        ? previous.code === preview.code ? 'unchanged' : 'changed'
        : 'initial'
      accountNoteMailPreviewSnapshotRef.current = { mailUrl, code: preview.code }
      setAccountNoteMailPreview({ ...preview, fetchedAt: Date.now(), truncated: response.truncated, status })
    } catch (error) {
      if (accountNoteMailPreviewSeqRef.current !== requestSeq) return
      const rawError = String(error).replace(/^Error:\s*/, '')
      const httpError = rawError.match(/^MAIL_PREVIEW_HTTP_FAILED:(\d+)$/)
      const detail = rawError === 'MAIL_URL_EMPTY'
        ? t('accounts.accountNote.mailPreviewUrlRequired', '请输入邮件地址')
        : rawError === 'MAIL_URL_INVALID'
          ? t('accounts.accountNote.mailPreviewUrlInvalid', '邮件地址格式无效，请输入完整的 http:// 或 https:// 地址')
          : rawError === 'MAIL_URL_UNSUPPORTED_SCHEME'
            ? t('accounts.accountNote.mailPreviewUnsupportedProtocol', '邮件地址仅支持 http 或 https 协议')
            : httpError
              ? t('accounts.accountNote.mailPreviewHttpFailed', { defaultValue: '邮件地址请求失败：HTTP {{status}}', status: httpError[1] })
              : rawError.replace(/^MAIL_PREVIEW_[A-Z_]+:\s*/, '')
      setAccountNoteMailPreviewError(t('accounts.accountNote.mailPreviewFetchFailed', { defaultValue: '读取邮件失败：{{error}}', error: detail }))
    } finally {
      if (accountNoteMailPreviewSeqRef.current === requestSeq) setAccountNoteMailPreviewLoading(false)
    }
  }, [t])

  const mfaTimeRemaining = useMfaCountdown(
    Boolean(editingAccountNoteAccount || oauthAccountNoteMode) &&
      activeAccountNoteForm.twoFactorSecret.trim().length > 0,
  )

  const [displayGroups, setDisplayGroups] = useState<DisplayGroup[]>([])
  const [displayGroupsLoaded, setDisplayGroupsLoaded] = useState(false)

  // ─── 账号分组 ──────────────────────────────────────────
  const grouping = usePlatformAccountGroups('antigravity', () => setSelected(new Set()))
  const reportRecycleJobError = useCallback((error: unknown) => {
    setMessage({ text: t('common.recycleBin.moveFailed', { error: String(error) }), tone: 'error' })
  }, [t])
  const recycleJob = useAntigravityRecycleJob(grouping.reloadGroups, reportRecycleJobError)
  const deleting = recycleJob.busy
  const [addTargetGroupId, setAddTargetGroupId] = useState<string | null>(null)

  const addTargetGroup = useMemo(() => {
    if (!addTargetGroupId) return null
    return grouping.groups.find((group) => group.id === addTargetGroupId) || null
  }, [grouping.groups, addTargetGroupId])

  const resolveValidAccountGroupId = useCallback(
    (groupId?: string | null) => {
      const normalized = groupId?.trim()
      if (!normalized) return null
      return grouping.groups.some((group) => group.id === normalized) ? normalized : null
    },
    [grouping.groups],
  )

  const assignAccountsToAddTargetGroup = useCallback(
    async (
      targetAccounts: Array<Account | null | undefined>,
      targetGroupId = addTargetGroupId,
    ) => {
      const resolvedGroupId = resolveValidAccountGroupId(targetGroupId)
      if (!resolvedGroupId) return

      const accountIds = Array.from(
        new Set(
          targetAccounts
            .map((account) => account?.id?.trim())
            .filter((id): id is string => Boolean(id)),
        ),
      )
      if (accountIds.length === 0) return

      await assignAccountsToPlatformGroup('antigravity', resolvedGroupId, accountIds)
      await grouping.reloadGroups()
    },
    [addTargetGroupId, grouping, resolveValidAccountGroupId],
  )
  const [rememberedSortBy, setSortBy] = useAccountsOverviewFilterState<string>(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_SORT_BY, () => {
    if (!initialFilterPersistenceEnabled) {
      return DEFAULT_ANTIGRAVITY_SORT_BY
    }
    return normalizeAntigravitySortBy(
      readAccountsOverviewFilterField<unknown>(
        ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
        ANTIGRAVITY_FILTER_FIELD_SORT_BY,
        DEFAULT_ANTIGRAVITY_SORT_BY,
      ) as string,
    )
  })
  const sortBy = resolveAccountSortMode(
    rememberedSortBy,
    useDurableUiSetting(ANTIGRAVITY_CUSTOM_SORT_ACTIVE_KEY),
    DEFAULT_ANTIGRAVITY_SORT_BY,
  )
  const [sortDirection, setSortDirection] = useAccountsOverviewFilterState<'asc' | 'desc'>(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_SORT_DIRECTION, () => {
    if (!initialFilterPersistenceEnabled) {
      return 'desc'
    }
    return normalizeAntigravitySortDirection(
      readAccountsOverviewFilterField<unknown>(
        ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
        ANTIGRAVITY_FILTER_FIELD_SORT_DIRECTION,
        'desc',
      ) as string | null,
    )
  })

  const [customSortOrder, setCustomSortOrder] = useState<string[]>(
    readAntigravityCustomSortOrder
  )
  const [showCustomSortModal, setShowCustomSortModal] = useState(false)
  const [draggedCustomSortAccountId, setDraggedCustomSortAccountId] = useState<string | null>(null)
  const [customSortDropTargetId, setCustomSortDropTargetId] = useState<string | null>(null)

  // Compact view model sorting
  const [compactGroupOrder, setCompactGroupOrder] = useState<string[]>([])
  const [draggedGroupId, setDraggedGroupId] = useState<string | null>(null)
  const [hiddenGroups, setHiddenGroups] = useState<Set<string>>(new Set())
  const [groupColors, setGroupColors] = useState<Record<string, number>>({})
  const [showColorPicker, setShowColorPicker] = useState<string | null>(null)
  const [colorPickerPos, setColorPickerPos] = useState<{
    top: number
    left: number
  } | null>(null)

  // Available color options
  const colorOptions = [
    { index: 0, color: '#8b5cf6', name: 'Purple' },
    { index: 1, color: '#3b82f6', name: 'Blue' },
    { index: 2, color: '#14b8a6', name: 'Teal' },
    { index: 3, color: '#f59e0b', name: 'Orange' },
    { index: 4, color: '#ec4899', name: 'Pink' },
    { index: 5, color: '#ef4444', name: 'Red' },
    { index: 6, color: '#22c55e', name: 'Green' },
    { index: 7, color: '#6366f1', name: 'Indigo' }
  ]

  const showAddModalRef = useRef(showAddModal)
  const addTabRef = useRef(addTab)
  const oauthUrlRef = useRef(oauthUrl)
  const addStatusRef = useRef(addStatus)
  const oauthAccountNoteFormRef = useRef(oauthAccountNoteForm)
  const addTargetGroupIdRef = useRef<string | null>(null)
  const colorPickerRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    showAddModalRef.current = showAddModal
    addTabRef.current = addTab
    oauthUrlRef.current = oauthUrl
    addStatusRef.current = addStatus
    oauthAccountNoteFormRef.current = oauthAccountNoteForm
    addTargetGroupIdRef.current = addTargetGroupId
  }, [showAddModal, addTab, oauthUrl, addStatus, oauthAccountNoteForm, addTargetGroupId])

  useEffect(() => {
    const handleFeatureUnlockChanged = (event: Event) => {
      const detail = (event as CustomEvent<FeatureUnlockChangedDetail>).detail
      if (!detail || detail.feature !== 'antigravity.seamless_switch') {
        return
      }
      setAntigravitySeamlessSwitchUnlocked(Boolean(detail.unlocked))
    }

    window.addEventListener(FEATURE_UNLOCK_CHANGED_EVENT, handleFeatureUnlockChanged as EventListener)
    return () => {
      window.removeEventListener(
        FEATURE_UNLOCK_CHANGED_EVENT,
        handleFeatureUnlockChanged as EventListener,
      )
    }
  }, [])

  useEffect(() => {
    if (antigravitySeamlessSwitchUnlocked) {
      return
    }
    if (showSwitchHistoryModal) {
      setShowSwitchHistoryModal(false)
    }
    if (switchHistoryClearConfirmOpen) {
      setSwitchHistoryClearConfirmOpen(false)
    }
  }, [antigravitySeamlessSwitchUnlocked, showSwitchHistoryModal, switchHistoryClearConfirmOpen])

  // 获取账号的配额数据 (modelId -> percentage)
  const getAccountQuotas = (account: Account): Record<string, number> => {
    const quotas: Record<string, number> = {}
    if (account.quota?.models) {
      for (const model of account.quota.models) {
        quotas[model.name] = model.percentage
      }
    }
    return quotas
  }

  const getQuotaDisplayItems = (account: Account) =>
    getAntigravityQuotaDisplayItems(account, displayGroups)

  const showAccountWindowCosts = showDesktopUsage && antigravityRuntimeTarget === 'antigravity'
  const accountWindowCost = useAntigravityAccountWindowCosts(
    showAccountWindowCosts,
    showAccountWindowCosts ? accounts.map((account) => ({ accountId: account.id, items: getQuotaDisplayItems(account) })) : [],
  )

  const getAvailableAICreditsDisplay = (account: Account): string => {
    const credits = account.quota?.credits || []
    if (credits.length === 0) return ''

    let total = 0
    let hasValidAmount = false

    for (const credit of credits) {
      if (credit.credit_amount == null) continue
      const parsed = Number.parseFloat(String(credit.credit_amount).replace(/,/g, '').trim())
      if (!Number.isFinite(parsed)) continue
      total += parsed
      hasValidAmount = true
    }

    if (!hasValidAmount) return ''
    return total.toFixed(2).replace(/\.?0+$/, '')
  }

  const loadPersistedOverviewFilters = useCallback(() => {
    const savedViewMode = readAccountsOverviewFilterField<unknown>(
      ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
      ANTIGRAVITY_FILTER_FIELD_VIEW_MODE,
      'grid',
    )
    if (savedViewMode === 'grid' || savedViewMode === 'list' || savedViewMode === 'compact') {
      setViewMode(savedViewMode)
    }

    const savedFilterTypes = readAccountsOverviewFilterField<unknown>(
      ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
      ANTIGRAVITY_FILTER_FIELD_FILTER_TYPES,
      null,
    )
    setFilterTypes(
      savedFilterTypes !== null
        ? (readAccountsOverviewFilterStringArray(
            ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
            ANTIGRAVITY_FILTER_FIELD_FILTER_TYPES,
          ) as AccountsFilterType[])
        : DEFAULT_FILTER_TYPES
    )

    const savedTagFilter = readAccountsOverviewFilterField<unknown>(
      ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
      ANTIGRAVITY_FILTER_FIELD_TAG_FILTER,
      null,
    )
    setTagFilter(
      savedTagFilter !== null
        ? readAccountsOverviewFilterStringArray(
            ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
            ANTIGRAVITY_FILTER_FIELD_TAG_FILTER,
          )
        : DEFAULT_TAG_FILTER
    )

    setGroupByTag(
      Boolean(
        readAccountsOverviewFilterField<unknown>(
          ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
          ANTIGRAVITY_FILTER_FIELD_GROUP_BY_TAG,
          false,
        ),
      ),
    )

    setSortBy(
      normalizeAntigravitySortBy(
        readAccountsOverviewFilterField<unknown>(
          ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
          ANTIGRAVITY_FILTER_FIELD_SORT_BY,
          DEFAULT_ANTIGRAVITY_SORT_BY,
        ) as string,
      ),
    )

    setSortDirection(
      normalizeAntigravitySortDirection(
        readAccountsOverviewFilterField<unknown>(
          ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
          ANTIGRAVITY_FILTER_FIELD_SORT_DIRECTION,
          'desc',
        ) as string | null,
      ),
    )
  }, [])

  const resetOverviewFilters = useCallback(() => {
    setViewMode('grid')
    setFilterTypes([])
    setTagFilter([])
    setGroupByTag(false)
    setSortBy(DEFAULT_ANTIGRAVITY_SORT_BY)
    setSortDirection('desc')
  }, [])

  useEffect(() => {
    const handleConfigUpdated = () => {
      const nextFilterPersistenceEnabled = readAccountsOverviewFilterPersistenceEnabled(
        ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
      )
      if (nextFilterPersistenceEnabled) {
        loadPersistedOverviewFilters()
      } else {
        resetOverviewFilters()
      }
      setPrivacyModeEnabled(isPrivacyModeEnabledByDefault())
      void fetchAccounts()
    }

    const handlePrivacyModeChanged = (event: Event) => {
      const isEnabled = (event as CustomEvent<boolean>).detail
      setPrivacyModeEnabled(isEnabled)
    }

    window.addEventListener('config-updated', handleConfigUpdated)
    window.addEventListener(PRIVACY_MODE_CHANGED_EVENT, handlePrivacyModeChanged as EventListener)
    return () => {
      window.removeEventListener('config-updated', handleConfigUpdated)
      window.removeEventListener(PRIVACY_MODE_CHANGED_EVENT, handlePrivacyModeChanged as EventListener)
    }
  }, [loadPersistedOverviewFilters, resetOverviewFilters, fetchAccounts])

  useEffect(() => {
    return subscribeUserMemory(() => {
      setCustomSortOrder((prev) =>
        mergeIdListsPreferExisting(readAntigravityCustomSortOrder(), prev),
      )
    })
  }, [])

  // Sync customSortOrder when accounts load or change
  useEffect(() => {
    if (accounts.length === 0) {
      return
    }
    const accountIds = accounts.map((account) => account.id)
    setCustomSortOrder((prev) => {
      const next = [...prev]
      const seen = new Set(next)
      for (const accountId of accountIds) {
        if (!seen.has(accountId)) {
          next.push(accountId)
          seen.add(accountId)
        }
      }
      const unchanged =
        next.length === prev.length &&
        next.every((accountId, index) => accountId === prev[index])
      return unchanged ? prev : next
    })
  }, [accounts])

  const isCustomSortActive = sortBy === 'custom'
  const customSortAccounts = useMemo(() => {
    const accountMap = new Map(
      accounts.map((account) => [account.id, account])
    )
    const result: Account[] = []
    const seen = new Set<string>()

    customSortOrder.forEach((accountId) => {
      const account = accountMap.get(accountId)
      if (!account || seen.has(accountId)) return
      result.push(account)
      seen.add(accountId)
    })

    accounts.forEach((account) => {
      if (seen.has(account.id)) return
      result.push(account)
      seen.add(account.id)
    })

    return result
  }, [accounts, customSortOrder])

  const customSortAccountIds = useMemo(
    () => customSortAccounts.map((account) => account.id),
    [customSortAccounts]
  )

  const draggedOrder = useRef<string[] | null>(null)
  const moveCustomSortAccount = useCallback(
    (accountId: string, direction: 'up' | 'down') => {
      const currentIndex = customSortAccountIds.indexOf(accountId)
      if (currentIndex < 0) return
      const targetIndex =
        direction === 'up' ? currentIndex - 1 : currentIndex + 1
      if (targetIndex < 0 || targetIndex >= customSortAccountIds.length) return
      const next = [...customSortAccountIds]
      const [moved] = next.splice(currentIndex, 1)
      next.splice(targetIndex, 0, moved)
      setCustomSortOrder(next)
      writeAntigravityCustomSortOrder(next)
    },
    [customSortAccountIds]
  )

  const stopCustomSortDragging = useCallback(() => {
    if (draggedOrder.current) {
      writeAntigravityCustomSortOrder(draggedOrder.current)
      draggedOrder.current = null
    }
    setDraggedCustomSortAccountId(null)
    setCustomSortDropTargetId(null)
  }, [])

  const handleCustomSortDragStart = useCallback(
    (event: ReactMouseEvent, accountId: string) => {
      if (event.button !== 0) return
      event.preventDefault()
      event.stopPropagation()
      setDraggedCustomSortAccountId(accountId)
      setCustomSortDropTargetId(null)
    },
    []
  )

  const handleCustomSortDragMove = useCallback(
    (targetAccountId: string) => {
      if (!draggedCustomSortAccountId) return
      if (draggedCustomSortAccountId === targetAccountId) {
        setCustomSortDropTargetId(null)
        return
      }
      const fromIndex = customSortAccountIds.indexOf(
        draggedCustomSortAccountId
      )
      const toIndex = customSortAccountIds.indexOf(targetAccountId)
      if (fromIndex < 0 || toIndex < 0) return
      setCustomSortDropTargetId(targetAccountId)
      const next = [...customSortAccountIds]
      const [moved] = next.splice(fromIndex, 1)
      next.splice(toIndex, 0, moved)
      draggedOrder.current = next
      setCustomSortOrder(next)
    },
    [customSortAccountIds, draggedCustomSortAccountId]
  )

  const resetCustomSortOrder = useCallback(() => {
    const next = accounts.map((account) => account.id)
    setCustomSortOrder(next)
    writeAntigravityCustomSortOrder(next)
  }, [accounts])

  useEffect(() => {
    if (!showCustomSortModal || !draggedCustomSortAccountId) return
    window.addEventListener('mouseup', stopCustomSortDragging)
    return () => window.removeEventListener('mouseup', stopCustomSortDragging)
  }, [showCustomSortModal, draggedCustomSortAccountId, stopCustomSortDragging])

  useEffect(() => {
    if (!showCustomSortModal) stopCustomSortDragging()
  }, [showCustomSortModal, stopCustomSortDragging])

  const handleSortByChange = useCallback(
    (value: string) => {
      setSortBy(value)
      writeAntigravityCustomSortActive(value === 'custom')
      if (value === 'custom') {
        setShowCustomSortModal(true)
      }
    },
    [setSortBy]
  )

  useEffect(() => {
    if (!displayGroupsLoaded) {
      return
    }
    const normalizedSortBy = normalizeAntigravitySortBy(sortBy)
    if (
      normalizedSortBy === 'overall' ||
      normalizedSortBy === 'created_at' ||
      normalizedSortBy === 'last_switched_at' ||
      normalizedSortBy === 'default' ||
      normalizedSortBy === 'custom'
    ) {
      return
    }

    if (normalizedSortBy.startsWith(ANTIGRAVITY_RESET_SORT_PREFIX)) {
      const targetGroupId = normalizedSortBy.slice(ANTIGRAVITY_RESET_SORT_PREFIX.length)
      if (displayGroups.some((group) => group.id === targetGroupId)) {
        return
      }
      setSortBy(DEFAULT_ANTIGRAVITY_SORT_BY)
      return
    }

    if (!displayGroups.some((group) => group.id === normalizedSortBy)) {
      setSortBy(DEFAULT_ANTIGRAVITY_SORT_BY)
    }
  }, [displayGroups, displayGroupsLoaded, sortBy])

  const customSortOrderIndex = useMemo(() => {
    const map = new Map<string, number>()
    customSortOrder.forEach((accountId, index) => {
      map.set(accountId, index)
    })
    return map
  }, [customSortOrder])

  const accountSortComparator = useMemo(
    () =>
      createAntigravityAccountComparator({
        sortBy,
        sortDirection,
        displayGroups,
        currentAccountId: overviewCurrentAccountId,
        activeAccountIds: activeDesktopAccountIds,
        customSortOrderIndex,
      }),
    [overviewCurrentAccountId, activeDesktopAccountIds, displayGroups, sortBy, sortDirection, customSortOrderIndex]
  )

  const availableTags = useMemo(() => collectAvailableAccountTags(accounts), [accounts])

  const isAbnormalAccount = useCallback(
    (account: Account): boolean => {
      const isDisabled = account.disabled
      const isForbidden = Boolean(account.quota?.is_forbidden)
      const hasWarning = Boolean(refreshWarnings[account.email])
      const verificationReason = account.disabled_reason || verificationStatusMap[account.id]
      const hasVerificationIssue =
        verificationReason === 'verification_required' || verificationReason === 'tos_violation'
      const needsReauth = isAccountNeedsReauth(account, verificationStatusMap)
      return isDisabled || isForbidden || hasWarning || hasVerificationIssue || needsReauth
    },
    [refreshWarnings, verificationStatusMap]
  )

  const validAccountCount = useMemo(
    () => accounts.reduce((count, account) => (isAbnormalAccount(account) ? count : count + 1), 0),
    [accounts, isAbnormalAccount]
  )

  // 筛选后的账号
  const filteredAccounts = useMemo(() => {
    let result = [...accounts]

    // 分组过滤
    if (grouping.activeGroupId) {
      result = grouping.filterAccountsByGroup(result)
    }

    // 搜索过滤
    if (searchQuery.trim()) {
      const query = searchQuery.toLowerCase()
      result = result.filter((acc) => acc.email.toLowerCase().includes(query))
    }

    // 类型过滤（多选）
    if (filterTypes.length > 0) {
      const { requireValidAccounts, selectedTypes } = splitValidityFilterValues(filterTypes)
      if (requireValidAccounts) {
        result = result.filter((acc) => !isAbnormalAccount(acc))
      }
      if (selectedTypes.size > 0) {
        result = result.filter((acc) =>
          accountMatchesTypeFilters(
            acc,
            selectedTypes as Set<AccountFilterType>,
            verificationStatusMap
          )
        )
      }
    }

    // 标签过滤
    if (tagFilter.length > 0) {
      const selectedTags = new Set(tagFilter.map(normalizeAccountTag))
      result = result.filter((acc) => accountMatchesTagFilters(acc, selectedTags))
    }
    result.sort(accountSortComparator)
    return result
  }, [
    accounts,
    searchQuery,
    filterTypes,
    tagFilter,
    accountSortComparator,
    verificationStatusMap,
    isAbnormalAccount,
    grouping.activeGroupId,
    grouping.filterAccountsByGroup,
  ])

  const groupedAccounts = useMemo(() => {
    if (!groupByTag) return [] as Array<[string, typeof filteredAccounts]>
    const groups = new Map<string, typeof filteredAccounts>()
    const selectedTags = new Set(tagFilter.map(normalizeAccountTag))

    filteredAccounts.forEach((account) => {
      const tags = (account.tags || []).map(normalizeAccountTag).filter(Boolean)
      const matchedTags =
        selectedTags.size > 0
          ? tags.filter((tag) => selectedTags.has(tag))
          : tags

      if (matchedTags.length === 0) {
        if (!groups.has(untaggedKey)) groups.set(untaggedKey, [])
        groups.get(untaggedKey)?.push(account)
        return
      }

      matchedTags.forEach((tag) => {
        if (!groups.has(tag)) groups.set(tag, [])
        groups.get(tag)?.push(account)
      })
    })

    return Array.from(groups.entries()).sort(([aKey], [bKey]) => {
      if (aKey === untaggedKey) return -1
      if (bKey === untaggedKey) return 1
      return aKey.localeCompare(bKey)
    })
  }, [filteredAccounts, groupByTag, tagFilter, untaggedKey])

  const pagination = usePagination({
    items: filteredAccounts,
    storageKey: buildPaginationPageSizeStorageKey('accounts'),
  })
  const paginatedAccounts = pagination.pageItems
  const paginatedIds = useMemo(
    () => paginatedAccounts.map((account) => account.id),
    [paginatedAccounts]
  )
  const paginatedGroupedAccounts = useMemo(
    () => buildPaginatedGroups(groupedAccounts, paginatedAccounts),
    [groupedAccounts, paginatedAccounts]
  )
  const allPaginatedSelected = useMemo(
    () => isEveryIdSelected(selected, paginatedIds),
    [paginatedIds, selected]
  )

  const hasVisibleAccountGroups = false

  // 统计数量
  const tierCounts = useMemo(
    () => buildAccountTierCounts(accounts, verificationStatusMap),
    [accounts, verificationStatusMap]
  )

  const tierFilterOptions = useMemo<MultiSelectFilterOption[]>(
    () => [
      ...buildAccountTierFilterOptions(t, tierCounts),
      buildValidAccountsFilterOption(t, validAccountCount),
    ],
    [
      t,
      tierCounts.FREE,
      tierCounts.PRO,
      tierCounts.TOS_VIOLATION,
      tierCounts.ULTRA,
      tierCounts.UNKNOWN,
      tierCounts.VERIFICATION_REQUIRED,
      validAccountCount,
    ]
  )

  // Display groups are native data; their presentation is a separate preference.
  const loadDisplayGroups = async () => {
    try {
      setDisplayGroups(await getDisplayGroups())
    } catch (e) {
      console.error('Failed to load display groups:', e)
    } finally {
      setDisplayGroupsLoaded(true)
    }
  }

  useEffect(() => {
    const reload = () => {
      const parse = (key: 'compactGroupOrder' | 'compactGroupColors' | 'compactHiddenGroups') => {
        try {
          return JSON.parse(readDurableUiSetting(key) ?? 'null')
        } catch {
          return null
        }
      }
      const order = parse('compactGroupOrder')
      const ids = displayGroups.map(group => group.id)
      const validOrder = Array.isArray(order)
        ? [...new Set(order.filter((id): id is string => typeof id === 'string' && ids.includes(id)))]
        : []
      setCompactGroupOrder([...validOrder, ...ids.filter(id => !validOrder.includes(id))])
      setGroupColors(parse('compactGroupColors') ?? {})
      const hidden = parse('compactHiddenGroups')
      setHiddenGroups(new Set(Array.isArray(hidden) ? hidden.filter(id => typeof id === 'string') : []))
    }
    reload()
    window.addEventListener('agtools:compact-groups-changed', reload)
    return () => window.removeEventListener('agtools:compact-groups-changed', reload)
  }, [displayGroups])

  // 获取按紧凑模式排序后的分组
  const getOrderedDisplayGroups = () => {
    if (compactGroupOrder.length === 0) return displayGroups
    return compactGroupOrder
      .map((id) => displayGroups.find((g) => g.id === id))
      .filter((g): g is DisplayGroup => g !== undefined)
  }

  // 获取模型颜色索引
  const getGroupColorIndex = (groupId: string, fallbackIndex: number) => {
    return groupColors[groupId] ?? fallbackIndex
  }

  const toggleGroupVisibility = (groupId: string) => {
    const next = new Set(hiddenGroups)
    if (next.has(groupId)) next.delete(groupId)
    else next.add(groupId)
    previewDurableUiSetting('compactHiddenGroups', JSON.stringify([...next]))
  }

  const setGroupColor = (groupId: string, colorIndex: number) => {
    previewDurableUiSetting('compactGroupColors', JSON.stringify({ ...groupColors, [groupId]: colorIndex }))
    setShowColorPicker(null)
    setColorPickerPos(null)
  }

  // Open color picker with position calculation
  const openColorPicker = useCallback(
    (e: React.MouseEvent, groupId: string, isOpen: boolean) => {
      e.stopPropagation()
      if (isOpen) {
        setShowColorPicker(null)
        setColorPickerPos(null)
      } else {
        const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
        setColorPickerPos({
          top: rect.bottom + 6,
          left: rect.left + rect.width / 2
        })
        setShowColorPicker(groupId)
      }
    },
    []
  )

  // Drag-and-drop sorting handler - using mouse events for smooth animation
  const handleDragStart = (e: React.MouseEvent, groupId: string) => {
    e.preventDefault()
    e.stopPropagation()
    setDraggedGroupId(groupId)
  }

  const handleDragMove = (targetGroupId: string) => {
    if (!draggedGroupId || draggedGroupId === targetGroupId) return

    const newOrder = [...compactGroupOrder]
    const draggedIndex = newOrder.indexOf(draggedGroupId)
    const targetIndex = newOrder.indexOf(targetGroupId)

    if (draggedIndex !== -1 && targetIndex !== -1) {
      newOrder.splice(draggedIndex, 1)
      newOrder.splice(targetIndex, 0, draggedGroupId)
      setCompactGroupOrder(newOrder)
    }
  }

  const handleDragEnd = async () => {
    if (draggedGroupId && compactGroupOrder.length > 0) {
      // Persist order to backend and localStorage
      try {
        await updateGroupOrder(compactGroupOrder)
        await saveDurableUiSetting('compactGroupOrder', JSON.stringify(compactGroupOrder))
      } catch (e) {
        console.error('Failed to save group order:', e)
      }
    }
    setDraggedGroupId(null)
  }

  useEffect(() => {
    fetchAccounts()
    fetchCurrentAccount(antigravityRuntimeTarget)
    loadDisplayGroups()

    let unlisten: UnlistenFn | undefined

    listen<string>('accounts:refresh', async ({ payload }) => {
      if (isAntigravityDeletionRefresh(payload)) {
        await grouping.reloadGroups()
        return
      }
      if (payload === 'account_restored') {
        await fetchAccounts({ background: true, fresh: true })
        return
      }
      await fetchAccounts()
      await fetchCurrentAccount(antigravityRuntimeTarget)
      const latestAccounts = useAccountStore.getState().accounts
      const accountsWithoutQuota = latestAccounts.filter(
        (acc) => !acc.pending_oauth && !acc.quota?.models?.length
      )
      if (accountsWithoutQuota.length > 0) {
        await Promise.allSettled(
          accountsWithoutQuota.map((acc) => refreshQuota(acc.id, antigravityRuntimeTarget))
        )
        await fetchAccounts()
      }
      loadVerificationHistory()
    }).then((fn) => {
      unlisten = fn
    })

    return () => {
      if (unlisten) unlisten()
    }
  }, [fetchAccounts, fetchCurrentAccount, grouping.reloadGroups, loadVerificationHistory, refreshQuota])

  // Click outside to close color picker
  useEffect(() => {
    if (!showColorPicker) return

    const handleClickOutside = (e: MouseEvent) => {
      if (
        colorPickerRef.current &&
        !colorPickerRef.current.contains(e.target as Node)
      ) {
        setShowColorPicker(null)
        setColorPickerPos(null)
      }
    }

    document.addEventListener('mousedown', handleClickOutside)
    return () => document.removeEventListener('mousedown', handleClickOutside)
  }, [showColorPicker])

  useEffect(() => {
    let unlistenUrl: UnlistenFn | undefined
    let unlistenCallback: UnlistenFn | undefined

    listen<string>('oauth-url-generated', (event) => {
      setOauthUrl(String(event.payload || ''))
    }).then((fn) => {
      unlistenUrl = fn
    })

    listen('oauth-callback-received', async () => {
      if (!showAddModalRef.current) return
      if (addTabRef.current !== 'oauth') return
      if (addStatusRef.current === 'loading') return
      if (!oauthUrlRef.current) return

      setOauthCallbackSubmitting(false)
      setOauthCallbackError(null)
      setAddStatus('loading')
      setAddMessage(t('accounts.oauth.authorizing'))
      try {
        const newAccount = await accountService.completeOAuthLogin(
          buildAntigravityAccountNoteUpdate(oauthAccountNoteFormRef.current),
        )
        await fetchAccounts()
        await fetchCurrentAccount(antigravityRuntimeTarget)
        await assignAccountsToAddTargetGroup([newAccount], addTargetGroupIdRef.current)
        setAddStatus('success')
        setAddMessage(t('accounts.oauth.success'))
        setTimeout(() => {
          setShowAddModal(false)
          setAddStatus('idle')
          setAddMessage('')
          setOauthUrl('')
        }, 1200)
      } catch (e) {
        setAddStatus('error')
        setAddMessage(t('accounts.oauth.failed', { error: String(e) }))
      }
    }).then((fn) => {
      unlistenCallback = fn
    })

    return () => {
      if (unlistenUrl) unlistenUrl()
      if (unlistenCallback) unlistenCallback()
    }
  }, [assignAccountsToAddTargetGroup, fetchAccounts, fetchCurrentAccount])

  useEffect(() => {
    if (!showAddModal || addTab !== 'oauth' || oauthUrl) return
    accountService
      .prepareOAuthUrl()
      .then((url) => {
        if (typeof url === 'string' && url.length > 0) {
          setOauthUrl(url)
          setOauthCallbackError(null)
        }
      })
      .catch((e) => {
        console.error('准备 OAuth 链接失败:', e)
      })
  }, [showAddModal, addTab, oauthUrl])

  useEffect(() => {
    if (showAddModal && addTab === 'oauth') return
    if (!oauthUrl) return
    accountService.cancelOAuthLogin().catch(() => { })
    setOauthUrl('')
    setOauthUrlCopied(false)
  }, [showAddModal, addTab, oauthUrl])

  useEffect(() => {
    return () => {
      if (!showAddModalRef.current || addTabRef.current !== 'oauth') return
      accountService.cancelOAuthLogin().catch(() => { })
    }
  }, [])

  const handleRefresh = async (accountId: string) => {
    setRefreshing((prev) => new Set(prev).add(accountId))
    try {
      await refreshQuota(accountId, antigravityRuntimeTarget)
      setRefreshResult((prev) => ({ ...prev, [accountId]: 'success' }))
      setTimeout(() => setRefreshResult((prev) => { const next = { ...prev }; delete next[accountId]; return next }), 2000)
    } catch (e) {
      console.error(e)
      setRefreshResult((prev) => ({ ...prev, [accountId]: 'error' }))
      setTimeout(() => setRefreshResult((prev) => { const next = { ...prev }; delete next[accountId]; return next }), 2000)
    } finally {
      loadVerificationHistory()
      setRefreshing((prev) => { const next = new Set(prev); next.delete(accountId); return next })
    }
  }

  const handleRefreshAll = async () => {
    setRefreshingAll(true)
    try {
      if (grouping.activeGroup) {
        // 分组内刷新：只刷新该组的账号
        const groupAccountIds = new Set(grouping.activeGroup.accountIds)
        const groupAccounts = accounts.filter((acc) => groupAccountIds.has(acc.id))
        await Promise.allSettled(
          groupAccounts.map((acc) => refreshQuota(acc.id, antigravityRuntimeTarget))
        )
      } else {
        const stats = await refreshAllQuotas()
        setRefreshWarnings(buildWarningMapFromDetails(stats.details || []))
      }
    } catch (e) {
      console.error(e)
    } finally {
      loadVerificationHistory()
      setRefreshingAll(false)
    }
  }

  const handleWakeupSelected = async () => {
    if (selected.size === 0 || wakeupRunning) return
    setWakeupRunning(true)
    setMessage(null)
    const selectedIdSet = new Set(selected)
    const selectedAccounts = accounts.filter((account) => selectedIdSet.has(account.id))
    try {
      await invoke('wakeup_ensure_runtime_ready')
      const models = await invoke<Array<{ id: string }>>('fetch_available_models')
      const model = models.find((item) => item.id)?.id
      if (!model) {
        throw new Error(t('wakeup.notice.testMissingModel'))
      }
      const results = await Promise.allSettled(
        selectedAccounts.map((account) =>
          invoke('trigger_wakeup', {
            accountId: account.id,
            model,
            prompt: undefined,
            maxOutputTokens: 0,
            cancelScopeId: undefined,
          }),
        ),
      )
      const failed = results.filter((result) => result.status === 'rejected').length
      const success = results.length - failed
      setMessage({
        text:
          failed > 0
            ? t('messages.actionFailed', {
                action: t('wakeup.runTest'),
                error: `${success}/${results.length}`,
              })
            : t('messages.actionSuccess', { action: t('wakeup.runTest') }),
        tone: failed > 0 ? 'error' : undefined,
      })
    } catch (error) {
      setMessage({
        text: t('messages.actionFailed', {
          action: t('wakeup.runTest'),
          error: formatWakeupRuntimeError(String(error).replace(/^Error:\s*/, ''), t),
        }),
        tone: 'error',
      })
    } finally {
      setWakeupRunning(false)
    }
  }

  const handleDelete = (accountId: string) => {
    setDeleteConfirmError(null)
    setDeleteConfirm({ ids: [accountId] })
  }

  const handleBatchDelete = () => {
    if (selected.size === 0) return
    setDeleteConfirmError(null)
    setDeleteConfirm({ ids: Array.from(selected) })
  }

  const confirmDelete = async () => {
    if (!deleteConfirm || deleting) return
    const ids = new Set(deleteConfirm.ids)
    setDeleteConfirmError(null)
    try {
      if (!await recycleJob.start(deleteConfirm.ids)) return
      setSelected((prev) => new Set([...prev].filter((id) => !ids.has(id))))
      setDeleteConfirm(null)
      setMessage({ text: t('common.recycleBin.moveStarted', { count: ids.size }) })
    } catch (error) {
      setDeleteConfirmError(t('common.recycleBin.moveFailed', { error: String(error) }))
    }
  }

  const resetAddModalState = useCallback(() => {
    setAddStatus('idle')
    setAddMessage('')
    setTokenInput('')
    setOauthUrlCopied(false)
    setOauthCallbackInput('')
    setOauthCallbackSubmitting(false)
    setOauthCallbackError(null)
  }, [])

  const openAddModal = useCallback((tab: 'oauth' | 'token' | 'import') => {
    setAddTargetGroupId(resolveValidAccountGroupId(grouping.activeGroupId))
    setAddTab(tab)
    setShowAddModal(true)
    setPendingOAuthAccount(null)
    setPendingOAuthEmailInput('')
    setOauthAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
    setPendingOAuthEmailError(null)
    resetAddModalState()
  }, [grouping.activeGroupId, resetAddModalState, resolveValidAccountGroupId])

  const consumeExternalProviderImport = useCallback(() => {
    const request = consumeQueuedExternalProviderImportForPlatform('antigravity')
    if (!request) {
      console.info('[ExternalImport][AccountsPage] 当前无 antigravity 待处理导入请求')
      return
    }
    console.info('[ExternalImport][AccountsPage] 消费到导入请求，准备打开导入弹框', {
      page: request.page,
      autoImport: request.autoImport,
      tokenLength: request.token.length,
      source: request.source ?? null,
    })
    openAddModal('token')
    const normalizedTokenInput = normalizeAntigravityExternalImportToken(request.token)
    setTokenInput(normalizedTokenInput)
    setAddStatus('idle')
    setAddMessage('')
    console.info('[ExternalImport][AccountsPage] 已打开导入弹框并写入 tokenInput', {
      normalizedLength: normalizedTokenInput.length,
      normalizedLooksLikeJson: normalizedTokenInput.trim().startsWith('{'),
    })
  }, [openAddModal])

  useEffect(() => {
    const handleExternalImportEvent = () => {
      console.info('[ExternalImport][AccountsPage] 收到前端外部导入事件')
      consumeExternalProviderImport()
    }
    console.info('[ExternalImport][AccountsPage] 初始化时尝试消费外部导入队列')
    consumeExternalProviderImport()
    window.addEventListener(EXTERNAL_PROVIDER_IMPORT_EVENT, handleExternalImportEvent)
    return () => {
      window.removeEventListener(EXTERNAL_PROVIDER_IMPORT_EVENT, handleExternalImportEvent)
    }
  }, [consumeExternalProviderImport])

  const closeAddModal = () => {
    if (addStatus === 'loading') {
      accountService.cancelOAuthLogin().catch(() => { })
    }
    setShowAddModal(false)
    setAddTargetGroupId(null)
    resetAddModalState()
    setOauthUrl('')
    setPendingOAuthAccount(null)
    setPendingOAuthEmailInput('')
    setPendingOAuthEmailError(null)
    setOauthAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
  }

  useEscClose(showAddModal, closeAddModal);
  useEscClose(showSwitchHistoryModal, () => setShowSwitchHistoryModal(false));
  useEscClose(Boolean(deleteConfirm) && !deleting, () => {
    setDeleteConfirm(null)
    setDeleteConfirmError(null)
  });
  useEnterConfirm(Boolean(deleteConfirm) && !deleting, () => {
    void confirmDelete()
  });
  useEscClose(Boolean(tagDeleteConfirm) && !deletingTag, () => {
    setTagDeleteConfirm(null)
    setTagDeleteConfirmError(null)
  });
  useEnterConfirm(Boolean(tagDeleteConfirm) && !deletingTag, () => {
    void confirmDeleteTag()
  });

  const runModalAction = async (
    label: string,
    action: () => Promise<void>,
    closeOnSuccess = true
  ) => {
    setAddStatus('loading')
    setAddMessage(t('messages.actionRunning', { action: label }))
    try {
      await action()
      setAddStatus('success')
      setAddMessage(t('messages.actionSuccess', { action: label }))
      if (closeOnSuccess) {
        setTimeout(() => {
          setShowAddModal(false)
          resetAddModalState()
        }, 1200)
      }
    } catch (e) {
      setAddStatus('error')
      setAddMessage(
        t('messages.actionFailed', { action: label, error: String(e) })
      )
    }
  }

  const handleOAuthStart = async () => {
    await runModalAction(t('modals.import.oauthAction'), async () => {
      const account = await startOAuthLogin(buildAntigravityAccountNoteUpdate(oauthAccountNoteForm))
      await fetchAccounts()
      await fetchCurrentAccount(antigravityRuntimeTarget)
      await assignAccountsToAddTargetGroup([account])
    })
  }

  const handleOAuthComplete = async () => {
    await runModalAction(t('modals.import.oauthAction'), async () => {
      const account = await accountService.completeOAuthLogin(
        buildAntigravityAccountNoteUpdate(oauthAccountNoteForm),
      )
      await fetchAccounts()
      await fetchCurrentAccount(antigravityRuntimeTarget)
      await assignAccountsToAddTargetGroup([account])
    })
  }

  const handleSavePendingOAuthAccount = async () => {
    if (savingPendingOAuthAccount) return
    const email = pendingOAuthEmailInput.trim()
    setPendingOAuthEmailError(null)
    if (!email || !email.includes('@')) {
      setPendingOAuthEmailError(t('codex.pendingAuth.emailRequired', '请输入账号邮箱'))
      return
    }
    const rawSecret = oauthAccountNoteForm.twoFactorSecret.trim()
    const parsedSecret = rawSecret ? parseMfaCredentialInput(rawSecret) : null
    if (rawSecret && !parsedSecret) {
      setAccountNoteFieldError(t('accounts.accountNote.twoFactorSecretInvalid', '2FA 秘钥格式无效，请输入 Base32 secret 或 otpauth:// 链接'))
      openOAuthAccountNoteModal()
      return
    }
    setSavingPendingOAuthAccount(true)
    setAddStatus('loading')
    setAddMessage(t('codex.pendingAuth.saving', '正在保存待授权账号...'))
    try {
      const account = await accountService.createPendingOAuthAccount(email, {
        ...buildAntigravityAccountNoteUpdate(oauthAccountNoteForm),
        twoFactorSecret: parsedSecret?.secret ?? rawSecret,
      })
      setOauthAccountNoteForm((previous) => ({
        ...previous,
        twoFactorSecret: parsedSecret?.secret ?? rawSecret,
      }))
      await fetchAccounts()
      await assignAccountsToAddTargetGroup([account])
      setPendingOAuthAccount(account)
      setAddStatus('success')
      setAddMessage(t('codex.pendingAuth.saved', '待授权账号已保存'))
      window.setTimeout(() => {
        setShowAddModal(false)
        resetAddModalState()
        setOauthUrl('')
        setPendingOAuthAccount(null)
        setPendingOAuthEmailInput('')
        setOauthAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
      }, 900)
    } catch (error) {
      setAddStatus('error')
      setAddMessage(t('codex.pendingAuth.saveFailed', { defaultValue: '保存待授权账号失败：{{error}}', error: String(error).replace(/^Error:\s*/, '') }))
    } finally {
      setSavingPendingOAuthAccount(false)
    }
  }

  const handlePendingOAuthStart = async () => {
    if (!pendingOAuthAccount) return
    await runModalAction(t('modals.import.oauthAction'), async () => {
      const account = await accountService.startOAuthLogin(buildAntigravityAccountNoteUpdate(oauthAccountNoteForm))
      await fetchAccounts()
      await fetchCurrentAccount(antigravityRuntimeTarget)
      await assignAccountsToAddTargetGroup([account])
    })
  }

  const handlePendingOAuthComplete = async () => {
    if (!pendingOAuthAccount) return
    await runModalAction(t('modals.import.oauthAction'), async () => {
      const account = await accountService.completeOAuthLogin(buildAntigravityAccountNoteUpdate(oauthAccountNoteForm))
      await fetchAccounts()
      await fetchCurrentAccount(antigravityRuntimeTarget)
      await assignAccountsToAddTargetGroup([account])
    })
  }

  const handleSwitch = (accountId: string) => {
    setMessage(null)
    const targetAccount = accounts.find((account) => account.id === accountId)
    if (isPendingAntigravityAccount(targetAccount)) {
      if (targetAccount) openPendingOAuthAccount(targetAccount)
      return
    }
    setLaunchAccountId(accountId)
  }

  const confirmLaunchSwitch = async (
    client: AntigravityLaunchClient, launch: boolean, options?: accountService.AntigravityCliLaunchOptions, instanceId?: string,
  ) => {
    if (!launchAccountId) return
    setSwitching(launchAccountId)
    try {
      const namedDesktop = client === 'antigravity' && instanceId && instanceId !== '__default__'
      if (namedDesktop) await accountService.switchAntigravityDesktopInstance(launchAccountId, instanceId, launch)
      const account = namedDesktop ? accounts.find((item) => item.id === launchAccountId)! : client === 'cli'
        ? await accountService.switchAntigravityCli(launchAccountId, launch, options)
        : await switchAccount(launchAccountId, client, launch, true)
      if (client !== 'cli') setAntigravityRuntimeTarget(client)
      setMessage({ text: namedDesktop && !launch ? t('instances.messages.accountAppliesOnLaunch')
        : t('messages.switched', { email: maskAccountText(account.email) }) })
    } finally {
      void Promise.allSettled([
        fetchAccounts(), fetchCurrentAccount('antigravity'), fetchCurrentAccount('antigravity_ide'),
      ])
      setSwitching(null)
    }
  }

  const openSwitchHistoryModal = () => {
    if (!antigravitySeamlessSwitchUnlocked) {
      return
    }
    setShowSwitchHistoryModal(true)
    setSwitchHistoryClearConfirmOpen(false)
  }

  const handleClearSwitchHistory = () => {
    if (switchHistoryClearing || switchHistoryLoading || switchHistory.length === 0) {
      return
    }
    setSwitchHistoryClearConfirmOpen(true)
  }

  const confirmClearSwitchHistory = async () => {
    setSwitchHistoryClearing(true)
    try {
      await accountService.clearAntigravitySwitchHistory()
      clearVisibleSwitchHistory()
      setSwitchHistoryClearConfirmOpen(false)
    } catch (error) {
      setSwitchHistoryClearConfirmOpen(false)
      setMessage({
        text: t('accounts.switchHistory.clearFailed', { error: String(error) }),
        tone: 'error',
      })
    } finally {
      setSwitchHistoryClearing(false)
    }
  }

  const formatSwitchHistoryStage = (stage?: string | null) => {
    if (stage === 'local') {
      return t('accounts.switchHistory.stageLocal', '本地落盘')
    }
    if (stage === 'client_start') {
      return t('accounts.switchHistory.stageClientStart', '启动客户端')
    }
    if (stage === 'seamless') {
      return t('accounts.switchHistory.stageSeamless', '扩展无感')
    }
    return t('accounts.switchHistory.stageUnknown', '未知阶段')
  }

  const formatSwitchHistoryTrigger = (triggerType?: string | null) => {
    if (triggerType === 'auto') {
      return t('accounts.switchHistory.triggerAuto', '自动切换')
    }
    if (triggerType === 'manual') {
      return t('accounts.switchHistory.triggerManual', '手动切换')
    }
    return t('accounts.switchHistory.triggerUnknown', '未知')
  }

  const formatSwitchHistoryOrigin = (triggerSource?: string | null) => {
    const normalizedSource = (triggerSource || '').trim().toLowerCase()
    if (normalizedSource.startsWith('tools.ws.')) {
      return t('accounts.switchHistory.originPlugin', '插件端')
    }
    if (normalizedSource.startsWith('tools.account.')) {
      return t('accounts.switchHistory.originDesktop', '桌面端')
    }
    return t('accounts.switchHistory.originUnknown', '未知')
  }

  const formatSwitchHistoryAutoRule = (rule?: string | null) => {
    if (rule === 'current_disabled') {
      return t('accounts.switchHistory.autoReasonRuleCurrentDisabled', '当前账号已禁用')
    }
    if (rule === 'current_quota_forbidden') {
      return t('accounts.switchHistory.autoReasonRuleQuotaForbidden', '当前账号配额受限')
    }
    if (rule === 'group_and_credits_below_threshold') {
      return t('accounts.switchHistory.autoReasonRuleGroupAndCreditsBelowThreshold', '模型分组和 Credits 同时低于阈值')
    }
    if (rule === 'group_below_threshold') {
      return t('accounts.switchHistory.autoReasonRuleGroupBelowThreshold', '模型分组低于阈值')
    }
    if (rule === 'credits_below_threshold') {
      return t('accounts.switchHistory.autoReasonRuleCreditsBelowThreshold', '剩余 Credits 低于阈值')
    }
    return t('accounts.switchHistory.triggerUnknown', '未知')
  }

  const formatSwitchHistoryAutoScope = (scopeMode?: string | null) => {
    if (scopeMode === 'selected_groups') {
      return t('accounts.switchHistory.autoReasonScopeSelectedGroups', '指定模型分组')
    }
    return t('accounts.switchHistory.autoReasonScopeAnyGroup', '任一模型分组')
  }

  const formatSwitchHistoryAutoReason = (
    reason?: accountService.AntigravityAutoSwitchReason | null
  ) => {
    if (!reason) {
      return t('accounts.switchHistory.autoReasonUnknown', '自动切号触发，未记录详细原因')
    }
    const formatCreditsValue = (value?: number | null) => {
      if (typeof value !== 'number' || !Number.isFinite(value)) {
        return '-'
      }
      return value.toFixed(2).replace(/\.?0+$/, '')
    }
    const quotaReason = formatAntigravityAutoSwitchQuotaReason(reason)
    const selectedGroupText = (reason.selectedGroupNames || []).join('、')
    const creditsThresholdText =
      reason.creditsEnabled && typeof reason.creditsThreshold === 'number'
        ? String(reason.creditsThreshold)
        : '-'
    const currentCreditsText = reason.creditsEnabled
      ? formatCreditsValue(reason.currentCreditsRemaining)
      : '-'
    return t('accounts.switchHistory.autoReason', {
      rule: formatSwitchHistoryAutoRule(reason.rule),
      quotaThreshold: quotaReason.quotaThreshold,
      creditsThreshold: creditsThresholdText,
      scope: formatSwitchHistoryAutoScope(reason.scopeMode),
      selectedGroups: selectedGroupText || '-',
      hitGroups: quotaReason.hitGroups || '-',
      currentCredits: currentCreditsText,
      candidates: reason.candidateCount ?? 0,
      defaultValue:
        '规则：{{rule}}；额度阈值：{{quotaThreshold}}%；Credits 阈值：{{creditsThreshold}}；范围：{{scope}}；监控分组：{{selectedGroups}}；命中分组：{{hitGroups}}；当前 Credits：{{currentCredits}}；候选账号：{{candidates}}',
    })
  }

  const handleImportFromTools = async () => {
    setImporting(true)
    setAddStatus('loading')
    setAddMessage(t('modals.import.importingTools'))
    try {
      const imported = await accountService.importFromOldTools()
      await fetchAccounts()
      await Promise.allSettled(imported.map((acc) => refreshQuota(acc.id, antigravityRuntimeTarget)))
      await fetchAccounts()
      await assignAccountsToAddTargetGroup(imported)
      if (imported.length === 0) {
        setAddStatus('error')
        setAddMessage(t('modals.import.noAccountsFound'))
      } else {
        setAddStatus('success')
        setAddMessage(t('messages.importSuccess', { count: imported.length }))
        setTimeout(() => {
          setShowAddModal(false)
          resetAddModalState()
        }, 1200)
      }
    } catch (e) {
      setAddStatus('error')
      setAddMessage(t('messages.importFailed', { error: String(e) }))
    }
    setImporting(false)
  }

  const handleImportFromLocal = async (target: AntigravityRuntimeTarget) => {
    setImporting(true)
    setAddStatus('loading')
    setAddMessage(t('modals.import.importingLocal'))
    try {
      const imported = await accountService.importFromLocal(target)
      await fetchAccounts()
      await new Promise((resolve) => setTimeout(resolve, 180))
      await fetchAccounts()
      await refreshQuota(imported.id, target)
      await fetchAccounts()
      await assignAccountsToAddTargetGroup([imported])
      setAddStatus('success')
      setAddMessage(
        t('messages.importLocalSuccess', { email: maskAccountText(imported.email) })
      )
      setTimeout(() => {
        setShowAddModal(false)
        resetAddModalState()
      }, 1200)
    } catch (e) {
      setAddStatus('error')
      setAddMessage(t('messages.importFailed', { error: String(e) }))
    }
    setImporting(false)
  }

  const handleImportFromFiles = async () => {
    let unlistenProgress: UnlistenFn | undefined
    try {
      const selected = await openFileDialog({
        multiple: true,
        filters: [{ name: 'JSON', extensions: ['json'] }],
      })
      if (!selected || (Array.isArray(selected) && selected.length === 0)) return
      const paths = Array.isArray(selected) ? selected : [selected]
      setImporting(true)
      setAddStatus('loading')
      setAddMessage(t('modals.import.importingFiles', { count: paths.length }))

      unlistenProgress = await listen<{ current: number; total: number; email: string }>(
        'accounts:file-import-progress',
        (event) => {
          const { current, total, email } = event.payload ?? {}
          if (current > 0 && total > 0) {
            const label = email ? ` ${email}` : ''
            setAddMessage(`${t('modals.import.importingFiles', { count: total })} ${current}/${total}${label}`)
          }
        }
      )

      const result = await accountService.importFromFiles(paths)
      const { imported, failed } = result
      await fetchAccounts()
      await Promise.allSettled(
        imported.filter((account) => !account.pending_oauth).map((account) => refreshQuota(account.id, antigravityRuntimeTarget)),
      )
      await fetchAccounts()
      await assignAccountsToAddTargetGroup(imported)
      if (imported.length === 0 && failed.length === 0) {
        setAddStatus('error')
        setAddMessage(t('modals.import.noAccountsFound'))
      } else if (failed.length > 0) {
        // 有失败的，显示失败列表，不自动关闭弹窗
        const failedList = failed.map((f) => f.email).join(', ')
        setAddStatus(imported.length > 0 ? 'success' : 'error')
        setAddMessage(
          `${t('messages.importSuccess', { count: imported.length })}，${t('messages.importPartialFailed', { failCount: failed.length, failList: failedList })}`
        )
      } else {
        setAddStatus('success')
        setAddMessage(t('messages.importSuccess', { count: imported.length }))
        setTimeout(() => {
          setShowAddModal(false)
          resetAddModalState()
        }, 1200)
      }
    } catch (e) {
      setAddStatus('error')
      setAddMessage(t('messages.importFailed', { error: String(e) }))
    } finally {
      if (unlistenProgress) {
        unlistenProgress()
      }
      setImporting(false)
    }
  }

  const handleImportFromExtension = async () => {
    setImporting(true)
    setAddStatus('loading')
    setAddMessage(t('modals.import.importingExtension'))
    let unlistenProgress: UnlistenFn | undefined
    try {
      const knownAccountIds = new Set(accounts.map((account) => account.id))
      unlistenProgress = await listen<ExtensionImportProgressPayload>(
        'accounts:extension-import-progress',
        (event) => {
          const payload = event.payload ?? {}
          const current = Number(payload.current ?? 0)
          const total = Number(payload.total ?? 0)
          if (current > 0 && total > 0) {
            setAddMessage(
              t('accounts.token.importProgress', {
                current,
                total
              })
            )
          }
        }
      )
      const count = await accountService.syncFromExtension()
      await fetchAccounts()
      await fetchCurrentAccount(antigravityRuntimeTarget)
      if (count > 0) {
        const imported = (await accountService.listAccounts()).filter(
          (account) => !knownAccountIds.has(account.id),
        )
        await assignAccountsToAddTargetGroup(imported)
      }
      if (count === 0) {
        setAddStatus('error')
        setAddMessage(t('modals.import.noAccountsFound'))
      } else {
        setAddStatus('success')
        setAddMessage(t('messages.importSuccess', { count }))
        setTimeout(() => {
          setShowAddModal(false)
          resetAddModalState()
        }, 1200)
      }
    } catch (e) {
      setAddStatus('error')
      setAddMessage(t('messages.importFailed', { error: String(e) }))
    } finally {
      if (unlistenProgress) {
        unlistenProgress()
      }
      setImporting(false)
    }
  }

  const extractRefreshTokens = (input: string) => {
    const tokens = input.split(/\r?\n/).flatMap((line) => {
      const trimmed = line.trim()
      if (!trimmed) return []
      return /\s/.test(trimmed) ? trimmed.match(/1\/\/[a-zA-Z0-9_-]+/g) ?? [] : [trimmed]
    })
    return Array.from(new Set(tokens))
  }

  const handleTokenImport = async () => {
    const trimmedInput = tokenInput.trim()
    const quickNoteLines = trimmedInput.split(/\r?\n/).map((line) => line.trim()).filter((line) => line.includes('----'))
    if (quickNoteLines.length > 0 && !trimmedInput.startsWith('{') && !trimmedInput.startsWith('[')) {
        setImporting(true)
        setAddStatus('loading')
        try {
          const imported = await accountService.importFromJson(trimmedInput)
          await fetchAccounts()
          await assignAccountsToAddTargetGroup(imported)
          setAddStatus('success')
          setAddMessage(t('messages.importSuccess', { count: imported.length }))
        } catch (error) {
          setAddStatus('error')
          setAddMessage(t('messages.importFailed', { error: String(error) }))
        } finally {
          setImporting(false)
        }
        return
    }
    if (trimmedInput.startsWith('{') || trimmedInput.startsWith('[')) {
      setImporting(true)
      setAddStatus('loading')
      try {
        const importedAccounts = await accountService.importFromJson(trimmedInput)
        await Promise.allSettled(
        importedAccounts.filter((account) => !account.pending_oauth).map((account) => refreshQuota(account.id, antigravityRuntimeTarget)),
        )
        await fetchAccounts()
        await assignAccountsToAddTargetGroup(importedAccounts)
        setAddStatus('success')
        setAddMessage(t('accounts.token.importSuccess', { count: importedAccounts.length }))
        if (importedAccounts.length > 0) {
          window.setTimeout(() => {
            setShowAddModal(false)
            resetAddModalState()
          }, 1200)
        }
      } catch (error) {
        setAddStatus('error')
        setAddMessage(t('messages.importFailed', { error: String(error) }))
      } finally {
        setImporting(false)
      }
      return
    }

    const tokens = extractRefreshTokens(tokenInput)
    if (tokens.length === 0) {
      setAddStatus('error')
      setAddMessage(t('accounts.token.invalid'))
      return
    }

    setImporting(true)
    setAddStatus('loading')
    try {
      let success = 0
      let fail = 0
      const importedAccounts: Account[] = []

      for (let i = 0; i < tokens.length; i += 1) {
        setAddMessage(
          t('accounts.token.importProgress', {
            current: i + 1,
            total: tokens.length
          })
        )
        try {
          const account = await accountService.addAccountWithToken(tokens[i])
          importedAccounts.push(account)
          success += 1
        } catch (e) {
          console.error('Token 导入失败:', e)
          fail += 1
        }
        await new Promise((resolve) => setTimeout(resolve, 120))
      }

      if (importedAccounts.length > 0) {
        await Promise.allSettled(
          importedAccounts.filter((acc) => !acc.pending_oauth).map((acc) => refreshQuota(acc.id, antigravityRuntimeTarget))
        )
        await fetchAccounts()
        await assignAccountsToAddTargetGroup(importedAccounts)
      }

      if (success === tokens.length) {
        setAddStatus('success')
        setAddMessage(t('accounts.token.importSuccess', { count: success }))
        setTimeout(() => {
          setShowAddModal(false)
          resetAddModalState()
        }, 1200)
      } else if (success > 0) {
        setAddStatus('success')
        setAddMessage(t('accounts.token.importPartial', { success, fail }))
      } else {
        setAddStatus('error')
        setAddMessage(t('accounts.token.importFailed'))
      }
    } catch (error) {
      setAddStatus('error')
      setAddMessage(t('messages.importFailed', { error: String(error) }))
    } finally {
      setImporting(false)
    }
  }

  const handleCopyOauthUrl = async () => {
    if (!oauthUrl) return
    try {
      await navigator.clipboard.writeText(oauthUrl)
      setOauthUrlCopied(true)
      window.setTimeout(() => setOauthUrlCopied(false), 1200)
    } catch (e) {
      console.error('复制失败:', e)
    }
  }

  const handleSubmitOauthCallbackUrl = async () => {
    const callbackUrl = oauthCallbackInput.trim()
    if (!callbackUrl) return

    setOauthCallbackSubmitting(true)
    setOauthCallbackError(null)
    try {
      await accountService.submitOAuthCallbackUrl(callbackUrl)
    } catch (e) {
      setOauthCallbackError(String(e).replace(/^Error:\s*/, ''))
      setOauthCallbackSubmitting(false)
    }
  }

  const handleExport = async () => {
    const visibleIdSet = new Set(filteredAccounts.map((account) => account.id))
    const selectedVisibleIds = Array.from(selected).filter((id) => visibleIdSet.has(id))
    const ids = selectedVisibleIds.length > 0 ? selectedVisibleIds : filteredAccounts.map((account) => account.id)
    if (ids.length === 0) return
    exportAccountIdsRef.current = ids
    includeExportSensitiveNotesRef.current = false
    setIncludeExportSensitiveNotes(false)
    await exportModal.startExport(ids)
  }

  const exportSelectionCount = filteredAccounts.reduce(
    (count, account) => count + (selected.has(account.id) ? 1 : 0),
    0,
  )

  const toggleSelect = (id: string) => {
    const next = new Set(selected)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    setSelected(next)
  }

  const toggleSelectAll = () => {
    if (paginatedIds.length === 0) return
    setSelected((prev) => {
      const next = new Set(prev)
      const pageFullySelected = paginatedIds.every((id) => next.has(id))
      if (pageFullySelected) {
        paginatedIds.forEach((id) => next.delete(id))
      } else {
        paginatedIds.forEach((id) => next.add(id))
      }
      return next
    })
  }

  // 从当前分组中移除选中账号
  const handleRemoveFromGroup = async () => {
    if (!grouping.activeGroupId || selected.size === 0) return
    await grouping.handleRemoveFromGroup(Array.from(selected))
  }

  // 渲染分组文件夹卡片

  const toggleTagFilterValue = (tag: string) => {
    setTagFilter((prev) => {
      if (prev.includes(tag)) return prev.filter((item) => item !== tag);
      return [...prev, tag];
    });
  };

  const clearTagFilter = () => {
    setTagFilter([]);
  };

  const requestDeleteTag = (tag: string) => {
    const normalized = normalizeAccountTag(tag)
    if (!normalized) return
    const count = accounts.filter((account) =>
      (account.tags || []).some((item) => normalizeAccountTag(item) === normalized)
    ).length
    setTagDeleteConfirmError(null)
    setTagDeleteConfirm({ tag: normalized, count })
  }

  const confirmDeleteTag = async () => {
    if (!tagDeleteConfirm || deletingTag) return
    setDeletingTag(true)
    setTagDeleteConfirmError(null)
    const target = tagDeleteConfirm.tag
    const affected = accounts.filter((account) =>
      (account.tags || []).some((item) => normalizeAccountTag(item) === target)
    )

    try {
      const results = await Promise.allSettled(
        affected.map((account) => {
          const nextTags = (account.tags || []).filter(
            (item) => normalizeAccountTag(item) !== target
          )
          return accountService.updateAccountTags(account.id, nextTags)
        })
      )

      const firstRejected = results.find(
        (result): result is PromiseRejectedResult => result.status === 'rejected'
      )
      if (firstRejected) {
        setTagDeleteConfirmError(
          t('messages.actionFailed', { action: t('common.delete'), error: String(firstRejected.reason) })
        )
        return
      }

      setTagFilter((prev) => prev.filter((item) => normalizeAccountTag(item) !== target))
      await fetchAccounts()
      setTagDeleteConfirm(null)
      setTagDeleteConfirmError(null)
    } finally {
      setDeletingTag(false)
    }
  }

  const openTagModal = (accountId: string) => {
    setShowTagModal(accountId);
  };

  const { status: accountNoteReadStatus, start: loadAccountNote, reset: resetAccountNoteRead, retry: retryAccountNoteRead } = useAccountFormLoad()
  const openAccountNoteModal = useCallback((snapshot: Account) => {
    setOauthAccountNoteMode(false)
    setEditingAccountNoteId(snapshot.id)
    setEditingAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
    setAccountNoteSecretVisible(true)
    setAccountNotePasswordVisible(true)
    setAccountNoteCopiedKey(null)
    setAccountNoteFieldError(null)
    setAccountNoteMfaPickerOpen(false)
    setSavedMfaRecords(loadSavedMfaRecords())
    setAccountNoteError(null)
    resetAccountNoteMailPreview()
    const account = useAccountStore.getState().accounts.find(item => item.id === snapshot.id) ?? snapshot
    if (account.token.access_token || account.token.refresh_token) {
      resetAccountNoteRead()
      setEditingAccountNoteForm(buildAntigravityAccountNoteForm(account))
      return
    }
    loadAccountNote(async () => {
      const fetched = (await accountService.listAccounts()).find(item => item.id === snapshot.id)
      const latest = useAccountStore.getState().accounts.find(item => item.id === snapshot.id)
      if (!latest) throw new Error(t('common.failed'))
      if (latest.token.access_token || latest.token.refresh_token) return latest
      if (!fetched) throw new Error(t('common.failed'))
      return fetched
    }, live => {
      setEditingAccountNoteForm(buildAntigravityAccountNoteForm(live))
      void fetchAccountNoteMailPreviewForUrl(live.mail_url ?? '')
    }, error => setAccountNoteError(error ? t('messages.actionFailed', {
      action: t('accounts.accountNote.short'), error: String(error),
    }) : null))
  }, [fetchAccountNoteMailPreviewForUrl, loadAccountNote, resetAccountNoteMailPreview, resetAccountNoteRead, setAccountNoteError, t])

  const openOAuthAccountNoteModal = useCallback(() => {
    resetAccountNoteRead()
    setOauthAccountNoteMode(true)
    setEditingAccountNoteId(null)
    setEditingAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
    setAccountNoteSecretVisible(true)
    setAccountNotePasswordVisible(true)
    setAccountNoteCopiedKey(null)
    setAccountNoteFieldError(null)
    setAccountNoteMfaPickerOpen(false)
    setSavedMfaRecords(loadSavedMfaRecords())
    setAccountNoteError(null)
    resetAccountNoteMailPreview()
  }, [resetAccountNoteMailPreview, resetAccountNoteRead, setAccountNoteError])

  useEffect(() => {
    if (editingAccountNoteId && editingAccountNoteAccount?.mail_url?.trim()) {
      void fetchAccountNoteMailPreviewForUrl(editingAccountNoteAccount.mail_url)
    }
  }, [editingAccountNoteAccount, editingAccountNoteId, fetchAccountNoteMailPreviewForUrl])

  useEffect(() => {
    if (oauthAccountNoteMode && oauthAccountNoteForm.mailUrl.trim()) {
      void fetchAccountNoteMailPreviewForUrl(oauthAccountNoteForm.mailUrl)
    }
  }, [fetchAccountNoteMailPreviewForUrl, oauthAccountNoteForm.mailUrl, oauthAccountNoteMode])

  const rememberActiveAccountNoteMfaQuery = useRememberMfaQuery({
    enabled: Boolean(editingAccountNoteId || oauthAccountNoteMode),
    secret: activeAccountNoteForm.twoFactorSecret,
    accountName: activeAccountNoteEmail,
    remark: activeAccountNoteForm.note,
  })

  const closeAccountNoteModal = useCallback(() => {
    if (savingAccountNote) return
    resetAccountNoteRead()
    rememberActiveAccountNoteMfaQuery()
    setEditingAccountNoteId(null)
    setOauthAccountNoteMode(false)
    setEditingAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
    setAccountNoteCopiedKey(null)
    setAccountNoteFieldError(null)
    setAccountNoteMfaPickerOpen(false)
    setAccountNoteError(null)
    resetAccountNoteMailPreview()
  }, [rememberActiveAccountNoteMfaQuery, resetAccountNoteMailPreview, resetAccountNoteRead, savingAccountNote, setAccountNoteError])

  const updateEditingAccountNoteForm = useCallback(
    (update: Partial<AntigravityAccountNoteFormState>) => {
      if (oauthAccountNoteMode) {
        setOauthAccountNoteForm((previous) => ({ ...previous, ...update }))
      } else {
        setEditingAccountNoteForm((previous) => ({ ...previous, ...update }))
      }
      if (Object.prototype.hasOwnProperty.call(update, 'twoFactorSecret')) {
        setAccountNoteFieldError(null)
      }
      if (Object.prototype.hasOwnProperty.call(update, 'mailUrl')) {
        setAccountNoteMailPreview(null)
        setAccountNoteMailPreviewError(null)
      }
      setAccountNoteError(null)
    },
    [oauthAccountNoteMode, setAccountNoteError],
  )

  const copyAccountNoteValue = useCallback(async (key: string, value: string) => {
    const text = value.trim()
    if (!text) return
    await navigator.clipboard.writeText(text)
    setAccountNoteCopiedKey(key)
    window.setTimeout(() => setAccountNoteCopiedKey((current) => (current === key ? null : current)), 1200)
  }, [])

  const handleSaveAccountNote = useCallback(async () => {
    if ((!editingAccountNoteId && !oauthAccountNoteMode) || savingAccountNote || accountNoteReadStatus !== 'ready') return
    setSavingAccountNote(true)
    setAccountNoteError(null)
    setAccountNoteFieldError(null)
    try {
      const rawTwoFactorSecret = activeAccountNoteForm.twoFactorSecret.trim()
      const parsedTwoFactorSecret = rawTwoFactorSecret
        ? parseMfaCredentialInput(rawTwoFactorSecret)
        : null
      if (rawTwoFactorSecret && !parsedTwoFactorSecret) {
        setAccountNoteFieldError(
          t('accounts.accountNote.twoFactorSecretInvalid', '2FA 秘钥格式无效，请输入 Base32 secret 或 otpauth:// 链接'),
        )
        return
      }
      const normalizedTwoFactorSecret = parsedTwoFactorSecret?.secret ?? rawTwoFactorSecret
      const noteUpdate = {
        note: activeAccountNoteForm.note,
        twoFactorSecret: normalizedTwoFactorSecret,
        accountPassword: activeAccountNoteForm.accountPassword,
        phoneNumber: activeAccountNoteForm.phoneNumber,
        mailUrl: activeAccountNoteForm.mailUrl,
      }
      if (oauthAccountNoteMode) {
        setOauthAccountNoteForm({ ...activeAccountNoteForm, twoFactorSecret: normalizedTwoFactorSecret })
      } else if (editingAccountNoteId) {
        await updateAccountNotes(editingAccountNoteId, noteUpdate)
      }
      if (normalizedTwoFactorSecret) {
        rememberActiveAccountNoteMfaQuery()
        void upsertSavedMfaRecord({
          secret: normalizedTwoFactorSecret,
          accountName: editingAccountNoteAccount?.email ?? parsedTwoFactorSecret?.accountName ?? null,
          remark: activeAccountNoteForm.note,
        }).then(setSavedMfaRecords)
      }
      setMessage({ text: t('accounts.accountNote.saved', '账号备注已保存') })
      setEditingAccountNoteId(null)
      setOauthAccountNoteMode(false)
      setEditingAccountNoteForm(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM)
    } catch (error) {
      setAccountNoteError(
        t('accounts.accountNote.saveFailed', {
          error: String(error).replace(/^Error:\s*/, ''),
          defaultValue: '保存账号备注失败：{{error}}',
        })
      )
    } finally {
      setSavingAccountNote(false)
    }
  }, [
    accountNoteReadStatus,
    activeAccountNoteForm,
    editingAccountNoteId,
    editingAccountNoteAccount,
    oauthAccountNoteMode,
    rememberActiveAccountNoteMfaQuery,
    savingAccountNote,
    setAccountNoteError,
    t,
    updateAccountNotes,
  ])

  const accountNoteOtpToken = useMemo(() => {
    const secret = activeAccountNoteForm.twoFactorSecret.trim()
    return secret ? getMfaOtpToken(secret) : ''
  }, [activeAccountNoteForm.twoFactorSecret, mfaTimeRemaining])

  const renderAccountNoteChip = useCallback((account: Account) => {
    const hasNote = hasAntigravityAccountNoteDetails(account)
    return (
      <button
        type="button"
        className={`codex-account-note-chip ${hasNote ? 'has-note' : 'empty-note'}`}
        onClick={() => openAccountNoteModal(account)}
        title={hasNote
          ? getAntigravityAccountNoteTitle(account, t('accounts.accountNote.short', '账号备注'))
          : t('accounts.accountNote.emptyTitle', '填写账号备注')}
      >
        <FileText size={12} />
        <span>{hasNote ? t('accounts.accountNote.short', '账号备注') : t('accounts.accountNote.addShort', '加备注')}</span>
      </button>
    )
  }, [openAccountNoteModal, t])

  useEscClose((Boolean(editingAccountNoteId) || oauthAccountNoteMode) && !savingAccountNote, closeAccountNoteModal)

  const handleSaveTags = async (tags: string[], notes?: string) => {
    if (!showTagModal) return;
    const scrollY = window.scrollY
    const accountId = showTagModal
    await accountService.updateAccountNotes(accountId, notes ?? '')
    await updateAccountTags(accountId, tags);
    setShowTagModal(null);
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        window.scrollTo({ top: scrollY, behavior: 'auto' })
      })
    })
  };

  const formatDate = (timestamp: number) => {
    // 用系统真实时区偏移把 UTC 时间戳平移到本地墙上时间，再以 UTC 渲染，
    // 绕开 WebView 默认/ICU 时区库回退 UTC 的问题（#时区）。
    const offsetMin = getLocalOffsetMinutes()
    const d = new Date(timestamp * 1000 + offsetMin * 60000)
    return (
      d.toLocaleDateString(locale, {
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
        timeZone: 'UTC'
      }) +
      ' ' +
      d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit', timeZone: 'UTC' })
    )
  }

  const normalizeWarningMessage = (raw: string) =>
    raw.replace(/^Error:\s*/i, '').trim()

  const extractQuotaErrorMessage = (raw: string) => {
    const trimmed = raw.trim()
    if (!trimmed) return raw
    try {
      const parsed = JSON.parse(trimmed)
      if (parsed?.error?.message) {
        return String(parsed.error.message)
      }
    } catch (_) {
      // Keep raw message if it is not JSON.
    }
    return raw
  }

  const renderErrorMessage = (raw: string) => {
    const message = extractQuotaErrorMessage(raw)
    const parts = message.split(/(https?:\/\/[^\s]+)/g)
    const linkRegex = /(https?:\/\/[^\s]+)/
    return parts.map((part, index) => {
      if (linkRegex.test(part)) {
        return (
          <a key={`link-${index}`} href={part} target="_blank" rel="noreferrer">
            {part}
          </a>
        )
      }
      return <span key={`text-${index}`}>{part}</span>
    })
  }

  const isAuthFailure = (message: string) => {
    const lower = message.toLowerCase()
    return (
      lower.includes('invalid_grant') ||
      lower.includes('unauthorized') ||
      lower.includes('unauthenticated') ||
      lower.includes('invalid authentication') ||
      lower.includes('401')
    )
  }

  const parseRefreshDetail = (
    detail: string
  ): { email: string; reason: string } | null => {
    const match = detail.match(/^Account\s+(.+?):\s+(.+)$/)
    if (!match) return null
    const email = match[1].trim()
    let reason = match[2].trim()
    reason = reason.replace(/^Fetch quota failed\s*-\s*/i, '')
    reason = reason.replace(/^Save quota failed\s*-\s*/i, '')
    return { email, reason }
  }

  const buildWarningMapFromDetails = (details: string[]) => {
    const next: Record<string, { kind: 'auth' | 'error'; message: string }> = {}
    details.forEach((detail) => {
      const parsed = parseRefreshDetail(detail)
      if (!parsed) return
      const reason = normalizeWarningMessage(parsed.reason)
      next[parsed.email] = {
        kind: isAuthFailure(reason) ? 'auth' : 'error',
        message: reason
      }
    })
    return next
  }

  useEffect(() => {
    if (Object.keys(refreshWarnings).length === 0) return
    const existing = new Set(accounts.map((acc) => acc.email))
    setRefreshWarnings((prev) => {
      let changed = false
      const next: Record<string, { kind: 'auth' | 'error'; message: string }> =
        {}
      Object.entries(prev).forEach(([email, warning]) => {
        if (existing.has(email)) {
          next[email] = warning
        } else {
          changed = true
        }
      })
      return changed ? next : prev
    })
  }, [accounts, refreshWarnings])

  const resolveGroupLabel = (groupKey: string) =>
    groupKey === untaggedKey ? t('accounts.untagged', '未分组') : groupKey

  const renderCustomQuotaSection = (account: Account, isList: boolean = false) => (
    <AntigravityQuotaSection
      items={getQuotaDisplayItems(account)}
      modelItems={isList ? getAntigravityModelQuotaDisplayItems(account) : undefined}
      isList={isList}
      isNeedsReauth={isAccountNeedsReauth(account, verificationStatusMap)}
      windowCost={showAccountWindowCosts ? (item) => accountWindowCost(account.id, item) : undefined}
      t={t}
    />
  );

  const renderAccountTags = (account: Account) => {
    const tags = (account.tags ?? []).map((tag) => tag.trim()).filter(Boolean)
    if (tags.length === 0) return null
    const visible = tags.slice(0, 2)
    const remaining = tags.slice(2)
    return (
      <>
        {visible.map((tag, index) => (
          <span key={`${tag}-${index}`} className="tag-pill" title={tag}>{tag}</span>
        ))}
        {remaining.length > 0 && (
          <span className="tag-pill more" title={remaining.join(', ')}>+{remaining.length}</span>
        )}
      </>
    )
  }

  const renderGridCards = (items: Account[], groupKey?: string) =>
    items.map((account) => {
      const isCurrent = overviewCurrentAccountId === account.id
      const tierBadge = getAntigravityTierBadge(account.quota)
      const accountTags = renderAccountTags(account)
      const availableCreditsDisplay = getAvailableAICreditsDisplay(account)
      const isDisabled = account.disabled
      const isForbidden = Boolean(account.quota?.is_forbidden)
      const isSelected = selected.has(account.id)
      const quotaError = account.quota_error
      const hasValidModels = Boolean(account.quota?.models && account.quota.models.length > 0)
      const isSpuriousSubscriptionError =
        hasValidModels &&
        (quotaError?.reason === 'SUBSCRIPTION_REQUIRED' ||
          Boolean(quotaError?.message?.includes('valid license')))
      const hasQuotaError = Boolean(quotaError?.message) && !isSpuriousSubscriptionError
      const warning = refreshWarnings[account.email]
      const warningLabel =
        warning?.kind === 'auth'
          ? t('accounts.status.authInvalid')
          : t('accounts.status.refreshFailed')
      const warningTitle = warning?.message || ''
      const forbiddenTitle = t('accounts.status.forbidden_tooltip')
      const disabledTitle = isDisabled
        ? `${t('accounts.status.disabled')}${account.disabled_reason ? `: ${account.disabled_reason}` : ''}`
        : ''
      const rawVerificationReason = account.disabled_reason || verificationStatusMap[account.id]
      const verificationReason =
        rawVerificationReason === 'subscription_required' && hasValidModels
          ? undefined
          : rawVerificationReason
      const hasVerificationIssue = verificationReason === 'verification_required' || verificationReason === 'tos_violation'

      const hasModels = account.quota?.models && account.quota.models.length > 0
      if (!hasModels) {
        console.log('[AccountsPage] 账号无配额数据:', {
          email: account.email,
          isCurrent,
          hasQuota: !!account.quota,
          quotaModelCount: account.quota?.models?.length ?? 0
        })
      }

      return (
        <div
          key={groupKey ? `${groupKey}-${account.id}` : account.id}
          className={`account-card ${isCurrent ? 'current' : ''} ${isDisabled ? 'disabled' : ''} ${isSelected ? 'selected' : ''}`}
        >
          <div className="card-top">
            <div className="card-select">
              <input
                type="checkbox"
                checked={isSelected}
                onChange={() => toggleSelect(account.id)}
              />
            </div>
            <span className="account-email" title={maskAccountText(account.email)}>
              {maskAccountText(account.email)}
            </span>
            {isCurrent && !desktopMain && (
              <span className="current-tag">
                {t('accounts.status.current')}
              </span>
            )}
            {warning && (
              <span className="status-pill warning" title={warningTitle}>
                <CircleAlert size={12} />
                {warningLabel}
              </span>
            )}
            {isDisabled && !isAccountNeedsReauth(account, verificationStatusMap) && (
              <span className="status-pill disabled" title={disabledTitle}>
                <CircleAlert size={12} />
                {t('accounts.status.disabled')}
              </span>
            )}
            {isForbidden && (
              <span className="status-pill forbidden" title={forbiddenTitle}>
                <Lock size={12} />
                {t('accounts.status.forbidden')}
              </span>
            )}
            <span className={`tier-badge ${tierBadge.className}`} title={tierBadge.rawTier || tierBadge.label}>
              {tierBadge.label}
            </span>
            <AntigravityGcpTosBadge account={account} />
            {isPendingAntigravityAccount(account) && (
              <span className="status-pill warning">{t('codex.pendingAuth.badge', '待授权')}</span>
            )}
            {(() => {
              const vBadge = getVerificationBadge(account)
              return vBadge ? (
                <span className={`verification-status-pill ${vBadge.className}`} title={vBadge.label}>
                  {vBadge.label}
                </span>
              ) : null
            })()}
          </div>

          <div className="account-sub-line antigravity-account-meta-inline">
            {renderDesktopUsage(account.id)}
            {renderAccountNoteChip(account)}
            {isPendingAntigravityAccount(account) && (
              <button type="button" className="btn btn-sm btn-outline" onClick={() => openPendingOAuthAccount(account)}>
                {t('codex.pendingAuth.authorizeAction', '授权添加')}
              </button>
            )}
            {!isPendingAntigravityAccount(account) && isAccountNeedsReauth(account, verificationStatusMap) && (() => {
              const validationUrl = resolveValidationUrl(account)
              const isCopied = copiedValidationUrlAccountId === account.id
              return (
                <div style={{ display: 'inline-flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
                  <button
                    type="button"
                    className="btn btn-sm btn-outline validation-warning-btn"
                    style={{
                      color: 'var(--color-warning, #f59e0b)',
                      borderColor: 'var(--color-warning, #f59e0b)',
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 4,
                    }}
                    onClick={async () => {
                      if (validationUrl) {
                        try {
                          await openUrl(validationUrl)
                        } catch {
                          window.open(validationUrl, '_blank', 'noopener,noreferrer')
                        }
                      } else {
                        setShowVerificationErrorModal(account.id)
                      }
                    }}
                    title={validationUrl || t('modals.errors.viewVerificationDetail')}
                  >
                    <ExternalLink size={12} />
                    <span>{t('accounts.actions.openValidationUrl', '网页验证')}</span>
                  </button>
                  {validationUrl && (
                    <button
                      type="button"
                      className="btn btn-sm btn-outline copy-validation-btn"
                      style={{
                        color: isCopied ? 'var(--color-success, #10b981)' : 'var(--color-warning, #f59e0b)',
                        borderColor: isCopied ? 'var(--color-success, #10b981)' : 'var(--color-warning, #f59e0b)',
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 4,
                      }}
                      onClick={() => handleCopyValidationUrl(account.id, validationUrl)}
                      title={t('accounts.actions.copyValidationUrlTooltip', '复制网页验证地址')}
                    >
                      {isCopied ? <Check size={12} /> : <Copy size={12} />}
                      <span>
                        {isCopied
                          ? t('common.copied', '已复制')
                          : t('accounts.actions.copyValidationUrl', '复制验证链接')}
                      </span>
                    </button>
                  )}
                </div>
              )
            })()}
          </div>

          {account.notes && (
            <div className="card-notes">
              <span className="notes-text" title={account.notes}>{account.notes}</span>
            </div>
          )}

          <div className="card-quota-grid antigravity-card-quota">
            {isForbidden ? (
              <div className="quota-forbidden" title={forbiddenTitle}>
                <Lock size={14} />
                <span>{t('accounts.status.forbidden_msg')}</span>
              </div>
            ) : (
              <>
                {hasQuotaError && !isAccountNeedsReauth(account, verificationStatusMap) && (
                  <div className="quota-empty" title={quotaError?.message}>
                    {t('common.shared.quota.queryFailed', '配额查询失败')}
                  </div>
                )}
                {renderCustomQuotaSection(account, false)}
              </>
            )}
            {availableCreditsDisplay !== '' && <div className="quota-credits-field">
              <span className="quota-credits-label">
                {t('common.shared.credits.availableAiCredits', 'Available AI Credits')}: {availableCreditsDisplay}
              </span>
            </div>}
          </div>

          {accountTags && <div className="card-tags">{accountTags}</div>}
          <div className="card-footer antigravity-card-footer">
            <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} refreshAt={account.quota?.last_updated} createdAt={account.created_at} formatDate={formatDate} />
            <div className="card-actions">
              <AntigravityAccountProxyButton account={account} onOpen={setProxyDialogAccountId} />
              {isPendingAntigravityAccount(account) && (
                <button
                  type="button"
                  className="card-action-btn pending-auth-action"
                  onClick={() => openPendingOAuthAccount(account)}
                  title={t('common.shared.addModal.oauth', 'OAuth 授权')}
                >
                  <Globe size={14} />
                </button>
              )}
              {(hasQuotaError || hasVerificationIssue || isAccountNeedsReauth(account, verificationStatusMap)) && (
                <button
                  className="card-action-btn is-danger"
                  onClick={() =>
                    (hasVerificationIssue || isAccountNeedsReauth(account, verificationStatusMap))
                      ? setShowVerificationErrorModal(account.id)
                      : setShowErrorModal(account.id)
                  }
                  title={t('accounts.actions.viewError')}
                >
                  <AlertTriangle size={14} />
                </button>
              )}
              <button
                className="card-action-btn"
                onClick={() => setShowQuotaModal(account.id)}
                title={t('accounts.actions.viewDetails')}
              >
                <CircleAlert size={14} />
              </button>
              <button
                className="card-action-btn"
                onClick={() => openTagModal(account.id)}
                title={t('accounts.editTags', '编辑标签')}
              >
                <Tag size={14} />
              </button>
              <button
                type="button"
                className={`card-action-btn ${hasAntigravityAccountNoteDetails(account) ? 'active' : ''}`}
                onClick={() => isPendingAntigravityAccount(account) ? openPendingOAuthAccount(account) : openAccountNoteModal(account)}
                title={hasAntigravityAccountNoteDetails(account) ? t('accounts.accountNote.short', '账号备注') : t('accounts.accountNote.emptyTitle', '填写账号备注')}
                aria-label={t('accounts.accountNote.title', '账号备注')}
              >
                <FileText size={14} />
              </button>
              <button
                className={`card-action-btn ${!isCurrent ? 'success' : ''}`}
                onClick={() => handleSwitch(account.id)}
                disabled={!!switching}
                title={
                  isCurrent
                    ? t('accounts.actions.switch')
                    : t('accounts.actions.switchTo')
                }
              >
                {switching === account.id ? (
                  <RefreshCw size={14} className="loading-spinner" />
                ) : (
                  <Play size={14} />
                )}
              </button>
              <button
                className={`card-action-btn${refreshResult[account.id] === 'success' ? ' is-success' : refreshResult[account.id] === 'error' ? ' is-danger' : ''}`}
                onClick={() => handleRefresh(account.id)}
                disabled={refreshing.has(account.id)}
                title={t('accounts.refreshQuota')}
              >
                {refreshing.has(account.id) ? (
                  <RotateCw size={14} className="loading-spinner" />
                ) : refreshResult[account.id] === 'success' ? (
                  <Check size={16} className="text-success" />
                ) : refreshResult[account.id] === 'error' ? (
                  <X size={16} className="text-danger" />
                ) : (
                  <RotateCw size={14} />
                )}
              </button>
              <button
                className="card-action-btn export-btn"
                onClick={() => handleExportSingle(account)}
                title={t('accounts.export')}
              >
                <Upload size={14} />
              </button>
              <button
                className="card-action-btn danger"
                onClick={() => handleDelete(account.id)}
                title={t('common.recycleBin.move')}
              >
                <Trash2 size={14} />
              </button>
            </div>
          </div>
        </div>
      )
    })

  // 渲染文件夹卡片（已改为顶部 Tab，不再嵌入 accounts-grid）
  const renderInlineFolderCards = () => null

  // 渲染卡片视图
  const renderGridView = () => {
    return (
      <div className="grid-view-container">
        {!groupByTag ? (
          <div className="accounts-grid">
            {renderInlineFolderCards()}
            {renderGridCards(paginatedAccounts)}
          </div>
        ) : (
          <div className="tag-group-list">
            {paginatedGroupedAccounts.map(({ groupKey, items, totalCount }) => (
              <div key={groupKey} className="tag-group-section">
                <div className="tag-group-header">
                  <span className="tag-group-title">
                    {resolveGroupLabel(groupKey)}
                  </span>
                  <span className="tag-group-count">{totalCount}</span>
                </div>
                <div className="tag-group-grid accounts-grid">
                  {renderGridCards(items, groupKey)}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    )
  }

  const handleExportSingle = async (account: Account) => {
    const baseName = account.email.includes('@')
      ? account.email.slice(0, account.email.indexOf('@'))
      : account.email
    exportAccountIdsRef.current = [account.id]
    includeExportSensitiveNotesRef.current = false
    setIncludeExportSensitiveNotes(false)
    await exportModal.startExport([account.id], baseName)
  }

  // 渲染紧凑视图 - 只显示邮箱和配额百分比
	  const renderCompactView = () => {
    // 获取排序后的分组
    const orderedGroups = getOrderedDisplayGroups()
    // 过滤隐藏的分组用于显示配额
    const visibleGroups = orderedGroups.filter((g) => !hiddenGroups.has(g.id))

    // 构建分组配置用于计算综合配额
    const groupSettings: GroupSettings = {
      groupMappings: {},
      groupNames: {},
      groupOrder: orderedGroups.map((g) => g.id),
      updatedAt: 0,
      updatedBy: 'desktop'
    }
    for (const group of orderedGroups) {
      groupSettings.groupNames[group.id] = group.name
      for (const modelId of group.models) {
        groupSettings.groupMappings[modelId] = group.id
      }
    }

    const renderCompactCards = (items: Account[]) =>
      items.map((account) => {
        const isCurrent = overviewCurrentAccountId === account.id
        const tierBadge = getAntigravityTierBadge(account.quota)
        const credits = getAvailableAICreditsDisplay(account)
        const creditsText = credits === '' ? '' : `${t('common.shared.credits.availableAiCredits')}: ${credits}`
        const quotas = getAccountQuotas(account)
        const overallQuota = calculateOverallQuota(quotas)
        const isSelected = selected.has(account.id)
        const isDisabled = account.disabled
        const isForbidden = Boolean(account.quota?.is_forbidden)
        const warning = refreshWarnings[account.email]
        const warningLabel =
          warning?.kind === 'auth'
            ? t('accounts.status.authInvalid')
            : t('accounts.status.refreshFailed')
        const warningTitle = warning?.message || ''
        const forbiddenTitle = t('accounts.status.forbidden_tooltip')
        const disabledTitle = isDisabled
          ? `${t('accounts.status.disabled')}${account.disabled_reason ? `: ${account.disabled_reason}` : ''}`
          : ''
        const statusHints = []
        if (warning) statusHints.push(warningTitle || warningLabel)
        if (isDisabled) statusHints.push(disabledTitle || t('accounts.status.disabled'))
        if (isForbidden) statusHints.push(forbiddenTitle)
        const statusTitle = statusHints.join(' / ')

        // 获取可见分组的配额（按排序后的顺序，排除隐藏的和无配额数据的）
        const groupQuotas = visibleGroups
          .map((group) => {
            const colorIdx = getGroupColorIndex(
              group.id,
              orderedGroups.findIndex((g) => g.id === group.id) % 8
            )
            const percentage = calculateGroupQuota(
              group.id,
              quotas,
              groupSettings
            )
            return {
              id: group.id,
              name: group.name,
              percentage,
              color: colorOptions[colorIdx]?.color || colorOptions[0].color
            }
          })
          .filter((gq) => gq.percentage !== null) as Array<{
            id: string
            name: string
            percentage: number
            color: string
          }>

        const isSwitching = switching === account.id

        return (
          <div
            key={account.id}
            className={`${styles.card} ${styles.antigravityCard} ${isCurrent ? styles.cardCurrent : ''} ${isSelected ? styles.cardSelected : ''} ${isSwitching ? styles.cardSwitching : ''}`}
            onClick={() => {
              if (!switching) toggleSelect(account.id)
            }}
            title={maskAccountText(account.email)}
            style={{ pointerEvents: switching ? 'none' : undefined }}
          >
            <input
              type="checkbox"
              checked={isSelected}
              onChange={(e) => {
                e.stopPropagation()
                toggleSelect(account.id)
              }}
              onClick={(e) => e.stopPropagation()}
            />
            <span
              className={`${styles.email} ${tierBadge.tier === 'PRO' || tierBadge.tier === 'ULTRA' ? styles.emailGradient : ''}`}
            >
              {(warning || isDisabled || isForbidden) && (
                <span className={styles.statusIcon} title={statusTitle}>
                  !
                </span>
              )}
              <span className={styles.emailText}>
                {maskAccountText(account.email)}
              </span>
            </span>
            <span className={`tier-badge ${tierBadge.className}`} title={tierBadge.rawTier || tierBadge.label}>
              {tierBadge.label}
            </span>
            <div className={styles.quotas}>
              {groupQuotas.length > 0 ? (
                groupQuotas.map((gq) => (
                  <span
                    key={gq.id}
                    className={`${styles.quota} ${gq.percentage >= 50 ? styles.quotaHigh : gq.percentage >= 20 ? styles.quotaMedium : styles.quotaLow}`}
                    title={gq.name}
                  >
                    <span
                      className={styles.dot}
                      style={{ background: gq.color }}
                    />
                    <span className={styles.quotaGroupName}>{gq.name}</span>
                    {gq.percentage}%
                  </span>
                ))
              ) : (
                <span
                  className={`${styles.quota} ${overallQuota >= 50 ? styles.quotaHigh : overallQuota >= 20 ? styles.quotaMedium : styles.quotaLow}`}
                >
                  {overallQuota}%
                </span>
              )}
            </div>
            <button
              type="button"
              className={`${styles.noteBtn} ${hasAntigravityAccountNoteDetails(account) ? styles.noteBtnActive : ''}`}
              onClick={(event) => {
                event.stopPropagation()
                openAccountNoteModal(account)
              }}
              title={hasAntigravityAccountNoteDetails(account) ? t('accounts.accountNote.short', '账号备注') : t('accounts.accountNote.emptyTitle', '填写账号备注')}
              aria-label={t('accounts.accountNote.title', '账号备注')}
            >
              <FileText size={12} />
              <span>{hasAntigravityAccountNoteDetails(account) ? t('accounts.accountNote.short', '账号备注') : t('accounts.accountNote.addShort', '加备注')}</span>
            </button>
            <button
              type="button"
              className={styles.switchBtn}
              onClick={(e) => {
                e.stopPropagation()
                handleSwitch(account.id)
              }}
              disabled={isSwitching}
              title={
                isCurrent
                  ? t('accounts.actions.switch')
                  : t('accounts.actions.switchTo')
              }
              aria-label={
                isCurrent
                  ? t('accounts.actions.switch')
                  : t('accounts.actions.switchTo')
              }
            >
              <Play size={12} />
            </button>
            <div className={styles.antigravityAccountMeta}>
              {renderDesktopUsage(account.id)}
              {showAccountWindowCosts && getQuotaDisplayItems(account).filter(isAntigravityAccountCostWindow).map((item) => {
                const amount = accountWindowCost(account.id, item)
                return amount === undefined ? null : (
                  <span key={item.key} className={styles.quota}>
                    <span className={styles.quotaGroupName}>{item.label}</span>
                    <QuotaWindowCost amount={amount} t={t} />
                  </span>
                )
              })}
              {creditsText && <span className={styles.antigravityCredits} title={creditsText}>{creditsText}</span>}
              <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} refreshAt={account.quota?.last_updated} createdAt={account.created_at} formatDate={formatDate} />
            </div>
          </div>
        )
      })

	    return (
	      <>
	        <div className={styles.container}>
          {/* 图例 - 支持拖拽排序、颜色选择、显示/隐藏 */}
          {orderedGroups.length > 0 && (
            <div
              className={styles.legend}
              onMouseUp={handleDragEnd}
              onMouseLeave={handleDragEnd}
            >
              {orderedGroups.map((group, index) => {
                const colorIdx = getGroupColorIndex(group.id, index % 8)
                const isHidden = hiddenGroups.has(group.id)
                const isPickerOpen = showColorPicker === group.id

                return (
                  <span
                    key={group.id}
                    className={`${styles.legendItem} ${draggedGroupId === group.id ? styles.legendItemDragging : ''} ${draggedGroupId && draggedGroupId !== group.id ? styles.legendItemDropTarget : ''} ${isHidden ? styles.legendItemHidden : ''}`}
                    onMouseEnter={() => handleDragMove(group.id)}
                  >
                    {/* 拖拽手柄 - 只有这里触发拖拽 */}
                    <GripVertical
                      size={12}
                      className={styles.gripIcon}
                      onMouseDown={(e) => handleDragStart(e, group.id)}
                    />

                    {/* 颜色点 - 点击打开颜色选择器 */}
                    <span
                      className={styles.legendDotWrapper}
                      onClick={(e) => openColorPicker(e, group.id, isPickerOpen)}
                    >
                      <span
                        className={styles.legendDot}
                        style={{
                          background:
                            colorOptions[colorIdx]?.color || colorOptions[0].color
                        }}
                      />
                    </span>

                    <span className={styles.legendName}>{group.name}</span>

                    {/* 显示/隐藏切换 */}
                    <button
                      className={styles.visibilityBtn}
                      onClick={(e) => {
                        e.stopPropagation()
                        toggleGroupVisibility(group.id)
                      }}
                      title={
                        isHidden
                          ? t('accounts.compact.show', '显示')
                          : t('accounts.compact.hide', '隐藏')
                      }
                    >
                      {isHidden ? <EyeOff size={12} /> : <Eye size={12} />}
                    </button>
                  </span>
                )
              })}
            </div>
          )}

	          {/* 账号列表 */}
	          {groupByTag ? (
	            <div className="tag-group-list">
	              {paginatedGroupedAccounts.map(({ groupKey, items, totalCount }) => (
                <div key={groupKey} className="tag-group-section">
                  <div className="tag-group-header">
                    <span className="tag-group-title">
                      {resolveGroupLabel(groupKey)}
                    </span>
                    <span className="tag-group-count">
                      {totalCount}
                    </span>
                  </div>
                  <div className={`tag-group-grid ${styles.grid}`}>
                    {renderCompactCards(items)}
                  </div>
                </div>
              ))}
            </div>
	          ) : (
	            <>
	              {hasVisibleAccountGroups && (
	                <div className="accounts-grid">{renderInlineFolderCards()}</div>
	              )}
	              <div className={styles.grid}>{renderCompactCards(paginatedAccounts)}</div>
	            </>
	          )}
	        </div>

        {/* Color Picker Portal - rendered to body */}
        {showColorPicker &&
          colorPickerPos &&
          createPortal(
            <div
              ref={colorPickerRef}
              className={styles.colorPickerPortal}
              style={{
                position: 'fixed',
                top: colorPickerPos.top,
                left: colorPickerPos.left,
                transform: 'translateX(-50%)',
                zIndex: 9999
              }}
              onClick={(e) => e.stopPropagation()}
            >
              {colorOptions.map((opt) => {
                const groupId = showColorPicker
                const currentColorIdx = getGroupColorIndex(
                  groupId,
                  orderedGroups.findIndex((g) => g.id === groupId) % 8
                )
                return (
                  <span
                    key={opt.index}
                    className={`${styles.colorOption} ${currentColorIdx === opt.index ? styles.colorOptionActive : ''}`}
                    style={{ background: opt.color }}
                    onClick={() => setGroupColor(groupId, opt.index)}
                    title={opt.name}
                  />
                )
              })}
            </div>,
            document.body
          )}
      </>
    )
  }

  const renderListRows = (items: Account[], groupKey?: string) =>
    items.map((account) => {
      const isCurrent = overviewCurrentAccountId === account.id
      const tierBadge = getAntigravityTierBadge(account.quota)
      const accountTags = renderAccountTags(account)
      const accountNote = account.notes?.trim()
      const availableCreditsDisplay = getAvailableAICreditsDisplay(account)
      const isForbidden = Boolean(account.quota?.is_forbidden)
      const quotaError = account.quota_error
      const hasValidModels = Boolean(account.quota?.models && account.quota.models.length > 0)
      const isSpuriousSubscriptionError =
        hasValidModels &&
        (quotaError?.reason === 'SUBSCRIPTION_REQUIRED' ||
          Boolean(quotaError?.message?.includes('valid license')))
      const hasQuotaError = Boolean(quotaError?.message) && !isSpuriousSubscriptionError
      const warning = refreshWarnings[account.email]
      const warningLabel =
        warning?.kind === 'auth'
          ? t('accounts.status.authInvalid')
          : t('accounts.status.refreshFailed')
      const warningTitle = warning?.message || ''
      const forbiddenTitle = t('accounts.status.forbidden_tooltip')
      const disabledTitle = account.disabled
        ? `${t('accounts.status.disabled')}${account.disabled_reason ? `: ${account.disabled_reason}` : ''}`
        : ''
      const rawVerificationReason = account.disabled_reason || verificationStatusMap[account.id]
      const verificationReason =
        rawVerificationReason === 'subscription_required' && hasValidModels
          ? undefined
          : rawVerificationReason
      const hasVerificationIssue = verificationReason === 'verification_required' || verificationReason === 'tos_violation'

      return (
        <tr
          key={groupKey ? `${groupKey}-${account.id}` : account.id}
          className={isCurrent ? 'current' : ''}
        >
          <td>
            <input
              type="checkbox"
              checked={selected.has(account.id)}
              onChange={() => toggleSelect(account.id)}
            />
          </td>
          <td>
            <div className="account-cell">
              <div className="account-main-line">
                <span className="account-email-text" title={maskAccountText(account.email)}>
                  {maskAccountText(account.email)}
                </span>
                {isCurrent && !desktopMain && (
                  <span className="mini-tag current">
                    {t('accounts.status.current')}
                  </span>
                )}
                {isPendingAntigravityAccount(account) && (
                  <span className="status-pill warning">{t('codex.pendingAuth.badge', '待授权')}</span>
                )}
              </div>
              <div className="account-sub-line antigravity-account-meta-inline">
                {renderDesktopUsage(account.id)}
                {renderAccountNoteChip(account)}
                {isPendingAntigravityAccount(account) && (
                  <button type="button" className="btn btn-sm btn-outline" onClick={() => openPendingOAuthAccount(account)}>
                    {t('codex.pendingAuth.authorizeAction', '授权添加')}
                  </button>
                )}
                {!isPendingAntigravityAccount(account) && isAccountNeedsReauth(account, verificationStatusMap) && (() => {
                  const validationUrl = resolveValidationUrl(account)
                  const isCopied = copiedValidationUrlAccountId === account.id
                  return (
                    <div style={{ display: 'inline-flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
                      <button
                        type="button"
                        className="btn btn-sm btn-outline validation-warning-btn"
                        style={{
                          color: 'var(--color-warning, #f59e0b)',
                          borderColor: 'var(--color-warning, #f59e0b)',
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 4,
                        }}
                        onClick={async () => {
                          if (validationUrl) {
                            try {
                              await openUrl(validationUrl)
                            } catch {
                              window.open(validationUrl, '_blank', 'noopener,noreferrer')
                            }
                          } else {
                            setShowVerificationErrorModal(account.id)
                          }
                        }}
                        title={validationUrl || t('modals.errors.viewVerificationDetail')}
                      >
                        <ExternalLink size={12} />
                        <span>{t('accounts.actions.openValidationUrl', '网页验证')}</span>
                      </button>
                      {validationUrl && (
                        <button
                          type="button"
                          className="btn btn-sm btn-outline copy-validation-btn"
                          style={{
                            color: isCopied ? 'var(--color-success, #10b981)' : 'var(--color-warning, #f59e0b)',
                            borderColor: isCopied ? 'var(--color-success, #10b981)' : 'var(--color-warning, #f59e0b)',
                            display: 'inline-flex',
                            alignItems: 'center',
                            gap: 4,
                          }}
                          onClick={() => handleCopyValidationUrl(account.id, validationUrl)}
                          title={t('accounts.actions.copyValidationUrlTooltip', '复制网页验证地址')}
                        >
                          {isCopied ? <Check size={12} /> : <Copy size={12} />}
                          <span>
                            {isCopied
                              ? t('common.copied', '已复制')
                              : t('accounts.actions.copyValidationUrl', '复制验证链接')}
                          </span>
                        </button>
                      )}
                    </div>
                  )
                })()}
              </div>
              {(accountTags || accountNote) && (
                <div className="antigravity-account-list-metadata">
                  {accountTags}
                  {accountNote && (
                    <span className="antigravity-account-list-note" title={accountNote}>{accountNote}</span>
                  )}
                </div>
              )}
              <div className="account-sub-line">
                <span className={`tier-badge ${tierBadge.className}`} title={tierBadge.rawTier || tierBadge.label}>
                  {tierBadge.label}
                </span>
                <AntigravityGcpTosBadge account={account} />
                <AntigravityAccountProxyButton account={account} onOpen={setProxyDialogAccountId} />
                {(() => {
                  const vBadge = getVerificationBadge(account)
                  return vBadge ? (
                    <span className={`verification-status-pill ${vBadge.className}`} title={vBadge.label}>
                      {vBadge.label}
                    </span>
                  ) : null
                })()}
                {warning && (
                  <span className="status-pill warning" title={warningTitle}>
                    <CircleAlert size={12} />
                    {warningLabel}
                  </span>
                )}
                {account.disabled && !isAccountNeedsReauth(account, verificationStatusMap) && (
                  <span className="status-pill disabled" title={disabledTitle}>
                    <CircleAlert size={12} />
                    {t('accounts.status.disabled')}
                  </span>
                )}
                {isForbidden && (
                  <span className="status-pill forbidden" title={forbiddenTitle}>
                    <Lock size={12} />
                    {t('accounts.status.forbidden')}
                  </span>
                )}
              </div>
            </div>
          </td>
          <td>
            <div className="quota-grid">
              {isForbidden ? (
                <div className="quota-forbidden" title={forbiddenTitle}>
                  <Lock size={14} />
                  <span>{t('accounts.status.forbidden_msg')}</span>
                </div>
              ) : (
                <>
                  {hasQuotaError && !isAccountNeedsReauth(account, verificationStatusMap) && (
                    <div className="quota-empty" title={quotaError?.message}>
                      {t('common.shared.quota.queryFailed', '配额查询失败')}
                    </div>
                  )}
                  {renderCustomQuotaSection(account, true)}
                </>
              )}
              {availableCreditsDisplay !== '' && <div className="quota-credits-field">
                <span className="quota-credits-label">
                  {t('common.shared.credits.availableAiCredits', 'Available AI Credits')}: {availableCreditsDisplay}
                </span>
              </div>}
            </div>
          </td>
          <td>
            {account.last_switched_at != null && account.last_switched_at > 0
              ? formatDate(account.last_switched_at)
              : t('common.none')}
          </td>
          <td className="sticky-action-cell table-action-cell">
            <div className="action-buttons">
              {isPendingAntigravityAccount(account) && (
                <button type="button" className="action-btn" onClick={() => openPendingOAuthAccount(account)} title={t('common.shared.addModal.oauth', 'OAuth 授权')}>
                  <Globe size={16} />
                </button>
              )}
              {(hasQuotaError || hasVerificationIssue || isAccountNeedsReauth(account, verificationStatusMap)) && (
                <button
                  className="action-btn is-danger"
                  onClick={() =>
                    (hasVerificationIssue || isAccountNeedsReauth(account, verificationStatusMap))
                      ? setShowVerificationErrorModal(account.id)
                      : setShowErrorModal(account.id)
                  }
                  title={t('accounts.actions.viewError')}
                >
                  <AlertTriangle size={16} />
                </button>
              )}
              <button
                className="action-btn"
                onClick={() => setShowQuotaModal(account.id)}
                title={t('accounts.actions.viewDetails')}
              >
                <CircleAlert size={16} />
              </button>
              <button
                className="action-btn"
                onClick={() => openTagModal(account.id)}
                title={t('accounts.editTags', '编辑标签')}
              >
                <Tag size={16} />
              </button>
              <button
                type="button"
                className={`action-btn ${hasAntigravityAccountNoteDetails(account) ? 'active' : ''}`}
                onClick={() => isPendingAntigravityAccount(account) ? openPendingOAuthAccount(account) : openAccountNoteModal(account)}
                title={hasAntigravityAccountNoteDetails(account) ? t('accounts.accountNote.short', '账号备注') : t('accounts.accountNote.emptyTitle', '填写账号备注')}
                aria-label={t('accounts.accountNote.title', '账号备注')}
              >
                <FileText size={16} />
              </button>
              <button
                className={`action-btn ${!isCurrent ? 'success' : ''}`}
                onClick={() => handleSwitch(account.id)}
                disabled={!!switching}
                title={
                  isCurrent
                    ? t('accounts.actions.switch')
                    : t('accounts.actions.switchTo')
                }
              >
                {switching === account.id ? (
                  <div className="loading-spinner" style={{ width: 14, height: 14 }} />
                ) : (
                  <Play size={16} />
                )}
              </button>
              <button
                className={`action-btn${refreshResult[account.id] === 'success' ? ' is-success' : refreshResult[account.id] === 'error' ? ' is-danger' : ''}`}
                onClick={() => handleRefresh(account.id)}
                disabled={refreshing.has(account.id)}
                title={t('accounts.refreshQuota')}
              >
                {refreshing.has(account.id) ? (
                  <RotateCw size={16} className="loading-spinner" />
                ) : refreshResult[account.id] === 'success' ? (
                  <Check size={18} className="text-success" />
                ) : refreshResult[account.id] === 'error' ? (
                  <X size={18} className="text-danger" />
                ) : (
                  <RotateCw size={16} />
                )}
              </button>
              <button
                className="action-btn"
                onClick={() => handleExportSingle(account)}
                title={t('accounts.export')}
              >
                <Upload size={16} />
              </button>
              <button
                className="action-btn danger"
                onClick={() => handleDelete(account.id)}
                title={t('common.recycleBin.move')}
              >
                <Trash2 size={16} />
              </button>
            </div>
          </td>
        </tr>
      )
    })

  // 渲染列表视图
  const renderListView = () => (
    <div className={`account-table-container${groupByTag ? ' grouped' : ''}`}>
      <table className="account-table">
        <thead>
          <tr>
            <th style={{ width: 40 }}>
              <input
                type="checkbox"
                checked={allPaginatedSelected}
                onChange={toggleSelectAll}
              />
            </th>
            <th style={{ width: 220 }}>{t('accounts.columns.email')}</th>
            <th>{t('accounts.columns.quota')}</th>
            <th>{t('accounts.lastSwitchTime')}</th>
            <th className="sticky-action-header table-action-header">
              {t('accounts.columns.actions')}
            </th>
          </tr>
        </thead>
        <tbody>
          {groupByTag
            ? paginatedGroupedAccounts.map(({ groupKey, items, totalCount }) => (
              <Fragment key={groupKey}>
                <tr className="tag-group-row">
                  <td colSpan={5}>
                    <div className="tag-group-header">
                      <span className="tag-group-title">
                        {resolveGroupLabel(groupKey)}
                      </span>
                      <span className="tag-group-count">{totalCount}</span>
                    </div>
                  </td>
                </tr>
                {renderListRows(items, groupKey)}
              </Fragment>
            ))
            : renderListRows(paginatedAccounts)}
        </tbody>
      </table>
    </div>
  )

  return {
    launchAccount: accounts.find((account) => account.id === launchAccountId),
    closeLaunchDialog: () => setLaunchAccountId(null),
    confirmLaunchSwitch,
    grouping,
    accountGroups: grouping.groups,
    accountNoteCopiedKey,
    accountNoteError,
    accountNoteErrorScrollKey,
    accountNoteReadStatus,
    accountNoteFieldError,
    accountNoteMailPreview,
    accountNoteMailPreviewError,
    accountNoteMailPreviewLoading,
    accountNoteMfaPickerOpen,
    accountNoteOtpToken,
    accountNotePasswordVisible,
    accountNoteSecretVisible,
    accounts,
    showDesktopUsage,
    desktopUsage,
    desktopUsageFailed,
    activeAccountNoteEmail,
    activeAccountNoteForm,
    activeGroup: grouping.activeGroup,
    activeGroupId: grouping.activeGroupId,
    addMessage,
    addStatus,
    addTab,
    addTargetGroup,
    allPaginatedSelected,
    ANTIGRAVITY_ACCOUNT_NOTE_MAX_LENGTH,
    ANTIGRAVITY_TOKEN_BATCH_EXAMPLE,
    ANTIGRAVITY_TOKEN_SINGLE_EXAMPLE,
    antigravityRuntimeTarget,
    antigravitySeamlessSwitchUnlocked,
    availableTags,
    clearFilterTypes,
    clearTagFilter,
    closeAccountNoteModal,
    closeAddModal,
    confirmClearSwitchHistory,
    confirmDelete,
    confirmDeleteTag,
    copiedValidationUrlAccountId,
    copyAccountNoteValue,
    currentAccount,
    customSortAccounts,
    customSortDropTargetId,
    deleteConfirm,
    deleteConfirmError,
    deleteConfirmErrorScrollKey,
    deleting,
    deletingTag,
    displayGroups,
    draggedCustomSortAccountId,
    editingAccountNoteAccount,
    editingAccountNoteId,
    retryAccountNoteRead,
    exportAccountIdsRef,
    exporting,
    exportModal,
    exportSelectionCount,
    exportSensitiveRefreshSeqRef,
    fetchAccountNoteMailPreviewForUrl,
    fileCorruptedError,
    filteredAccounts,
    filterTypes,
    formatAntigravityMailPreviewTime,
    formatDate,
    formatMfaRecordOption,
    formatSwitchHistoryAutoReason,
    formatSwitchHistoryOrigin,
    formatSwitchHistoryStage,
    formatSwitchHistoryTrigger,
    getQuotaDisplayItems,
    getVerificationBadge,
    groupByTag,
    handleBatchDelete,
    handleClearSwitchHistory,
    handleCopyOauthUrl,
    handleCopyValidationUrl,
    handleCustomSortDragMove,
    handleCustomSortDragStart,
    handleExport,
    handleImportFromExtension,
    handleImportFromFiles,
    handleImportFromLocal,
    handleImportFromTools,
    handleOAuthComplete,
    handleOAuthStart,
    handlePendingOAuthComplete,
    handlePendingOAuthStart,
    handleRefresh,
    handleRefreshAll,
    handleRemoveFromGroup,
    handleSaveAccountNote,
    handleSavePendingOAuthAccount,
    handleSaveTags,
    handleSortByChange,
    handleSubmitOauthCallbackUrl,
    handleTokenImport,
    handleViewModeChange,
    handleWakeupSelected,
    hasAntigravityAccountNoteFormDetails,
    hasVisibleAccountGroups,
    importing,
    includeExportSensitiveNotes,
    includeExportSensitiveNotesRef,
    isCustomSortActive,
    loading,
    locale,
    maskAccountText,
    message,
    mfaTimeRemaining,
    moveCustomSortAccount,
    oauthAccountNoteForm,
    oauthAccountNoteMode,
    oauthCallbackError,
    oauthCallbackInput,
    oauthCallbackSubmitting,
    oauthUrl,
    oauthUrlCopied,
    onNavigate,
    openAddModal,
    openOAuthAccountNoteModal,
    openPendingOAuthAccount,
    openSwitchHistoryModal,
    paginatedIds,
    pagination,
    pendingOAuthAccount,
    pendingOAuthEmailError,
    pendingOAuthEmailInput,
    privacyModeEnabled,
    refreshing,
    refreshingAll,
    reloadAccountGroups: grouping.reloadGroups,
    renderCompactView,
    renderErrorMessage,
    renderGridView,
    renderListView,
    requestDeleteTag,
    resetAddModalState,
    resetCustomSortOrder,
    resolveValidationUrl,
    savedMfaRecords,
    savingAccountNote,
    savingPendingOAuthAccount,
    searchQuery,
    selected,
    setAccountNoteMfaPickerOpen,
    setAccountNotePasswordVisible,
    setAccountNoteSecretVisible,
    setActiveGroupId: grouping.setActiveGroupId,
    setAddTab,
    setDeleteConfirm,
    setDeleteConfirmError,
    setFileCorruptedError,
    setGroupByTag,
    setIncludeExportSensitiveNotes,
    setMessage,
    setOauthCallbackInput,
    setPendingOAuthEmailError,
    setPendingOAuthEmailInput,
    setSavedMfaRecords,
    setSearchQuery,
    setSelected,
    setShowAccountGroupModal: grouping.setShowManageModal,
    setShowAddToGroupModal: grouping.setShowAddToGroupModal,
    setShowCustomSortModal,
    setShowErrorModal,
    setShowQuotaModal,
    setShowSwitchHistoryModal,
    setShowTagModal,
    setShowVerificationErrorModal,
    proxyDialogAccount,
    setProxyDialogAccountId,
    setSortDirection,
    setSwitchHistoryClearConfirmOpen,
    setTagDeleteConfirm,
    setTagDeleteConfirmError,
    setTokenInput,
    showAccountGroupModal: grouping.showManageModal,
    showAddModal,
    showAddToGroupModal: grouping.showAddToGroupModal,
    showCustomSortModal,
    showErrorModal,
    showQuotaModal,
    showSwitchHistoryModal,
    showTagModal,
    showVerificationErrorModal,
    sortBy,
    sortDirection,
    stopCustomSortDragging,
    switchHistory,
    switchHistoryClearConfirmOpen,
    switchHistoryClearing,
    switchHistoryLoading,
    switchHistoryError,
    switchHistoryMigrating,
    refreshSwitchHistory,
    recycleJob,
    t,
    tagDeleteConfirm,
    tagDeleteConfirmError,
    tagDeleteConfirmErrorScrollKey,
    tagFilter,
    tierCounts,
    tierFilterOptions,
    toggleFilterTypeValue,
    togglePrivacyMode,
    toggleSelectAll,
    toggleTagFilterValue,
    tokenInput,
    updateEditingAccountNoteForm,
    verificationDetailMap,
    verificationStatusMap,
    viewMode,
    wakeupRunning,
  };
}

/** 组合业务 Controller 与独立 View，保持原组件公开调用入口不变。 */
export function AccountsPage(props: AccountsPageProps) {
  const { launchAccount, closeLaunchDialog, confirmLaunchSwitch, ...controller } = useAccountsPageController(props);
  const tier = launchAccount && getAntigravityTierBadge(launchAccount.quota);
  return <>
    <AccountsOverviewView {...controller} />
    {controller.proxyDialogAccount && <AntigravityProxyAccountDialog key={controller.proxyDialogAccount.id}
      account={controller.proxyDialogAccount}
      onClose={() => controller.setProxyDialogAccountId(null)} />}
    {launchAccount && tier && <AntigravityLaunchDialog key={launchAccount.id}
      account={{ label: controller.maskAccountText(launchAccount.email), badge: <span className={`tier-badge ${tier.className}`} title={tier.rawTier || tier.label}>{tier.label}</span> }}
      initialClient={controller.antigravityRuntimeTarget}
      primaryLabel={() => controller.t('antigravityLaunch.switchAndLaunch')}
      onClose={closeLaunchDialog}
      onLaunch={(client, options, instanceId) => confirmLaunchSwitch(client, true, options, instanceId)}
      onSwitchOnly={(client, instanceId) => confirmLaunchSwitch(client, false, undefined, instanceId)}
      onSyncStandaloneAcp={isWindowsRuntime() ? async () => {
        await accountService.syncAntigravityStandaloneAcp(launchAccount.id)
        controller.setMessage({ text: [
          controller.t('messages.switched', { email: controller.maskAccountText(launchAccount.email) }),
          controller.t('antigravityLaunch.standaloneAcpReconnect'),
        ].join(' ') })
      } : undefined}
      onPrepareCopy={() => confirmLaunchSwitch('cli', false)} />}
  </>;
}
