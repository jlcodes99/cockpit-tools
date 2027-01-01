import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import type { ClaudeDesktopLoginProgressPayload } from '../../types/claude';

function clampProgressPercent(value?: number | null): number {
  if (typeof value !== 'number' || Number.isNaN(value)) return 0;
  return Math.max(0, Math.min(100, Math.round(value)));
}

function formatProgressBytes(value?: number | null): string | null {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) return null;
  if (value >= 1024 * 1024) return `${(value / 1024 / 1024).toFixed(1)} MB`;
  if (value >= 1024) return `${Math.round(value / 1024)} KB`;
  return `${Math.round(value)} B`;
}

function getClaudeDesktopLoginProgressLabel(
  t: TFunction,
  progress?: ClaudeDesktopLoginProgressPayload | null,
): string {
  switch (progress?.phase) {
    case 'start':
      return t('claude.desktopOAuth.progress.start', '准备登录任务');
    case 'profile':
      return t('claude.desktopOAuth.progress.profile', '创建隔离 profile');
    case 'resolve-runtime':
      return t('claude.desktopOAuth.progress.resolveRuntime', '查找登录组件');
    case 'check-cache':
      return t('claude.desktopOAuth.progress.checkCache', '检查本地组件缓存');
    case 'cached':
      return t('claude.desktopOAuth.progress.cached', '使用本地组件缓存');
    case 'download-start':
      return t('claude.desktopOAuth.progress.downloadStart', '开始下载登录组件');
    case 'downloading':
      return t('claude.desktopOAuth.progress.downloading', '下载登录组件');
    case 'downloaded':
      return t('claude.desktopOAuth.progress.downloaded', '登录组件下载完成');
    case 'verify':
      return t('claude.desktopOAuth.progress.verify', '校验组件完整性');
    case 'extract':
      return t('claude.desktopOAuth.progress.extract', '解压登录组件');
    case 'runtime-ready':
      return t('claude.desktopOAuth.progress.runtimeReady', '登录组件已准备');
    case 'launch':
      return t('claude.desktopOAuth.progress.launch', '启动 Claude 登录窗口');
    case 'ready':
      return t('claude.desktopOAuth.progress.ready', '登录窗口已打开');
    default:
      return t('claude.desktopOAuth.progress.default', '准备登录组件');
  }
}

function getClaudeDesktopLoginProgressDetail(
  t: TFunction,
  progress?: ClaudeDesktopLoginProgressPayload | null,
): string {
  const downloaded = formatProgressBytes(progress?.downloadedBytes);
  const total = formatProgressBytes(progress?.totalBytes);
  if (progress?.phase === 'downloading' || progress?.phase === 'downloaded') {
    if (downloaded && total) {
      return t('claude.desktopOAuth.progress.bytesWithTotal', '已下载 {{downloaded}}，共 {{total}}', {
        downloaded,
        total,
      });
    }
    if (downloaded) {
      return t('claude.desktopOAuth.progress.bytesOnly', '已下载 {{downloaded}}', { downloaded });
    }
  }
  return t('claude.desktopOAuth.progress.hint', '首次准备完成后，后续会直接复用本地缓存。');
}

export function ClaudeDesktopLoginProgress({ progress }: { progress: ClaudeDesktopLoginProgressPayload }) {
  const { t } = useTranslation();
  const percent = clampProgressPercent(progress.percent);
  return (
    <div className="claude-desktop-login-progress" role="status" aria-live="polite">
      <div className="claude-desktop-login-progress__head">
        <strong>{getClaudeDesktopLoginProgressLabel(t, progress)}</strong>
        <span>{percent}%</span>
      </div>
      <div className="claude-desktop-login-progress__bar" aria-hidden="true">
        <span style={{ width: `${percent}%` }} />
      </div>
      <p>{getClaudeDesktopLoginProgressDetail(t, progress)}</p>
    </div>
  );
}
