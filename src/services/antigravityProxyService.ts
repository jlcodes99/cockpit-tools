import { invoke } from '@tauri-apps/api/core';
import type { CodexAccount } from '../types/codex';
import type { ProxyCatalogSelections } from './codexProxyCatalogService';
import { withProxyEnginePrerequisite } from '../utils/codexProxyEnginePrerequisite';

/** Only public references and display names cross IPC, never an engine snapshot or credentials. */
export interface AntigravityProxyExitSummary {
  protocol: string;
  server?: string;
  port?: number;
  name?: string;
  sourceName?: string;
  sourceId?: string;
  itemId?: string;
  groupId?: string | null;
  selectedName?: string | null;
  selections?: Record<string, string>;
  /** Direct exits only: credentials are saved, but never returned. */
  hasAuth?: boolean;
}

export interface AntigravityProxyView {
  accountId: string;
  binding: CodexAccount['egress_proxy'] | null;
  error: string | null;
  legacyBound: boolean;
  /** Redacted summary of a pre-store URL, used only to prefill host and port. */
  legacy?: AntigravityProxyExitSummary | null;
  disabled?: boolean;
  direct?: boolean;
}
export const antigravityProxyApi = {
  list: () => invoke<AntigravityProxyView[]>('antigravity_proxy_list'),
  get: (accountId: string) => invoke<AntigravityProxyView>('antigravity_proxy_get', { accountId }),
  bind: (accountId: string, sourceId: string, itemId: string, selections: ProxyCatalogSelections, groupId?: string) =>
    withProxyEnginePrerequisite(invoke<AntigravityProxyView>('antigravity_proxy_bind', { accountId, sourceId, itemId, selections, groupId })),
  /** Direct addresses never need the engine: the loopback entry terminates upstream auth.
   *  `keepPassword` reuses the saved credential for the fields left blank. */
  bindDirect: (accountId: string, url: string, keepPassword: boolean) =>
    invoke<AntigravityProxyView>('antigravity_proxy_bind_direct', { accountId, url, keepPassword }),
  setMode: (accountId: string, disabled: boolean) =>
    invoke<AntigravityProxyView>('antigravity_proxy_set_mode', { accountId, disabled }),
  clear: (accountId: string) => invoke<AntigravityProxyView>('antigravity_proxy_clear', { accountId }),
};
