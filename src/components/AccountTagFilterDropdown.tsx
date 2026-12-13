import { containsWithScrollbar } from '../utils/scrollbarContainment';
import { useEffect, useRef, useState } from 'react'
import { Tag, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useDropdownPanelPlacement } from '../hooks/useDropdownPanelPlacement'
import { useEscCloseTopmost } from '../hooks/useEscClose'
import './AccountFilterDropdown.css'

interface AccountTagFilterDropdownProps {
  availableTags: string[]
  selectedTags: string[]
  formatTag?: (tag: string) => string
  onToggleTag: (tag: string) => void
  onSelectAll?: () => void
  onClear: () => void
  onDeleteTag?: (tag: string) => void
  groupByTag?: boolean
  onToggleGroupByTag?: (enabled: boolean) => void
}

export function AccountTagFilterDropdown({
  availableTags,
  selectedTags,
  formatTag,
  onToggleTag,
  onSelectAll,
  onClear,
  onDeleteTag,
  groupByTag = false,
  onToggleGroupByTag,
}: AccountTagFilterDropdownProps) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const rootRef = useRef<HTMLDivElement | null>(null)
  const triggerRef = useRef<HTMLButtonElement | null>(null)
  useEscCloseTopmost(open, () => {
    setOpen(false)
    triggerRef.current?.focus()
  }, rootRef)
  const { panelPlacement, panelRef, scrollContainerStyle } = useDropdownPanelPlacement(
    rootRef,
    open,
    availableTags.length,
  )

  useEffect(() => {
    if (!open) return
    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null
      if (!target) return
      if (containsWithScrollbar(rootRef.current, target)) return
      setOpen(false)
    }
    // 延迟绑定，避免与打开触发器的同一次点击立刻关闭
    const timer = window.setTimeout(() => {
      document.addEventListener('mousedown', handlePointerDown)
    }, 0)
    return () => {
      window.clearTimeout(timer)
      document.removeEventListener('mousedown', handlePointerDown)
    }
  }, [open])

  const restoreFocusFrom = (button: HTMLButtonElement) => {
    if (document.activeElement === button) triggerRef.current?.focus()
  }

  return (
    <div
      className="tag-filter account-filter-surface"
      ref={rootRef}
      onBlur={(event) => {
        if (open && event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) {
          setOpen(false)
        }
      }}
    >
      <button
        ref={triggerRef}
        type="button"
        className={`tag-filter-btn ${selectedTags.length > 0 ? 'active' : ''}`}
        onClick={() => setOpen((prev) => !prev)}
        aria-label={t('accounts.filterTags', '标签筛选')}
        aria-expanded={open}
      >
        <Tag size={14} />
        {selectedTags.length > 0
          ? `${t('accounts.filterTagsCount', '标签')}(${selectedTags.length})`
          : t('accounts.filterTags', '标签筛选')}
      </button>
      {open && (
        <div
          ref={panelRef}
          className={`tag-filter-panel ${panelPlacement === 'top' ? 'open-top' : ''}`}
        >
          {availableTags.length === 0 ? (
            <div className="tag-filter-empty">
              {t('accounts.noAvailableTags', '暂无可用标签')}
            </div>
          ) : (
            <div className="tag-filter-options" style={scrollContainerStyle}>
              {availableTags.map((tag) => {
                const label = formatTag ? formatTag(tag) : tag
                return (
                  <label
                    key={tag}
                    className={`tag-filter-option ${selectedTags.includes(tag) ? 'selected' : ''}`}
                  >
                    <input
                      type="checkbox"
                      checked={selectedTags.includes(tag)}
                      onChange={() => onToggleTag(tag)}
                    />
                    <span className="tag-filter-name" title={label}>{label}</span>
                    {onDeleteTag && (
                      <button
                        type="button"
                        className="tag-filter-delete"
                        onClick={(event) => {
                          event.preventDefault()
                          event.stopPropagation()
                          onDeleteTag(tag)
                          restoreFocusFrom(event.currentTarget)
                        }}
                        aria-label={t('accounts.deleteTagAria', {
                          tag: label,
                          defaultValue: '删除标签 {{tag}}',
                        })}
                      >
                        <X size={12} />
                      </button>
                    )}
                  </label>
                )
              })}
            </div>
          )}
          {onToggleGroupByTag && (
            <>
              <div className="tag-filter-divider" />
              <label className="tag-filter-group-toggle">
                <input
                  type="checkbox"
                  checked={groupByTag}
                  onChange={(event) => onToggleGroupByTag(event.target.checked)}
                />
                <span>{t('accounts.groupByTag', '按标签分组展示')}</span>
              </label>
            </>
          )}
          {(availableTags.length > 0 || selectedTags.length > 0) && (
            <div className="tag-filter-actions">
              {availableTags.length > 0 && (
                <button
                  type="button"
                  className="tag-filter-action-btn"
                  disabled={availableTags.every((tag) => selectedTags.includes(tag))}
                  onClick={(event) => {
                    if (onSelectAll) {
                      onSelectAll()
                    } else {
                      availableTags.forEach((tag) => {
                        if (!selectedTags.includes(tag)) {
                          onToggleTag(tag)
                        }
                      })
                    }
                    restoreFocusFrom(event.currentTarget)
                  }}
                >
                  {t('common.selectAll', '全选')}
                </button>
              )}
              {selectedTags.length > 0 && (
                <button
                  type="button"
                  className="tag-filter-clear"
                  onClick={(event) => {
                    onClear()
                    restoreFocusFrom(event.currentTarget)
                  }}
                >
                  {t('accounts.clearFilter', '清空筛选')}
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  )
}
