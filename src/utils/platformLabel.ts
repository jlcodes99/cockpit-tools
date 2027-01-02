import type { TFunction } from 'i18next';
import type { PlatformId } from '../types/platform';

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
      return _t('nav.cursor', 'Grok Build');
    case 'grok':
      return 'Grok CLI';
    case 'codebuddy':
      return 'CodeBuddy';
    case 'codebuddy_cli':
      return _t('nav.codebuddyCli');
    case 'codebuddy_cn':
      return _t('nav.codebuddyCn', 'WorkBuddy Code CN');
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
      return _t('nav.workbuddy', 'WorkBuddy');
    case 'workbuddy_ai':
      return _t('nav.workbuddyAi');
    case 'minimaxcode':
      return 'MiniMax Code';
    default:
      return platformId;
  }
}
