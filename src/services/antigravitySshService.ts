import { invoke } from '@tauri-apps/api/core';

export interface AntigravitySshTarget {
  id: string;
  label: string;
  identity: string;
}

export type AntigravitySshSelection = Pick<AntigravitySshTarget, 'id' | 'identity'>;
export type DiscoveredAntigravitySshTarget = Omit<AntigravitySshTarget, 'identity'> & {
  identity: string | null;
};

export interface AntigravitySshSyncConfig {
  enabled: boolean;
  targets: AntigravitySshTarget[];
  revision: string;
}

export type AntigravitySshOutcome = 'verified' | 'reconnect' | 'unverified' | 'manualSignIn'
  | 'incompatible' | 'busy' | 'interrupted' | 'unavailable' | 'offline' | 'identityChanged'
  | 'cancelled' | 'failed';

export interface AntigravitySshSwitchResult {
  label: string;
  outcome: AntigravitySshOutcome;
}

export function listAntigravitySshTargets(): Promise<DiscoveredAntigravitySshTarget[]> {
  return invoke('list_antigravity_ssh_targets');
}

export function getAntigravitySshSyncConfig(): Promise<AntigravitySshSyncConfig> {
  return invoke('get_antigravity_ssh_sync_config');
}

export function saveAntigravitySshSyncConfig(
  revision: string,
  enabled: boolean,
  targets?: AntigravitySshSelection[],
): Promise<AntigravitySshSyncConfig> {
  return invoke('save_antigravity_ssh_sync_config', { revision, enabled, targets });
}
