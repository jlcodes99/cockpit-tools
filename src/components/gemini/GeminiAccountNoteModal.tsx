import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccountFormLoad } from '../../hooks/useAccountFormLoad';
import { useAccountNoteMailPreview } from '../../hooks/useAccountNoteMailPreview';
import { useMfaCountdown } from '../../hooks/useMfaCountdown';
import { EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM, type AntigravityAccountNoteFormState } from '../../pages/antigravityAccountOverviewModel';
import { getGeminiTierBadge } from '../../presentation/geminiAccountPresentation';
import { getGeminiDesktopAccountNote } from '../../services/geminiDesktopService';
import { loadSavedMfaRecords } from '../../services/mfaRecoveryService';
import type { GeminiAccountNote, GeminiDesktopAccount } from '../../types/geminiDesktop';
import { getMfaOtpToken, parseMfaCredentialInput } from '../../utils/mfaVault';
import { AccountNoteDialog } from '../AccountNoteDialog';
import { GeminiTierBadge } from './GeminiQuotaSection';

export function GeminiAccountNoteModal({ account, maskedEmail, onSave, onClose }: {
  account: GeminiDesktopAccount;
  maskedEmail: string;
  onSave: (fields: GeminiAccountNote) => Promise<void>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { status, start, retry } = useAccountFormLoad();
  const { resetAccountNoteMailPreview, ...mail } = useAccountNoteMailPreview();
  const [form, setForm] = useState<AntigravityAccountNoteFormState>(EMPTY_ANTIGRAVITY_ACCOUNT_NOTE_FORM);
  const [auxEmail, setAuxEmail] = useState('');
  const [originalSecret, setOriginalSecret] = useState('');
  const [loaded, setLoaded] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [passwordVisible, setPasswordVisible] = useState(false);
  const [secretVisible, setSecretVisible] = useState(false);
  const [mfaPickerOpen, setMfaPickerOpen] = useState(false);
  const [savedMfaRecords, setSavedMfaRecords] = useState(loadSavedMfaRecords);
  const [copied, setCopied] = useState<string | null>(null);
  const mfaTimeRemaining = useMfaCountdown(loaded && Boolean(form.twoFactorSecret.trim()), form.twoFactorSecret);
  useEffect(() => {
    start(
      () => getGeminiDesktopAccountNote(account.id),
      (value) => {
        setForm({
          accountPassword: value.account_password ?? '',
          twoFactorSecret: value.two_factor_secret ?? '',
          phoneNumber: value.phone_number ?? '',
          mailUrl: value.mail_url ?? '',
          note: value.note ?? '',
        });
        setAuxEmail(value.aux_email ?? '');
        setOriginalSecret(value.two_factor_secret ?? '');
        setLoaded(true);
      },
      (failure) => setError(failure ? t('geminiDesktop.noteReadFailed') : null),
    );
  }, [account.id, start, t]);

  useEffect(() => {
    if (!copied) return;
    const timeout = window.setTimeout(() => setCopied(null), 1200);
    return () => window.clearTimeout(timeout);
  }, [copied]);

  function update(patch: Partial<AntigravityAccountNoteFormState>) {
    setForm((previous) => ({ ...previous, ...patch }));
    if (patch.twoFactorSecret !== undefined) setFieldError(null);
    if (patch.mailUrl !== undefined) resetAccountNoteMailPreview();
    setError(null);
  }

  async function copy(key: string, value: string) {
    const text = value.trim();
    if (!text) return;
    setError(null);
    try {
      await navigator.clipboard.writeText(text);
      setCopied(key);
    } catch {
      setError(t('common.shared.export.copyFailed'));
    }
  }

  async function save() {
    if (!loaded || status !== 'ready' || saving) return;
    setError(null);
    const secretChanged = form.twoFactorSecret !== originalSecret;
    const rawSecret = form.twoFactorSecret.trim();
    const parsedSecret = secretChanged && rawSecret ? parseMfaCredentialInput(rawSecret) : null;
    if (secretChanged && rawSecret && !parsedSecret) {
      setFieldError(t('accounts.accountNote.twoFactorSecretInvalid'));
      return;
    }
    setFieldError(null);
    setSaving(true);
    try {
      await onSave({
        account_password: form.accountPassword,
        two_factor_secret: parsedSecret?.secret ?? rawSecret,
        phone_number: form.phoneNumber,
        mail_url: form.mailUrl,
        note: form.note,
        aux_email: auxEmail,
      });
      onClose();
    } catch {
      setError(t('geminiDesktop.noteSaveFailed'));
    } finally {
      setSaving(false);
    }
  }

  return (
    <AccountNoteDialog
      activeAccountNoteEmail={account.email ?? ''}
      displayEmail={maskedEmail}
      activeAccountNoteForm={form}
      accountNoteReadStatus={loaded || status === 'failed' ? status : 'loading'}
      accountNoteError={error}
      accountNoteFieldError={fieldError}
      accountNoteCopiedKey={copied}
      accountNotePasswordVisible={passwordVisible}
      accountNoteSecretVisible={secretVisible}
      accountNoteMfaPickerOpen={mfaPickerOpen}
      accountNoteOtpToken={getMfaOtpToken(form.twoFactorSecret)}
      {...mail}
      closeAccountNoteModal={onClose}
      copyAccountNoteValue={copy}
      handleSaveAccountNote={save}
      mfaTimeRemaining={mfaTimeRemaining}
      retryAccountNoteRead={retry}
      savedMfaRecords={savedMfaRecords}
      savingAccountNote={saving}
      setAccountNoteMfaPickerOpen={setMfaPickerOpen}
      setAccountNotePasswordVisible={setPasswordVisible}
      setAccountNoteSecretVisible={setSecretVisible}
      setSavedMfaRecords={setSavedMfaRecords}
      updateEditingAccountNoteForm={update}
      auxEmail={{ value: auxEmail, onChange: setAuxEmail }}
      accountBadge={<GeminiTierBadge tier={getGeminiTierBadge(account)} workspace={account.is_workspace_user ?? account.usage?.is_workspace_user ?? false} />}
    />
  );
}
