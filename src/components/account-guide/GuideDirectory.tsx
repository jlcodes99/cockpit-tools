import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { ArrowRight, RotateCcw } from 'lucide-react';
import { MENU_VISIBLE_PLATFORM_IDS, PLATFORM_PAGE_MAP, type PlatformId } from '../../types/platform';
import type { Page } from '../../types/navigation';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { readProgress, requestGuide, type GuidePlatform } from './model';
import { GuideAutoSwitch } from './AccountGuide';

type Entry = { platform: GuidePlatform; label: string; page: Page; icon: PlatformId };

export function guideDirectory(t: TFunction): Entry[] {
  return MENU_VISIBLE_PLATFORM_IDS.flatMap((icon): Entry[] => {
    if (icon === 'codex_api_service') return [];
    if (icon === 'claude_manager') return [
      { platform: icon, label: t('claude.subPlatform.desktop'), page: 'claude', icon },
      { platform: 'claude_cli', label: t('claude.subPlatform.cli'), page: 'claude-cli', icon },
    ];
    return [{ platform: icon, label: getPlatformLabel(icon, t), page: PLATFORM_PAGE_MAP[icon], icon }];
  });
}

export function GuideDirectory({ onNavigate, query }: { onNavigate: (page: Page) => void; query: string }) {
  const { t } = useTranslation();
  const entries = guideDirectory(t);
  const matches = entries.filter(({ label }) => label.toLowerCase().includes(query));
  return (
    <div className="account-guide-directory">
      <div className="account-guide-intro">
        <p>{t('accountGuide.replayHint')}</p>
        <GuideAutoSwitch />
      </div>
      <div className="account-guide-list">
        {(matches.length ? matches : entries).map(({ platform, label, page, icon }) => {
          const { stage } = readProgress(platform);
          const resume = stage === 'switch' || stage === 'started';
          const repeat = stage === 'complete' || stage === 'skipped';
          const action = t(resume ? 'accountGuide.resume' : repeat ? 'accountGuide.repeat' : 'accountGuide.start');
          const status = t(`accountGuide.status.${resume ? 'started' : stage}`);
          return (
            <button type="button" key={platform} className="account-guide-entry btn btn-ghost"
              title={`${label} · ${status} · ${action}`} onClick={() => {
                requestGuide(platform);
                onNavigate(page);
              }}>
              {renderPlatformIcon(icon, 19)}
              <span className="account-guide-name">
                <strong>{label}</strong><small>{status}</small>
              </span>
              <span className="account-guide-start">{action}</span>
              {repeat ? <RotateCcw size={14} /> : <ArrowRight size={14} />}
            </button>
          );
        })}
      </div>
    </div>
  );
}
