import { invoke } from '@tauri-apps/api/core';
import type {
  CodexPelicanArtifact,
  CodexPelicanBatch,
  CodexPelicanRequest,
  FingerprintDataStatus,
  FingerprintMatchVerdict,
  PreparedChallenge,
} from '../types/codexPelican';

export const startPelican = (request: CodexPelicanRequest) =>
  invoke<CodexPelicanBatch>('codex_pelican_start', { request });
export const retryPelican = (
  batchId: string,
  itemId: string,
  preparedChallenges?: PreparedChallenge[],
) =>
  invoke<CodexPelicanBatch>('codex_pelican_retry', {
    batchId,
    itemId,
    ...(preparedChallenges ? { preparedChallenges } : {}),
  });
export const activePelican = () => invoke<CodexPelicanBatch | null>('codex_pelican_active');
export const getPelican = (batchId: string) => invoke<CodexPelicanBatch>('codex_pelican_get', { batchId });
export const historyPelican = (offset: number, limit = 20) =>
  invoke<{ items: CodexPelicanBatch[]; hasMore: boolean }>('codex_pelican_history', { offset, limit });
export const retentionSettingsPelican = () =>
  invoke<{ days: number }>('codex_pelican_retention_settings');
export const updateRetentionDaysPelican = (days: number) =>
  invoke<{ days: number }>('codex_pelican_update_retention_days', { days });
export const cleanupExpiredPelican = () =>
  invoke<{ deletedCount: number }>('codex_pelican_cleanup_expired');
export const clearAllPelican = () =>
  invoke<{ deletedCount: number }>('codex_pelican_clear_all');
export const cancelPelican = (batchId: string) => invoke<CodexPelicanBatch>('codex_pelican_cancel', { batchId });
export const dismissPelican = (batchId: string) => invoke<void>('codex_pelican_dismiss', { batchId });
export const artifactPelican = (batchId: string, itemId: string) =>
  invoke<CodexPelicanArtifact>('codex_pelican_artifact', { batchId, itemId });
export const previewPelican = (batchId: string, itemId: string) =>
  invoke<void>('codex_pelican_preview', { batchId, itemId });
export const deletePelican = (batchId: string) => invoke<void>('codex_pelican_delete', { batchId });

export const framePelican = (batchId: string, itemId: string) =>
  invoke<string>('codex_pelican_frame', { batchId, itemId });

export const browserPelican = (batchId: string, itemId: string) =>
  invoke<string>('codex_pelican_browser', { batchId, itemId });

export const fingerprintDataStatusPelican = (models: string[] = []) =>
  invoke<FingerprintDataStatus>('codex_pelican_fingerprint_data_status', { models });
export const fingerprintDataRefreshPelican = (force = false, models: string[] = []) =>
  invoke<FingerprintDataStatus>('codex_pelican_fingerprint_data_refresh', { force, models });
export const fingerprintPrepareChallengesPelican = (targetCount: number) =>
  invoke<PreparedChallenge[][]>('codex_pelican_fingerprint_prepare_challenges', { targetCount });
export const fingerprintStopProbePelican = (batchId: string, itemId?: string) =>
  invoke<CodexPelicanBatch>('codex_pelican_fingerprint_stop_probe', {
    batchId,
    ...(itemId ? { itemId } : {}),
  });

export type MonitorStatus = 'normal' | 'pending' | 'suspect' | 'recovered' | 'failed' | 'unscored';
export type MonitorMode = 'reasoning' | 'fingerprint' | 'both';
export type MonitorApiAction = 'paused';

export interface MonitorOptions {
  mode: MonitorMode;
  minimumConfidence: number;
  consecutive: number;
  notify: boolean;
  excludeAutoSwitch: boolean;
  pauseApi: boolean;
}

export interface MonitorFingerprint {
  verdict: FingerprintMatchVerdict | 'uncalibrated' | 'failed' | 'reference_unavailable' | 'preset_unavailable';
  prediction: string | null;
  probability: number | null;
  status: MonitorStatus;
  streak: number;
  limit: number;
  withReasoning: boolean;
  autoExcluded: boolean;
  apiAction: MonitorApiAction | null;
}

export interface MonitorSettings {
  accountId: string;
  enabled: boolean;
  intervalMinutes: number;
  model: string;
  effort: string;
  options?: MonitorOptions;
}

export interface MonitorSchedule extends MonitorSettings {
  nextAt: number;
  checkedAt: number | null;
  status: MonitorStatus | null;
  confirmed: boolean;
  firstWrong: number | null;
  lastNormal: number | null;
  fingerprintStreak: number;
  autoExcluded: boolean;
  apiAction: MonitorApiAction | null;
}

export interface MonitorCheck {
  id: number;
  checkedAt: number;
  status: MonitorStatus;
  windowFrom: number | null;
  windowTo: number | null;
  model: string;
  effort: string;
  score: number | null;
  fingerprint: MonitorFingerprint | null;
}

export const monitorSchedules = () => invoke<MonitorSchedule[]>('codex_pelican_monitor_list');
export const setMonitorSchedule = (settings: MonitorSettings) =>
  invoke<MonitorSchedule>('codex_pelican_monitor_set', { settings });
export const setMonitorSchedules = (settings: MonitorSettings[]) =>
  invoke<MonitorSchedule[]>('codex_pelican_monitor_set_many', { settings });
export const releaseMonitorExclusion = (accountId: string) =>
  invoke<MonitorSchedule>('codex_pelican_monitor_release', { accountId });
export const monitorHistory = (accountId: string, before?: number) =>
  invoke<{ items: MonitorCheck[]; hasMore: boolean }>('codex_pelican_monitor_history', { accountId, before });
