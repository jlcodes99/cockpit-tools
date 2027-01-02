import { CodexGroupAssignmentMode } from './CodexGroupAssignmentMode'
import { DialogSurface } from './DialogFrame';
import { ModalErrorMessage } from "./ModalErrorMessage";
import { useDialogSession } from "../hooks/useDialogSession";
import { useEffect, useMemo, useRef, useState } from 'react'
import { FolderPlus, Search, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import type { CodexAccount } from '../types/codex'
import type { CodexAccountGroup, CodexGroupAssignment } from '../services/codexAccountGroupService'
import type { UnifiedAccountPresentation } from '../presentation/platformAccountPresentation'
import { isCodexApiKeyAccount } from '../types/codex'
import { getServiceAccountDetails } from './codex/CodexServiceAccountDetails'
import './GroupAccountPickerModal.css'

interface CodexGroupAccountPickerModalProps {
  isOpen: boolean
  targetGroup: CodexAccountGroup | null
  accounts: CodexAccount[]
  accountGroups: CodexAccountGroup[]
  resolvePresentation: (account: CodexAccount) => UnifiedAccountPresentation
  poolIds: ReadonlySet<string>
  maskAccountText: (value?: string | null) => string
  onClose: () => void
  onConfirm: (payload: { accountIds: string[]; originalIds: string[]; mode: CodexGroupAssignment }) => Promise<void> | void
}

export function CodexGroupAccountPickerModal({
  isOpen,
  targetGroup,
  accounts,
  accountGroups,
  maskAccountText,
  resolvePresentation,
  poolIds,
  onClose,
  onConfirm,
}: CodexGroupAccountPickerModalProps) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const initial = useRef<string[]>([])
  const [mode, setMode] = useState<CodexGroupAssignment>('join')
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const selectAllCheckboxRef = useRef<HTMLInputElement | null>(null)

  useDialogSession(isOpen && targetGroup ? targetGroup.id : null, () => {
    setQuery('')
    initial.current = [...(targetGroup?.accountIds ?? [])]
    setMode('join')
    setSelected(new Set(initial.current))
    setError('')
  })

  const groupsByAccountId = useMemo(() => {
    const result = new Map<string, CodexAccountGroup[]>()
    for (const group of accountGroups) {
      for (const accountId of group.accountIds) {
        const list = result.get(accountId) || []
        list.push(group)
        result.set(accountId, list)
      }
    }
    return result
  }, [accountGroups])

  const rows = useMemo(() => {
    if (!isOpen || !targetGroup) return []
    return accounts.map(account => {
      const presentation = resolvePresentation(account)
      const { note, tags, windows } = getServiceAccountDetails(account, maskAccountText, t)
      const email = !isCodexApiKeyAccount(account) && account.email !== presentation.displayName
        ? maskAccountText(account.email) : ''
      const name = maskAccountText(presentation.displayName)
      const groups = (groupsByAccountId.get(account.id) ?? []).map(group => maskAccountText(group.name))
      const groupLabel = groups.length ? groups.join(' · ') : t('accounts.groups.ungrouped')
      const quota = windows.map(window => `${window.label} ${window.value}`).join(' · ')
      const tagLabel = tags?.map(tag => `#${tag}`).join(' ')
      const detail = [groupLabel, tagLabel, note?.trim()].filter(Boolean).join(' · ')
      return {
        id: account.id, presentation, name, email, quota, detail,
        search: [name, email, detail].join(' ').toLowerCase(),
      }
    }).sort((a, b) => a.name.localeCompare(b.name))
  }, [accounts, groupsByAccountId, isOpen, maskAccountText, resolvePresentation, t, targetGroup])

  const visibleAccounts = useMemo(() => {
    const term = query.trim().toLowerCase()
    return term ? rows.filter(row => row.search.includes(term)) : rows
  }, [query, rows])

  const selectedVisibleCount = useMemo(
    () =>
      visibleAccounts.reduce(
        (count, account) => count + (selected.has(account.id) ? 1 : 0),
        0,
      ),
    [selected, visibleAccounts],
  )

  const allVisibleSelected =
    visibleAccounts.length > 0 && selectedVisibleCount === visibleAccounts.length

  useEffect(() => {
    if (!selectAllCheckboxRef.current) return
    selectAllCheckboxRef.current.indeterminate =
      selectedVisibleCount > 0 && !allVisibleSelected
  }, [allVisibleSelected, selectedVisibleCount])

  const toggleSelectAllVisible = () => {
    if (saving || visibleAccounts.length === 0) return

    setError('')
    setSelected((prev) => {
      const next = new Set(prev)
      if (allVisibleSelected) {
        for (const account of visibleAccounts) {
          next.delete(account.id)
        }
      } else {
        for (const account of visibleAccounts) {
          next.add(account.id)
        }
      }
      return next
    })
  }

  const toggleSelect = (accountId: string) => {
    if (saving) return

    setError('')
    setSelected((prev) => {
      const next = new Set(prev)
      if (next.has(accountId)) {
        next.delete(accountId)
      } else {
        next.add(accountId)
      }
      return next
    })
  }

  const handleConfirm = async () => {
    if (!targetGroup || saving) return

    setSaving(true)
    setError('')
    try {
      await onConfirm({
        accountIds: Array.from(selected), originalIds: initial.current, mode,
      })
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setSaving(false)
    }
  }

  if (!isOpen || !targetGroup) return null

  return (
    <div className="modal-overlay">
      <DialogSurface onDismiss={onClose} aria-labelledby="codex-add-account-group-title" className="modal group-account-picker-modal codex-group-picker" onClick={(event) => event.stopPropagation()}>
        <div className="modal-header">
          <h2 id="codex-add-account-group-title" className="group-account-picker-title">
            <FolderPlus size={18} />
            <span>{t('accounts.groups.addAccounts')}</span>
            <span className="group-account-picker-target" title={maskAccountText(targetGroup.name)}>{maskAccountText(targetGroup.name)}</span>
          </h2>
          <button
            className="modal-close"
            onClick={onClose}
            aria-label={t('common.close')}
          >
            <X size={18} />
          </button>
        </div>

        <div className="modal-body group-account-picker-body">
          <CodexGroupAssignmentMode t={t} mode={mode} disabled={saving} additionsOnly
            change={choice => { if (choice !== 'source') { setMode(choice); setError('') } }} />
          <div className="group-account-toolbar">
            <div className="group-account-search">
              <Search size={16} className="group-account-search-icon" />
              <input
                type="text"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder={t('accounts.groups.searchMembers')}
                aria-label={t('accounts.groups.searchMembers')}
              />
            </div>
          </div>

          <div className="group-account-item group-account-item-header">
            <input
              ref={selectAllCheckboxRef}
              aria-label={t('common.selectAll')}
              type="checkbox"
              checked={allVisibleSelected}
              onChange={toggleSelectAllVisible}
              disabled={saving || visibleAccounts.length === 0}
            />
            <div className="group-account-main">
              <span className="group-account-email" style={{ fontWeight: 600, fontSize: '12px', color: 'var(--text-secondary)' }}>
                {t('common.selectAll', '全选')} ({selectedVisibleCount}/{visibleAccounts.length})
              </span>
            </div>
          </div>

          <div className="group-account-list">
            {visibleAccounts.length === 0 ? (
              <div className="group-account-empty">{t('accounts.groups.accountPickerEmpty')}</div>
            ) : (
              visibleAccounts.map(({ id, name, email, presentation, quota, detail }) => {
                const checked = selected.has(id)
                return (
                  <label key={id} className={`group-account-item${checked ? ' is-current' : ''}`}>
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={saving}
                      onChange={() => toggleSelect(id)}
                    />
                    <span className="codex-group-picker-info">
                      <span className="codex-group-picker-line">
                        <strong title={name}>{name}</strong>
                        {email && <span title={email}>{email}</span>}
                        <span
                          className={`tier-badge codex-account-plan-badge ${presentation.planClass}`}
                          title={presentation.planTitle || presentation.planLabel}
                        >{presentation.planLabel}</span>
                        {poolIds.has(id) && (
                          <span className="codex-group-picker-member" title={t('codex.card.joined')}>
                            {t('codex.card.joined')}
                          </span>
                        )}
                      </span>
                      <span className="codex-group-picker-line">
                        {quota && <span className="codex-group-picker-quota" title={quota}>{quota}</span>}
                        <span title={detail}>{detail}</span>
                      </span>
                    </span>
                  </label>
                )
              })
            )}
          </div>

          <ModalErrorMessage message={error} className="group-account-error" />
        </div>

        <div className="modal-footer group-account-picker-footer">
          <button className="btn btn-secondary" onClick={onClose} disabled={saving}>
            {t('common.cancel')}
          </button>
          <button
            className="btn btn-primary"
            onClick={handleConfirm}
            disabled={saving}
          >
            {saving ? t('common.saving') : `${t('common.save', '保存')} (${selected.size})`}
          </button>
        </div>
      </DialogSurface>
    </div>
  )
}

export default CodexGroupAccountPickerModal
