/**
 * 跨客户端与多实例 MCP / Skills 扩展管理的数据契约。
 *
 * 这里的字段与 Tauri 后端 `client_extensions_*` 命令保持一致：
 * 前端只做展示与交互，真实落盘、读写与去重全部由 Rust 侧完成。
 */

export const COCKPIT_LIBRARY_SOURCE = 'cockpit:library';

export interface TargetSyncError {
  targetId: string;
  message: string;
}

type ReloadState = 'absent' | 'unavailable' | 'accepted' | 'failed';

export interface ClientReloadResult {
  targetId: string;
  desktop: ReloadState;
  cli: ReloadState;
}

export type OptionString = string | null;

/** 一个可被管理的目标客户端或 Codex 多开实例。 */
export interface ExtensionClientTarget {
  targetId: string;
  platformKey: string;
  displayName: string;
  isInstance: boolean;
  isDefaultInstance: boolean;
  detected: boolean;
  readError?: string;
  supportsMcp: boolean;
  mcpReadOnly: boolean;
  mcpLocalDisable: boolean;
  mcpConfigPath: string | null;
  mcpFormat: 'toml' | 'json' | null;
  supportsSkills: boolean;
  skillsReadOnly: boolean;
  skillsDirPath: string | null;
  resolvedSkillsDirPath: string | null;
  sharedSkillsGroupKey: string | null;
  sharedSkillsTargetIds: string[];
  readsAgentSkills: boolean;
}

/** 单个 MCP 服务在某个目标客户端上的规格。 */
export interface McpServerSpec {
  transport: 'stdio' | 'http' | 'sse';
  cwd: string | null;
  bearerTokenEnvVar: string | null;
  command: string | null;
  args: string[];
  url: string | null;
  env: Record<string, string>;
  headers: Record<string, string>;
  disabled: boolean;
}

/** 某个 MCP 服务在某个目标客户端上的落位状态。 */
export interface McpTargetPlacement {
  targetId: string;
  enabled: boolean;
  spec: McpServerSpec;
  matchesCanonical: boolean;
  pendingUpdate?: boolean;
}

/** 统一后的 MCP 服务条目（同名服务在多个客户端合并为一条）。 */
export interface UnifiedMcpEntry {
  serverId: string;
  isBuiltin: boolean;
  inLibrary?: boolean;
  builtinAvailable: boolean;
  description: string | null;
  canonicalSpec: McpServerSpec;
  hasVariantConflict: boolean;
  placements: McpTargetPlacement[];
}

export interface McpSnapshot {
  targets: ExtensionClientTarget[];
  entries: UnifiedMcpEntry[];
  warnings: string[];
  syncErrors?: TargetSyncError[];
  changedTargetIds?: string[];
}

export interface SyncMcpRequest {
  serverId: string;
  spec: McpServerSpec;
  fromLibrary?: boolean;
  enableOnly?: boolean;
  targetIds: string[];
}

export interface ToggleMcpTargetRequest {
  serverId: string;
  targetId: string;
  enabled: boolean;
}

export interface RemoveMcpTargetsRequest {
  serverId: string;
  targetIds: string[];
}

/** 某个技能在某个目标客户端上的落位状态。 */
export interface SkillTargetPlacement {
  targetId: string;
  skillPath: string;
  isSharedLink: boolean;
  inheritedFrom?: string;
  disabled: boolean;
  fileCount: number;
  contentHash: string;
  matchesCanonical: boolean;
  pendingUpdate?: boolean;
}

/** 统一后的 Skill 条目（同名技能在多个客户端合并为一条）。 */
export interface UnifiedSkillEntry {
  skillId: string;
  name: string;
  description: string;
  isBuiltin: boolean;
  inLibrary?: boolean;
  hasVariantConflict: boolean;
  canonicalSourceTargetId: OptionString;
  placements: SkillTargetPlacement[];
}

export interface SkillsSnapshot {
  targets: ExtensionClientTarget[];
  entries: UnifiedSkillEntry[];
  warnings: string[];
  syncErrors?: TargetSyncError[];
  changedTargetIds?: string[];
}

export interface SkillDetail {
  skillId: string;
  sourceTargetId: string | null;
  skillMdContent: string;
  files: string[];
}

export interface SyncSkillRequest {
  skillId: string;
  sourceTargetId: string | null;
  installOnly?: boolean;
  targetIds: string[];
}

export interface RemoveSkillTargetsRequest {
  skillId: string;
  targetIds: string[];
}
