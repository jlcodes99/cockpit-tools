import type { ReactNode } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ExternalLink, Gift } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useApiKeyFunCampaign } from '../../hooks/useApiKeyFunCampaign';
import { APIKEY_FUN_CAMPAIGN, isApiKeyFunCampaignActive } from '../../utils/apiKeyFunCampaign';
import { APIKEY_FUN_REGISTER_URL } from '../../utils/apikeyFunLinks';
import apiKeyFunIcon from '../../assets/icons/apikey-fun.png';
import './ApiKeyFunPromotionHeader.css';

function openExternal(url: string) {
  void openUrl(url).catch(() => { window.location.href = url; });
}

export function ApiKeyFunRegisterButton({ compact = false }: { compact?: boolean }) {
  const { t } = useTranslation();
  const active = useApiKeyFunCampaign();
  return (
    <button type="button" className="btn apikey-fun-register-btn"
      onClick={() => openExternal(isApiKeyFunCampaignActive() ? APIKEY_FUN_CAMPAIGN.url : APIKEY_FUN_REGISTER_URL)}>
      <ExternalLink size={15} aria-hidden="true" />
      <span>{t(active ? 'apiKeyFun.campaign.action' : compact ? 'apiKeyFun.viewNow' : 'apiKeyFun.register')}</span>
    </button>
  );
}

export function ApiKeyFunPromotionHeader({ compact, children }: { compact: boolean; children?: ReactNode }) {
  const { t } = useTranslation();
  const campaignActive = useApiKeyFunCampaign();
  const description = t('apiKeyFun.description');

  return (
    <header className={`apikey-fun-header-brand${campaignActive ? ' is-campaign' : ''}`}>
      {campaignActive && (
        <span className="apikey-fun-campaign-watermark" aria-hidden="true">{t('apiKeyFun.campaign.badge')}</span>
      )}
      <div className="apikey-fun-brand-main">
        <img src={apiKeyFunIcon} alt="" className="apikey-fun-brand-logo" />
        <div className="apikey-fun-brand-text">
          {campaignActive ? (
            <>
              <div className="apikey-fun-eyebrow-container">
                <span className="apikey-fun-eyebrow">
                  <Gift size={13} aria-hidden="true" />
                  {t('apiKeyFun.campaign.label')}
                </span>
              </div>
              <h1>APIKEY.FUN · {t('apiKeyFun.campaign.title')}</h1>
              <p>{t('apiKeyFun.campaign.promotionDescription')}</p>
              <p className="apikey-fun-campaign-details">
                <span>{t('apiKeyFun.campaign.period')}</span>
                <span>{t('apiKeyFun.campaign.terms')}</span>
              </p>
            </>
          ) : (
            <>
              <h1 title={t('apiKeyFun.title')}>{t('apiKeyFun.title')}</h1>
              <div className="apikey-fun-intro">
                <strong>{t('apiKeyFun.partner')}</strong>
                <span aria-hidden="true">·</span>
                <span className="apikey-fun-intro-copy" title={description}>
                  <span className="apikey-fun-intro-full">{description}</span>
                  <span className="apikey-fun-intro-short">{t('apiKeyFun.descriptionShort')}</span>
                </span>
              </div>
            </>
          )}
        </div>
      </div>
      <div className="apikey-fun-brand-actions">
        <ApiKeyFunRegisterButton compact={compact} />
        {children}
      </div>
    </header>
  );
}
