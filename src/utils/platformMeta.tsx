import { ReactNode } from 'react';
import { TFunction } from 'i18next';
import { PlatformId } from '../types/platform';
import { AntigravityIcon } from '../components/icons/AntigravityIcon';
import { AntigravityIdeIcon } from '../components/icons/AntigravityIdeIcon';
import { GeminiIcon } from '../components/icons/GeminiIcon';
import { CodexIcon } from '../components/icons/CodexIcon';
import { ClaudeIcon } from '../components/icons/ClaudeIcon';
import { WindsurfIcon } from '../components/icons/WindsurfIcon';
import { KiroIcon } from '../components/icons/KiroIcon';
import { CursorIcon } from '../components/icons/CursorIcon';
import { GrokIcon } from '../components/icons/GrokIcon';
import { CodebuddyIcon } from '../components/icons/CodebuddyIcon';
import { QoderIcon } from '../components/icons/QoderIcon';
import { CopilotIcon } from '../components/icons/CopilotIcon';
import { TraeCnIcon, TraeIcon, TraeSoloCnIcon, TraeSoloIcon } from '../components/icons/TraeIcon';
import { WorkbuddyIcon } from '../components/icons/WorkbuddyIcon';
import { MinimaxCodeIcon } from '../components/icons/MinimaxCodeIcon';
import { ZedIcon } from '../components/icons/ZedIcon';
import { ZcodeIcon } from '../components/icons/ZcodeIcon';
import { T3CodeIcon } from '../components/icons/T3CodeIcon';
import { OrcaIcon } from '../components/icons/OrcaIcon';
export function getPlatformLabel(platformId: PlatformId, _t: TFunction): string {
  switch (platformId) {
    case 'antigravity':
      return 'Antigravity';
    case 'antigravity_ide':
      return 'Antigravity IDE';
    case 'gemini_desktop':
      return _t('nav.gemini');
    case 'codex':
      return 'Codex';
    case 'codex_api_service':
      return _t('codex.apiService.navTitle', 'Codex API Service');
    case 'claude_manager':
      return 'Claude';
    case 'zed':
      return 'Zed';
    case 'github-copilot':
      return 'GitHub Copilot';
    case 'windsurf':
      return 'Devin';
    case 'kiro':
      return 'Kiro';
    case 'cursor':
      return 'Cursor';
    case 'grok':
      return 'Grok CLI';
    case 'codebuddy':
      return 'CodeBuddy';
    case 'codebuddy_cn':
      return _t('nav.codebuddyCn', 'CodeBuddy CN');
    case 'qoder_cn':
      return _t('nav.qoderCn', 'Qoder CN');
    case 'qoder':
      return _t('nav.qoder', 'Qoder');
    case 'zcode':
      return 'ZCode';
    case 't3code':
      return 'T3 Code';
    case 'orca':
      return 'Orca';
    case 'trae':
      return _t('nav.trae', 'Trae');
    case 'trae_solo':
      return _t('nav.traeSolo', 'TraeWork');
    case 'trae_cn':
      return _t('nav.traeCn', 'Trae CN');
    case 'trae_solo_cn':
      return _t('nav.traeSoloCn', 'TraeWork CN');
    case 'workbuddy':
      return 'WorkBuddy';
    case 'workbuddy_ai':
      return _t('nav.workbuddyAi');
    case 'minimaxcode':
      return 'MiniMax Code';
    default:
      return platformId;
  }
}

export function renderPlatformIcon(platformId: PlatformId, size = 20): ReactNode {
  switch (platformId) {
    case 'antigravity':
      return <AntigravityIcon style={{ width: size, height: size }} />;
    case 'antigravity_ide':
      return <AntigravityIdeIcon style={{ width: size, height: size }} />;
    case 'gemini_desktop':
      return <GeminiIcon size={size} />;
    case 'codex':
      return <CodexIcon size={size} />;
    case 'codex_api_service':
      return <CodexIcon size={size} />;
    case 'claude_manager':
      return <ClaudeIcon size={size} />;
    case 'zed':
      return <ZedIcon size={size} />;
    case 'github-copilot':
      return <CopilotIcon size={size} />;
    case 'windsurf':
      return <WindsurfIcon style={{ width: size, height: size }} />;
    case 'kiro':
      return <KiroIcon style={{ width: size, height: size }} />;
    case 'cursor':
      return <CursorIcon style={{ width: size, height: size }} />;
    case 'grok':
      return <GrokIcon style={{ width: size, height: size }} />;
    case 'codebuddy':
      return <CodebuddyIcon style={{ width: size, height: size }} />;
    case 'codebuddy_cn':
      return <CodebuddyIcon style={{ width: size, height: size }} />;
    case 'qoder_cn':
      return <QoderIcon region="cn" style={{ width: size, height: size }} />;
    case 'qoder':
      return <QoderIcon style={{ width: size, height: size }} />;
    case 'zcode':
      return <ZcodeIcon size={size} />;
    case 't3code':
      return <T3CodeIcon size={size} />;
    case 'orca':
      return <OrcaIcon size={size} />;
    case 'trae':
      return <TraeIcon style={{ width: size, height: size }} />;
    case 'trae_solo':
      return <TraeSoloIcon style={{ width: size, height: size }} />;
    case 'trae_cn':
      return <TraeCnIcon style={{ width: size, height: size }} />;
    case 'trae_solo_cn':
      return <TraeSoloCnIcon style={{ width: size, height: size }} />;
    case 'workbuddy':
    case 'workbuddy_ai':
      return <WorkbuddyIcon style={{ width: size, height: size }} />;
    case 'minimaxcode':
      return <MinimaxCodeIcon style={{ width: size, height: size }} />;
    default:
      return null;
  }
}
