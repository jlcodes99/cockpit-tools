import { ArrowUpRight, FileText, Github, Heart, MessageSquare, RefreshCw, User } from 'lucide-react';
import { SettingsDesktopCliSection } from '../../components/SettingsDesktopCliSection';
import { WorkspaceMark } from '../../components/workspace/WorkspaceMark';
import type { SettingsPageViewProps } from '../SettingsPageView';
import './SettingsAboutPanel.css';

type AboutProps = Pick<SettingsPageViewProps,
  'appVersion' | 'handleAboutAvatarTap' | 'handleCheckUpdate' | 'handleOpenReleaseHistory' |
  'openLink' | 'releaseHistoryLoading' | 'showUnlockFireworks' | 't' | 'updateChecking' | 'updateCheckMessage'
>;

function InstrumentScale() {
  return (
    <svg viewBox="0 0 136 62" fill="none" stroke="currentColor" strokeLinecap="round" aria-hidden="true">
      <path d="M4 31h82m12 0h32 M72 23h28 M61 39h47 M93 15h12 M97 47h11" opacity=".32" />
      <circle cx="92" cy="31" r="2.5" stroke="var(--accent)" strokeWidth="1.6" opacity=".42" />
      <path d="M124 4q-17 26 0 54" opacity=".18" />
      <path d="M116 13l4 2m-6 6l4 1m-4 19l4-1m-2 9l4-2" opacity=".32" />
    </svg>
  );
}

export function SettingsAboutPanel({
  appVersion, handleAboutAvatarTap, handleCheckUpdate, handleOpenReleaseHistory,
  openLink, releaseHistoryLoading, showUnlockFireworks, t, updateChecking, updateCheckMessage,
}: AboutProps) {
  const links = [
    { Icon: User, label: 'jlcodes99', detail: t('settings.about.author'), href: 'https://github.com/jlcodes99' },
    { Icon: Github, label: t('settings.about.github'), detail: 'cockpit-tools', href: 'https://github.com/jlcodes99/cockpit-tools' },
    { Icon: Heart, label: t('settings.about.sponsor'), detail: t('settings.about.sponsorDesc'), href: 'https://github.com/jlcodes99/cockpit-tools/blob/main/docs/DONATE.md' },
    { Icon: MessageSquare, label: t('settings.about.feedback'), detail: t('settings.about.feedbackDesc'), href: 'https://github.com/jlcodes99/cockpit-tools/issues' },
  ];
  return (
    <div className="settings-about">
      <header className="settings-about-intro">
        <div className="settings-about-emblem" dir="ltr">
          <InstrumentScale />
          <button type="button" className={`workspace-plain-btn settings-about-mark${showUnlockFireworks ? ' unlock-fireworks-active' : ''}`}
            aria-label={t('settings.about.appName')} onClick={handleAboutAvatarTap}
            onMouseDown={event => event.preventDefault()}>
            <WorkspaceMark size={104} />
          </button>
          <InstrumentScale />
        </div>
        <h2>{t('settings.about.appName')}</h2>
        <span className="settings-about-version" dir="ltr">{appVersion}</span>
        <div className="settings-about-actions">
          <button type="button" className="btn btn-primary" data-workspace-field="settings.about.checkUpdate"
            onClick={handleCheckUpdate} disabled={updateChecking}>
            <RefreshCw size={15} className={updateChecking ? 'spin' : undefined} />
            {t(updateChecking ? 'settings.about.checking' : 'settings.about.checkUpdate')}
          </button>
          <button type="button" className="btn btn-secondary" data-workspace-field="settings.about.viewReleaseHistory"
            onClick={handleOpenReleaseHistory} disabled={releaseHistoryLoading}>
            <FileText size={15} />{t('settings.about.viewReleaseHistory')}
          </button>
        </div>
        {updateCheckMessage && (
          <div role="status" className={`settings-about-result ${updateCheckMessage.tone ?? ''}`}>{updateCheckMessage.text}</div>
        )}
      </header>
      <SettingsDesktopCliSection />
      <footer className="settings-about-links">
        {links.map(({ Icon, label, detail, href }) => (
          <button type="button" key={href} className="workspace-plain-btn settings-about-link"
            title={detail} onClick={() => openLink(href)}>
            <Icon size={16} aria-hidden />
            <span>{label}</span>
            <ArrowUpRight className="settings-about-external" size={13} aria-hidden />
          </button>
        ))}
      </footer>
    </div>
  );
}
