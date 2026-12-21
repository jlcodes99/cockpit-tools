import type { PlatformId } from './platform';

export type RemoteUpdatePromptMode = 'normal' | 'popup';

export interface RemoteConfigAppliedRule {
  platformIds: PlatformId[];
  reason?: string | null;
}

export interface RemoteConfigState {
  relayRoutes?: import('../utils/apikeyFunLinks').RelayRoutes;
  relayMigrated?: boolean;
  version: string;
  codexOAuthAppVersion: string;
  updatedAt: number;
  currentOs: string;
  hiddenPlatformIds: PlatformId[];
  appliedRules: RemoteConfigAppliedRule[];
  refreshIntervalMs: number;
  updatePromptMode: RemoteUpdatePromptMode;
}
