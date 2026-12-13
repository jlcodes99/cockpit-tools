import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useModernAccounts } from '../../components/platform/AccountAppearance';
import { ACCOUNT_STYLE_KEY, saveDurableUiSetting } from '../../utils/durableUiSettings';

export function AccountAppearanceSetting() {
  const { t } = useTranslation();
  const modern = useModernAccounts();
  const id = useId();
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState(false);

  async function change(enabled: boolean) {
    setFailed(false);
    setSaving(true);
    try {
      await saveDurableUiSetting(ACCOUNT_STYLE_KEY, enabled ? '1' : '0', true);
    } catch {
      setFailed(true);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="settings-row">
      <div className="row-label">
        <label className="row-title" htmlFor={id}>{t('settings.general.modernAccounts')}</label>
        <div className="row-desc" id={id + '-hint'}>{t('settings.general.modernAccountsDesc')}</div>
        {failed && <div role="alert" className="row-desc">{t('settings.general.modernAccountsSaveFailed')}</div>}
      </div>
      <div className="row-control">
        <label className="switch">
          <input type="checkbox" id={id} aria-describedby={id + '-hint'} checked={modern}
            disabled={saving} onChange={event => void change(event.target.checked)} />
          <span className="slider" />
        </label>
      </div>
    </div>
  );
}
