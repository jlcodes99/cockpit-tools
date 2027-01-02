export interface VersionJumpInfo {
  previous_version: string;
  current_version: string;
  language: string;
}

export type UpdateCheckSource = 'auto' | 'manual';
export type UpdateActionState = 'hidden' | 'available' | 'downloading' | 'authorizing' | 'installing' | 'ready';

export type UpdateRuntimeInfo = {
  platform: string;
  linux_install_kind: string;
  linux_managed_install_supported: boolean;
  updater_target?: string | null;
  macos_translocated?: boolean;
  windows_portable?: boolean;
  windows_update_path_safe?: boolean;
};

export type LinuxUpdateProgressPhase =
  | 'download_started'
  | 'downloading'
  | 'downloaded'
  | 'auth_required'
  | 'installing'
  | 'completed';

export type LinuxUpdateProgressPayload = {
  version: string;
  phase: LinuxUpdateProgressPhase;
  progress?: number | null;
  package_path?: string;
};

export type UpdateAction = {
  state: UpdateActionState;
  version: string | null;
  progress: number;
  requiresInstall: boolean;
  debPackagePath?: string;
};
