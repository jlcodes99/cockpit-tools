import { invoke } from '@tauri-apps/api/core';
import { withProxyEnginePrerequisite } from '../utils/codexProxyEnginePrerequisite';
import type { ProviderProxyPlatform } from '../utils/proxyManagementNavigation';
import type { AntigravityProxyView } from './antigravityProxyService';
import type { ProxyCatalogSelections } from './codexProxyCatalogService';

export type { ProviderProxyPlatform } from '../utils/proxyManagementNavigation';

export function providerAccountProxyApi(platformId: ProviderProxyPlatform) {
  const platform = platformId === 'claude_manager' ? 'claude' : platformId;
  return {
    list: () => invoke<AntigravityProxyView[]>('platform_account_proxy_list', { platform }),
    get: (accountId: string) => invoke<AntigravityProxyView>('platform_account_proxy_get', { platform, accountId }),
    bind: (accountId: string, sourceId: string, itemId: string, selections: ProxyCatalogSelections, groupId?: string) =>
      withProxyEnginePrerequisite(invoke<AntigravityProxyView>('platform_account_proxy_bind', {
        platform, accountId, sourceId, itemId, selections, groupId,
      })),
    clear: (accountId: string) => invoke<AntigravityProxyView>('platform_account_proxy_clear', { platform, accountId }),
  };
}
