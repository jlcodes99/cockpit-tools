import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { X, Tag, Plus, Check } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { globalRenameTag, globalDeleteTag } from '../utils/globalTagOperations';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import { useEnterConfirm } from '../hooks/useEnterConfirm';
import { ModalErrorMessage } from './ModalErrorMessage';
import './TagEditModal.css';

interface TagEditModalProps {
  isOpen: boolean;
  initialTags: string[];
  initialNotes?: string;
  availableTags?: string[];
  resetKey?: string | null;
  onClose: () => void;
  onSave: (tags: string[], notes?: string) => void | Promise<void>;
}

const MAX_TAG_LENGTH = 20;
const MAX_NOTES_LENGTH = 200;

const normalizeTag = (value: string) => value.trim().toLowerCase();

const normalizeTagList = (tags: string[]) => {
  const seen = new Set<string>();
  const result: string[] = [];
  tags.forEach((tag) => {
    const normalized = normalizeTag(tag);
    if (!normalized) return;
    if (seen.has(normalized)) return;
    seen.add(normalized);
    result.push(normalized);
  });
  return result;
};

export const TagEditModal = ({ isOpen, initialTags, initialNotes, availableTags = [], resetKey, onClose, onSave }: TagEditModalProps) => {
  const { t } = useTranslation();
  const [tags, setTags] = useState<string[]>([]);
  const [notes, setNotes] = useState('');
  const [inputValue, setInputValue] = useState('');
  const [editingTag, setEditingTag] = useState<string | null>(null);
  const [globalName, setGlobalName] = useState('');
  const tagInput = useRef<HTMLInputElement>(null);
  const editTrigger = useRef<HTMLButtonElement | null>(null);
  const [error, setError] = useState<string>('');
  const [saving, setSaving] = useState(false);
  const [globalRenamingTag, setGlobalRenamingTag] = useState<string | null>(null);
  const [globalDeleteConfirm, setGlobalDeleteConfirm] = useState<string | null>(null);
  const [globalDeleteError, setGlobalDeleteError] = useState('');
  const dialogRef = useRef<HTMLDivElement>(null);
  const confirmRef = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const normalizedInitialTags = useMemo(() => normalizeTagList(initialTags), [initialTags]);
  const initialNotesValue = initialNotes ?? '';
  const initialTagsSignature = normalizedInitialTags.join('\u0001');
  const effectiveResetKey = resetKey ?? `${initialTagsSignature}\u0002${initialNotesValue}`;

  const cancelEdit = () => {
    if (globalRenamingTag) {
      setGlobalRenamingTag(null);
      setGlobalName('');
    } else {
      setEditingTag(null);
      setInputValue('');
    }
    setError('');
    editTrigger.current?.focus();
  };

  useEscCloseTopmost(isOpen && !globalDeleteConfirm && !saving, () => {
    if (globalRenamingTag || editingTag) cancelEdit();
    else onClose();
  }, dialogRef);
  useEscCloseTopmost(!!globalDeleteConfirm && !saving, () => {
    setGlobalDeleteConfirm(null);
    setGlobalDeleteError('');
  }, confirmRef);
  useModalFocusTrap(dialogRef, isOpen, true, !globalDeleteConfirm);
  useModalFocusTrap(confirmRef, !!globalDeleteConfirm);

  useEffect(() => {
    if (!isOpen) return;
    setEditingTag(null);
    setGlobalName('');
    setTags(normalizedInitialTags);
    setNotes(initialNotesValue);
    setInputValue('');
    setError('');
    setGlobalRenamingTag(null);
    setGlobalDeleteConfirm(null);
    setGlobalDeleteError('');
  }, [effectiveResetKey, isOpen]);

  useEffect(() => {
    if (editingTag && !globalRenamingTag) {
      tagInput.current?.focus();
      tagInput.current?.select();
    }
  }, [editingTag, globalRenamingTag]);

  const normalizedAvailableTags = useMemo(() => normalizeTagList(availableTags), [availableTags]);
  const suggestedTags = useMemo(() => {
    const base = normalizedAvailableTags.filter((tag) => !tags.includes(tag));
    const query = normalizeTag(inputValue);
    if (!query) return base;
    return base.filter((tag) => tag.includes(query));
  }, [normalizedAvailableTags, tags, inputValue]);

  const addTag = (rawValue: string, replace = editingTag) => {
    const normalized = normalizeTag(rawValue);
    if (!normalized) {
      setError(t('accounts.tagModal.error.empty', '标签不能为空'));
      return;
    }
    if (normalized.length > MAX_TAG_LENGTH) {
      setError(
        t('accounts.tagModal.error.tooLong', {
          max: MAX_TAG_LENGTH,
          defaultValue: '标签长度不能超过 {{max}} 个字符',
        })
      );
      return;
    }
    if (normalized !== replace && tags.includes(normalized)) {
      setError(t('accounts.tagModal.error.duplicate', '标签已存在'));
      return;
    }
    setTags(prev => replace
      ? prev.map(tag => tag === replace ? normalized : tag)
      : [...prev, normalized]);
    setEditingTag(null);
    setInputValue('');
    setError('');
  };

  const removeTag = (target: string) => {
    if (target === editingTag) cancelEdit();
    setTags((prev) => prev.filter((tag) => tag !== target));
    setError('');
  };

  const buildTagsForSave = () => {
    const rawInput = normalizeTag(inputValue);
    if (!rawInput) {
      return { nextTags: tags, error: '' };
    }
    if (rawInput.length > MAX_TAG_LENGTH) {
      return {
        nextTags: tags,
        error: t('accounts.tagModal.error.tooLong', {
          max: MAX_TAG_LENGTH,
          defaultValue: '标签长度不能超过 {{max}} 个字符',
        }),
      };
    }
    if (editingTag) {
      if (rawInput !== editingTag && tags.includes(rawInput)) {
        return { nextTags: tags, error: t('accounts.tagModal.error.duplicate') };
      }
      return { nextTags: tags.map(tag => tag === editingTag ? rawInput : tag), error: '' };
    }
    const exists = tags.includes(rawInput);
    const merged = exists ? tags : [...tags, rawInput];
    return { nextTags: merged, error: '' };
  };

  const handleSave = async () => {
    if (saving) return;
    setError('');
    const { nextTags, error: saveError } = buildTagsForSave();
    if (saveError) {
      setError(saveError);
      return;
    }
    setSaving(true);
    try {
      await onSave(nextTags, notes.trim());
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setSaving(false);
    }
  };

  const handleGlobalRename = async () => {
    if (saving || !globalRenamingTag) return;
    const newName = normalizeTag(globalName);
    if (!newName) {
      setError(t('accounts.tagModal.error.empty', '标签不能为空'));
      return;
    }
    if (newName.length > MAX_TAG_LENGTH) {
      setError(t('accounts.tagModal.error.tooLong', { max: MAX_TAG_LENGTH, defaultValue: `标签长度不能超过 ${MAX_TAG_LENGTH} 个字符` }));
      return;
    }
    setSaving(true);
    setError('');
    try {
      await globalRenameTag(globalRenamingTag, newName);
      // Automatically update the local view to reflect the rename
      setTags(prev => prev.map(t => t === globalRenamingTag ? newName : t));
      setGlobalName('');
      setGlobalRenamingTag(null);
      setError('');
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err) || t('common.operationFailedTitle'));
    } finally {
      setSaving(false);
    }
  };

  const requestGlobalDelete = (targetTag: string) => {
    if (saving) return;
    setGlobalDeleteError('');
    setGlobalDeleteConfirm(targetTag);
  };

  const cancelGlobalDelete = () => {
    if (saving) return;
    setGlobalDeleteConfirm(null);
    setGlobalDeleteError('');
  };

  const confirmGlobalDelete = async () => {
    if (saving || !globalDeleteConfirm) return;
    const targetTag = globalDeleteConfirm;
    setSaving(true);
    setGlobalDeleteError('');
    try {
      await globalDeleteTag(targetTag);
      setTags((prev) => prev.filter((tag) => tag !== targetTag));
      setError('');
      if (globalRenamingTag === targetTag) {
        setGlobalRenamingTag(null);
        setGlobalName('');
      }
      setGlobalDeleteConfirm(null);
    } catch (err: any) {
      setGlobalDeleteError(
        err?.message || t('accounts.tagModal.globalDeleteFailed', '全局删除失败')
      );
    } finally {
      setSaving(false);
    }
  };

  useEnterConfirm(!!globalDeleteConfirm && !saving, () => {
    void confirmGlobalDelete();
  }, { dialog: confirmRef });

  if (!isOpen) return null;

  return (
    <>
    <div className="modal-overlay" onKeyDown={(event) => event.stopPropagation()}>
      <div ref={dialogRef} className="modal tag-edit-modal" role="dialog" aria-modal="true" aria-labelledby={titleId} tabIndex={-1} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2 id={titleId} className="tag-edit-title">
            <Tag size={18} />
            {t('accounts.tagModal.title', '账户标签')}
          </h2>
          <button className="modal-close" onClick={onClose} disabled={saving} aria-label={t('common.close', '关闭')}>
            <X size={18} />
          </button>
        </div>
        <div className="modal-body tag-edit-body">
          <div className="tag-edit-hint">
            {t('accounts.tagModal.hint', {
              maxLength: MAX_TAG_LENGTH,
              defaultValue: '单个标签长度不超过 {{maxLength}} 个字符。',
            })}
          </div>
          {initialNotes !== undefined && (
            <div className="tag-notes-section">
              <div className="tag-notes-header">
                <span className="tag-notes-label">{t('accounts.tagModal.notesLabel')}</span>
                <span className="tag-notes-count">{notes.length}/{MAX_NOTES_LENGTH}</span>
              </div>
              <textarea
                aria-label={t('accounts.tagModal.notesLabel')}
                disabled={saving}
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder={t('accounts.tagModal.notesPlaceholder')}
                maxLength={MAX_NOTES_LENGTH}
              />
            </div>
          )}
          <div className="tag-list">
            {tags.length === 0 ? (
              <div className="tag-empty">{t('accounts.tagModal.empty', '暂无标签')}</div>
            ) : (
              tags.map((tag) => (
                <span key={tag} className="tag-chip">
                  <button
                    type="button"
                    className="tag-text"
                    aria-pressed={editingTag === tag}
                    disabled={saving}
                    onClick={(event) => {
                      editTrigger.current = event.currentTarget;
                      setGlobalRenamingTag(null);
                      setEditingTag(tag);
                      setInputValue(tag);
                      setError('');
                    }}
                    title={`${t('common.edit')} · ${tag}`}
                  >
                    {tag}
                  </button>
                  <button
                    type="button"
                    className="tag-remove"
                    disabled={saving}
                    onClick={() => removeTag(tag)}
                    aria-label={t('accounts.deleteTagAria', {
                      tag,
                      defaultValue: '删除标签 {{tag}}',
                    })}
                  >
                    <X size={12} />
                  </button>
                </span>
              ))
            )}
          </div>
          {normalizedAvailableTags.length > 0 && (
            <div className="tag-suggestions">
              <div className="tag-suggestions-title">{t('accounts.tagModal.suggestionsTitle', '已有标签')}</div>
              {suggestedTags.length === 0 ? (
                <div className="tag-suggestions-empty">{t('accounts.tagModal.suggestionsEmpty', '暂无可选标签')}</div>
              ) : (
                <div className="tag-suggestions-list">
                  {suggestedTags.map((tag) => (
                    <div className="tag-suggestion-wrap" key={tag}>
                      <button
                        type="button"
                        className="tag-suggestion"
                        disabled={saving}
                        onClick={() => {
                          if (globalRenamingTag) {
                            setGlobalRenamingTag(null);
                            setGlobalName('');
                          }
                          addTag(tag, null);
                        }}
                        title={t('common.add')}
                      >
                        <Tag size={12} />
                        {tag}
                      </button>
                      <button
                        type="button"
                        className="tag-suggestion-edit-btn"
                        disabled={saving}
                        onClick={(e) => {
                          e.stopPropagation();
                          editTrigger.current = e.currentTarget;
                          setGlobalRenamingTag(tag);
                          setGlobalName(tag);
                          setError('');
                        }}
                        title={t('accounts.tagModal.globalRenameHint', '全局重命名此标签')}
                        aria-label={`${t('accounts.tagModal.globalRenameHint')} · ${tag}`}
                      >
                        <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>
                      </button>
                      <button
                        type="button"
                        className="tag-suggestion-delete-btn"
                        onClick={(e) => {
                          e.stopPropagation();
                          requestGlobalDelete(tag);
                        }}
                        disabled={saving}
                        title={t('accounts.tagModal.globalDeleteHint', '全局删除此标签')}
                        aria-label={`${t('accounts.tagModal.globalDeleteHint')} · ${tag}`}
                      >
                        <X size={12} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
          {globalRenamingTag ? (
            <div className="tag-input-row">
              <div className="tag-global-rename-hint">
                {t('accounts.tagModal.renamingGlobal')} <b>{globalRenamingTag}</b>
              </div>
              <div className="tag-input-wrap">
                <input
                  type="text"
                  value={globalName}
                  aria-label={t('accounts.tagModal.renamePlaceholder')}
                  disabled={saving}
                  onChange={(e) => {
                    setGlobalName(e.target.value);
                    if (error) setError('');
                  }}
                  onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      handleGlobalRename();
                    }
                  }}
                  placeholder={t('accounts.tagModal.renamePlaceholder')}
                  autoFocus
                />
                <button
                  type="button"
                  className="btn btn-primary tag-add-btn"
                  onClick={handleGlobalRename}
                  disabled={!globalName.trim() || saving}
                >
                  {t('common.rename')}
                </button>
                <button
                  aria-label={t('common.cancel')}
                  title={t('common.cancel')}
                  type="button"
                  className="btn btn-secondary tag-add-btn"
                  onClick={cancelEdit}
                  disabled={saving}
                >
                  <X size={14} />
                </button>
              </div>
            </div>
          ) : (
            <div className="tag-input-row">
              <div className="tag-input-wrap">
                <input
                  type="text"
                  ref={tagInput}
                  aria-label={t('accounts.tagModal.inputPlaceholder')}
                  disabled={saving}
                  value={inputValue}
                  onChange={(e) => {
                    setInputValue(e.target.value);
                    if (error) setError('');
                  }}
                  onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      addTag(inputValue);
                    }
                  }}
                  placeholder={t('accounts.tagModal.inputPlaceholder')}
                />
                <button
                  type="button"
                  className="btn btn-secondary tag-add-btn"
                  onClick={() => addTag(inputValue)}
                  disabled={!inputValue.trim() || saving}
                >
                  {editingTag ? <Check size={14} /> : <Plus size={14} />}
                  {editingTag ? t('common.confirm') : t('accounts.tagModal.add')}
                </button>
                {editingTag && (
                  <button type="button" className="btn btn-secondary tag-add-btn"
                    onClick={cancelEdit} disabled={saving} aria-label={t('common.cancel')}>
                    <X size={14} />
                  </button>
                )}
              </div>
            </div>
          )}
          <ModalErrorMessage message={error} position="bottom" className="tag-edit-error" />
        </div>
        <div className="modal-footer tag-edit-footer">
          <button className="btn btn-secondary" onClick={onClose} disabled={saving}>
            {t('common.cancel', '取消')}
          </button>
          <button className="btn btn-primary" onClick={handleSave} disabled={saving}>
            {saving ? t('common.saving', '保存中...') : t('accounts.tagModal.save', '保存标签')}
          </button>
        </div>
      </div>
    </div>

    {globalDeleteConfirm && (
      <div className="modal-overlay tag-global-delete-confirm-overlay" onKeyDown={(event) => event.stopPropagation()}>
        <div
          ref={confirmRef}
          className="modal tag-global-delete-confirm-modal"
          tabIndex={-1}
          role="dialog"
          aria-modal="true"
          aria-labelledby="tag-global-delete-confirm-title"
          onClick={(e) => e.stopPropagation()}
        >
          <div className="modal-header">
            <h2 id="tag-global-delete-confirm-title">
              {t('common.confirmDeleteTag', '确认删除标签')}
            </h2>
            <button
              type="button"
              className="modal-close"
              onClick={cancelGlobalDelete}
              disabled={saving}
              aria-label={t('common.close', '关闭')}
            >
              <X size={18} />
            </button>
          </div>
          <div className="modal-body">
            <ModalErrorMessage message={globalDeleteError} className="tag-edit-error" />
            <p>
              {t('accounts.tagModal.confirmGlobalDelete', {
                targetTag: globalDeleteConfirm,
                defaultValue:
                  '确定要从所有账号中全局删除标签 "{{targetTag}}" 吗？此操作不可逆。',
              })}
            </p>
          </div>
          <div className="modal-footer">
            <button
              type="button"
              className="btn btn-secondary"
              onClick={cancelGlobalDelete}
              disabled={saving}
            >
              {t('common.cancel', '取消')}
            </button>
            <button
              type="button"
              className="btn btn-danger"
              onClick={confirmGlobalDelete}
              disabled={saving}
            >
              {saving
                ? t('common.processing', '处理中...')
                : t('common.confirm', '确认')}
            </button>
          </div>
        </div>
      </div>
    )}
    </>
  );
};

export default TagEditModal;
