import { invoke } from '@tauri-apps/api/core';

export interface AuthorizationBrowser { id: string; name: string }

export function listAuthorizationBrowsers(): Promise<AuthorizationBrowser[]> {
  return invoke('authorization_list_browsers');
}

export function validateCustomBrowser(path: string): Promise<AuthorizationBrowser> {
  return invoke('authorization_validate_browser', { path });
}

export function openAuthorizationLink(browserId: string | null, link: string): Promise<void> {
  return invoke('authorization_open_link', { browserId, link });
}

export function browserErrorKey(error: unknown): string {
  switch (String(error).replace(/^Error:\s*/, '')) {
    case 'AUTHORIZATION_BROWSER_UNAVAILABLE': return 'common.shared.authorizationBrowser.missing';
    case 'AUTHORIZATION_BROWSER_INVALID_LINK': return 'common.shared.authorizationBrowser.invalidLink';
    default: return 'common.shared.authorizationBrowser.launchFailed';
  }
}
