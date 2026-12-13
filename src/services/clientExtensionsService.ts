/**
 * 跨客户端与多实例 MCP / Skills 扩展管理服务。
 *
 * 所有落盘、读写、去重与共享目录解析都由 Rust 侧 `client_extensions_*` 命令完成；
 * 这里只做一层薄封装，保证请求/响应类型与后端契约一致。
 */
import { invoke } from '@tauri-apps/api/core';
import type {
  ClientReloadResult,
  McpSnapshot,
  RemoveMcpTargetsRequest,
  RemoveSkillTargetsRequest,
  SkillDetail,
  SkillsSnapshot,
  SyncMcpRequest,
  SyncSkillRequest,
  ToggleMcpTargetRequest,
} from '../types/clientExtensions';

export function reloadClients(kind: 'mcp' | 'skills', targetIds: string[]) {
  return invoke<ClientReloadResult[]>('client_extensions_reload', { kind, targetIds });
}

export function getMcpSnapshot(): Promise<McpSnapshot> {
  return invoke<McpSnapshot>('client_extensions_get_mcp_snapshot');
}

export function syncMcp(requests: SyncMcpRequest[]): Promise<McpSnapshot> {
  return invoke<McpSnapshot>('client_extensions_sync_mcp', { requests });
}

export function toggleMcp(request: ToggleMcpTargetRequest): Promise<McpSnapshot> {
  return invoke<McpSnapshot>('client_extensions_toggle_mcp', { request });
}

export function removeMcp(request: RemoveMcpTargetsRequest): Promise<McpSnapshot> {
  return invoke<McpSnapshot>('client_extensions_remove_mcp', { request });
}

export function getSkillsSnapshot(): Promise<SkillsSnapshot> {
  return invoke<SkillsSnapshot>('client_extensions_get_skills_snapshot');
}

export function getSkillDetail(skillId: string, sourceTargetId: string | null): Promise<SkillDetail> {
  return invoke<SkillDetail>('client_extensions_get_skill_detail', { skillId, sourceTargetId });
}

export function syncSkill(requests: SyncSkillRequest[]): Promise<SkillsSnapshot> {
  return invoke<SkillsSnapshot>('client_extensions_sync_skill', { requests });
}

export function removeSkill(request: RemoveSkillTargetsRequest): Promise<SkillsSnapshot> {
  return invoke<SkillsSnapshot>('client_extensions_remove_skill', { request });
}

export function saveMcpLibrary(request: {
  serverId: string;
  spec: SyncMcpRequest['spec'];
  create: boolean;
}): Promise<McpSnapshot> {
  return invoke<McpSnapshot>('client_extensions_save_mcp_library', { request });
}

export function removeMcpLibrary(serverId: string): Promise<McpSnapshot> {
  return invoke<McpSnapshot>('client_extensions_remove_mcp_library', { serverId });
}

export function importSkill(skillId: string, sourceTargetId: string): Promise<SkillsSnapshot> {
  return invoke<SkillsSnapshot>('client_extensions_import_skill', { skillId, sourceTargetId });
}

export function importSkillPath(path: string): Promise<SkillsSnapshot> {
  return invoke<SkillsSnapshot>('client_extensions_import_skill_path', { path });
}

export function removeSkillLibrary(skillId: string): Promise<SkillsSnapshot> {
  return invoke<SkillsSnapshot>('client_extensions_remove_skill_library', { skillId });
}

export interface RemoteSkill {
  name: string;
  source: string;
  folder: string | null;
}

export function searchSkills(query: string, repo: boolean) {
  return invoke<RemoteSkill[]>('client_extensions_search_skills', { query, repo });
}

export function installRemoteSkill(skill: RemoteSkill) {
  return invoke<SkillsSnapshot>('client_extensions_install_remote_skill', { skill });
}
