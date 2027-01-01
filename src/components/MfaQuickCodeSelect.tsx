import { useMfaCountdown } from '../hooks/useMfaCountdown';
import { loadSavedMfaRecords, subscribeMfaVault } from '../services/mfaRecoveryService';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, Copy, Eye, EyeOff, KeyRound } from 'lucide-react';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue, PRIVACY_MODE_CHANGED_EVENT } from '../utils/privacy';
import { SingleSelectDropdown } from './SingleSelectDropdown';
import {
  getMfaOtpToken,
  splitMfaAccountName,
  toMfaSecretIdentity,
  type MfaRecord,
} from '../utils/mfaVault';

interface MfaQuickCodeSelectProps {
  className?: string;
  preferredAccount?: { name: string; secret?: string; issuers?: readonly string[] };
}

function formatMfaOption(record: MfaRecord, fallbackLabel: string): string {
  const accountName = record.accountName.trim();
  if (accountName) return accountName;
  const secret = record.secret.trim();
  if (!secret) return fallbackLabel;
  if (secret.length <= 14) return secret;
  return `${secret.slice(0, 6)}...${secret.slice(-4)}`;
}

export function MfaQuickCodeSelect({ className = '', preferredAccount }: MfaQuickCodeSelectProps) {
  const { t } = useTranslation();
  const [records, setRecords] = useState<MfaRecord[]>(() => loadSavedMfaRecords());
  const [selectedId, setSelectedId] = useState('');
  const [copied, setCopied] = useState(false);

  const [privateMode, setPrivateMode] = useState(isPrivacyModeEnabledByDefault);
  const [revealedId, setRevealedId] = useState<string | null>(null);

  useEffect(() => subscribeMfaVault(() => {
    setRecords(loadSavedMfaRecords());
    setRevealedId(null);
  }), []);

  useEffect(() => {
    const sync = (event: Event) => {
      setPrivateMode(event.type === PRIVACY_MODE_CHANGED_EVENT
        ? (event as CustomEvent<boolean>).detail
        : isPrivacyModeEnabledByDefault());
      setRevealedId(null);
    };
    window.addEventListener(PRIVACY_MODE_CHANGED_EVENT, sync);
    window.addEventListener('config-updated', sync);
    return () => {
      window.removeEventListener(PRIVACY_MODE_CHANGED_EVENT, sync);
      window.removeEventListener('config-updated', sync);
    };
  }, []);

  const preferredName = preferredAccount?.name.trim() ?? '';
  const preferredSecret = preferredAccount?.secret?.trim() ?? '';
  const preferredIssuers = preferredAccount?.issuers;
  const { options, preferredRecord } = useMemo(() => {
    if (preferredSecret) {
      const identity = toMfaSecretIdentity(preferredSecret);
      const saved = records.find(record => toMfaSecretIdentity(record.secret) === identity);
      if (saved) return { options: records, preferredRecord: saved };
      const linked = { id: 'linked-account', accountName: preferredName, secret: preferredSecret, time: 0 };
      return { options: [linked, ...records], preferredRecord: linked };
    }
    const accountName = preferredName.toLowerCase();
    const matches = preferredName ? records.filter(record => {
      const { issuer, account } = splitMfaAccountName(record.accountName);
      return account.toLowerCase() === accountName
        && (!issuer || preferredIssuers?.includes(issuer.toLowerCase()));
    }) : [];
    return { options: records, preferredRecord: matches.length === 1 ? matches[0] : undefined };
  }, [records, preferredName, preferredSecret, preferredIssuers]);
  const selectedRecord = options.find(record => record.id === selectedId)
    ?? preferredRecord
    ?? (preferredAccount ? undefined : options[0]);
  const timeRemaining = useMfaCountdown(Boolean(selectedRecord), selectedRecord?.secret);
  const token = selectedRecord ? getMfaOtpToken(selectedRecord.secret) : '';
  const isWarning = timeRemaining <= 5;

  const handleCopyCode = async () => {
    const current = selectedRecord && getMfaOtpToken(selectedRecord.secret);
    if (!current) return;
    try {
      await navigator.clipboard.writeText(current);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1200);
    } catch {}
  };

  if (options.length === 0) return null;
  const concealed = privateMode && revealedId !== selectedRecord?.id;
  const toggleLabel = t(concealed ? 'mfaQuick.show' : 'mfaQuick.hide');
  const unnamed = t('mfaQuick.unnamedSecret');

  return (
    <section className={`mfa-quick-code-select ${className}`.trim()}>
      <div className="mfa-quick-code-select__header">
        <span className="mfa-quick-code-select__title">
          <KeyRound size={14} />
          {t('mfaQuick.title', '2FA 验证码')}
        </span>
        {selectedRecord && <span className={`mfa-quick-code-select__timer ${isWarning ? 'warning' : ''}`}>
          {t('mfaQuick.refreshIn', '{{time}}s', { time: timeRemaining })}
        </span>}
      </div>
      <div className="mfa-quick-code-select__controls">
        <SingleSelectDropdown
          className="mfa-quick-select-dropdown"
          menuMaxHeight={220}
          value={selectedRecord?.id ?? ''}
          onChange={id => {
            setRevealedId(null);
            setSelectedId(id);
            setCopied(false);
          }}
          ariaLabel={t('mfaQuick.selectLabel', '选择 2FA 秘钥')}
          placeholder={t('mfaQuick.selectLabel', '选择 2FA 秘钥')}
          options={options.map((record, index) => ({
            value: record.id,
            label: privateMode
              ? maskSensitiveValue(record.accountName, record.id !== revealedId) || `${unnamed} ${index + 1}`
              : formatMfaOption(record, unnamed),
          }))}
        />
        <div className="mfa-quick-code-select__code" aria-live="polite">
          <span className={selectedRecord && !token ? 'invalid' : ''}>
            {token ? (concealed ? '••••••' : token) : selectedRecord ? t('mfaQuick.invalidCode', '无效秘钥') : '—'}
          </span>
          {privateMode && selectedRecord && (
            <button type="button" className="action-btn"
              title={toggleLabel} aria-label={toggleLabel}
              onClick={() => setRevealedId(concealed ? selectedRecord.id : null)}>
              {concealed ? <Eye size={14} /> : <EyeOff size={14} />}
            </button>
          )}
          <button
            type="button"
            className="action-btn"
            onClick={handleCopyCode}
            disabled={!token}
            title={copied ? t('mfaQuick.copied', '已复制') : t('mfaQuick.copyCode', '复制验证码')}
            aria-label={copied ? t('mfaQuick.copied', '已复制') : t('mfaQuick.copyCode', '复制验证码')}
          >
            {copied ? <Check size={14} className="is-success" /> : <Copy size={14} />}
          </button>
        </div>
      </div>
    </section>
  );
}
