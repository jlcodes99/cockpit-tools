import { memo, useState, type ReactNode } from 'react';
import Markdown from 'react-markdown';
import { useTranslation } from 'react-i18next';
import { openUrl } from '@tauri-apps/plugin-opener';

function ReleaseLink({ href, children }: { href?: string; children?: ReactNode }) {
  const [error, setError] = useState('');
  if (!href || !/^https?:\/\//i.test(href)) return <>{children}</>;

  return (
    <>
      <a
        href={href}
        title={href}
        onClick={(event) => {
          event.preventDefault();
          setError('');
          void openUrl(href).catch((reason) => setError(String(reason)));
        }}
      >
        {children}
      </a>
      {error && <span role="alert">{error}</span>}
    </>
  );
}

function ReleaseHeading({ children }: { children?: ReactNode }) {
  const { t } = useTranslation();
  switch (children) {
    case 'Highlights': case '重要更新': return <h3>{t('settings.about.releaseHistorySectionHighlights')}</h3>;
    case 'Added': case '新增': return <h3>{t('settings.about.releaseHistorySectionAdded')}</h3>;
    case 'Changed': case '变更': return <h3>{t('settings.about.releaseHistorySectionChanged')}</h3>;
    case 'Fixed': case '修复': return <h3>{t('settings.about.releaseHistorySectionFixed')}</h3>;
    case 'Removed': case '移除': return <h3>{t('settings.about.releaseHistorySectionRemoved')}</h3>;
    default: return <h3>{children}</h3>;
  }
}

export const ReleaseMarkdown = memo(function ReleaseMarkdown({ markdown }: { markdown: string }) {
  return (
    <div className="release-markdown">
      <Markdown
        skipHtml
        components={{ a: ReleaseLink, h3: ReleaseHeading, img: ({ alt }) => <>{alt}</> }}
      >
        {markdown}
      </Markdown>
    </div>
  );
});
