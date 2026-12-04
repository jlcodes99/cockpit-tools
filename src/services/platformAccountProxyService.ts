import type { ProviderProxyPlatform } from './platformAccountProxyApi';
import type { TFunction } from 'i18next';
import { presentGeminiAccount } from '../presentation/geminiAccountPresentation';
import { listGeminiDesktopAccounts } from './geminiDesktopService';
import * as presentation from '../presentation/platformAccountPresentation';
import { getTraeAccountPlatformId } from '../types/trae';
import { isInternationalMinimaxCodeAccount, isInternationalZcodeAccount } from '../utils/proxyManagementNavigation';
import { listClaudeAccounts } from './claudeService';
import { listCodebuddyAccounts } from './codebuddyService';
import { listCursorAccounts } from './cursorService';
import { listGitHubCopilotAccounts } from './githubCopilotService';
import { listGrokAccounts } from './grokService';
import { listKiroAccounts } from './kiroService';
import { listMinimaxCodeAccounts } from './minimaxCodeService';
import { listQoderAccounts } from './qoderService';
import { listTraeAccounts } from './traeService';
import { listWindsurfAccounts } from './windsurfService';
import { listAccounts as listWorkbuddyAiAccounts } from './workbuddyAiService';
import { listZcodeAccounts } from './zcodeService';
import { listZedAccounts } from './zedService';

export type { ProviderProxyPlatform } from './platformAccountProxyApi';
export type ProxyAccountRow = Pick<presentation.UnifiedAccountPresentation,
  'id' | 'displayName' | 'planLabel' | 'planTitle' | 'planClass'>;

function reader<Account>(
  list: () => Promise<Account[]>,
  present: (account: Account, t: TFunction) => ProxyAccountRow,
  eligible?: (account: Account) => boolean,
) {
  return async (t: TFunction): Promise<ProxyAccountRow[]> => {
    const accounts = await list();
    return (eligible ? accounts.filter(eligible) : accounts).map((account) => present(account, t));
  };
}

function traeReader(platform: 'trae' | 'trae_solo') {
  return reader(listTraeAccounts, presentation.buildTraeAccountPresentation,
    (account) => getTraeAccountPlatformId(account) === platform);
}

const readers: Record<ProviderProxyPlatform, (t: TFunction) => Promise<ProxyAccountRow[]>> = {
  gemini_desktop: reader(listGeminiDesktopAccounts, presentGeminiAccount),
  claude_manager: reader(listClaudeAccounts, presentation.buildClaudeAccountPresentation),
  zed: reader(listZedAccounts, presentation.buildZedAccountPresentation),
  'github-copilot': reader(listGitHubCopilotAccounts, presentation.buildGitHubCopilotAccountPresentation),
  windsurf: reader(listWindsurfAccounts, presentation.buildWindsurfAccountPresentation),
  kiro: reader(listKiroAccounts, presentation.buildKiroAccountPresentation),
  cursor: reader(listCursorAccounts, presentation.buildCursorAccountPresentation),
  grok: reader(listGrokAccounts, presentation.buildGrokAccountPresentation),
  codebuddy: reader(listCodebuddyAccounts, presentation.buildCodebuddyAccountPresentation),
  qoder: reader(listQoderAccounts, presentation.buildQoderAccountPresentation),
  zcode: reader(listZcodeAccounts, presentation.buildZcodeAccountPresentation, isInternationalZcodeAccount),
  trae: traeReader('trae'),
  trae_solo: traeReader('trae_solo'),
  workbuddy_ai: reader(listWorkbuddyAiAccounts, (account, t) => presentation.buildWorkbuddyAccountPresentation(account, t, false, true)),
  minimaxcode: reader(listMinimaxCodeAccounts, presentation.buildMiniMaxCodeAccountPresentation, isInternationalMinimaxCodeAccount),
};

export function listProviderProxyAccounts(platform: ProviderProxyPlatform, t: TFunction) {
  return readers[platform](t);
}
