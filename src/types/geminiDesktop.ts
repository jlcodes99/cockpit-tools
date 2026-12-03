export type GeminiDesktopStatus = 'available' | 'not_found' | 'unsupported';
export type GeminiDesktopAuthFlow = 'oauth' | 'windows_client';

export interface GeminiDesktopClientInfo {
  status: GeminiDesktopStatus;
  auth_flow?: GeminiDesktopAuthFlow;
  native_account_management: boolean;
  account_picker: boolean;
  app_path?: string | null;
  version?: string | null;
  running: boolean;
  active_user_alias?: string | null;
  stored_aliases: string[];
}

export interface GeminiUsageWindow {
  budget_pool_type: number;
  pct_used?: number | null;
  refreshes_at?: number | null;
  remaining?: number | null;
  cap?: number | null;
  title?: string | null;
  tooltip?: string | null;
}

export interface GeminiOverageCredits {
  credits_remaining?: number | null;
  use_overage_ai_credits?: boolean | null;
  expires_at?: number | null;
  title?: string | null;
  description?: string | null;
  learn_more_url?: string | null;
}

export interface GeminiUsageSnapshot {
  schema_version: number;
  fetched_at: number;
  source: string;
  status: 'ok' | 'unavailable' | 'auth_required' | 'error';
  error_message?: string | null;
  user_tier?: string | null;
  user_tier_code?: number | null;
  is_workspace_user?: boolean | null;
  five_hour?: GeminiUsageWindow | null;
  weekly?: GeminiUsageWindow | null;
  overage_credits?: GeminiOverageCredits | null;
  smart_model_selection_enabled?: boolean | null;
}

export interface GeminiDesktopAccount {
  id: string;
  email: string;
  gaia_id?: string | null;
  display_name?: string | null;
  profile_photo_url?: string | null;
  hosted_domain?: string | null;
  user_alias?: string | null;
  auth_source: 'oauth' | 'local_client' | 'refresh_token' | 'antigravity_import';
  pending_oauth: boolean;
  needs_reauth: boolean;
  has_refresh_token: boolean;
  has_local_snapshot: boolean;
  reauth_reason?: string | null;
  source_antigravity_account_id?: string | null;
  source_antigravity_plan?: string | null;
  plan_tier?: string | null;
  is_workspace_user?: boolean | null;
  usage?: GeminiUsageSnapshot | null;
  tags: string[];
  note?: string | null;
  has_sensitive_note?: boolean;
  created_at: number;
  updated_at: number;
  last_used_at?: number | null;
  last_switched_at?: number | null;
}

export interface GeminiAccountNote {
  note?: string | null;
  account_password?: string | null;
  two_factor_secret?: string | null;
  phone_number?: string | null;
  mail_url?: string | null;
  aux_email?: string | null;
}

export interface GeminiOAuthStartResponse {
  login_id: string;
  auth_url: string;
  callback_url: string;
  expires_at: number;
  target_account_id?: string | null;
  login_hint?: string | null;
}

export interface GeminiWindowsLoginStartResponse {
  login_id: string;
  expires_at: number;
  target_account_id?: string | null;
}

export interface GeminiSwitchResult {
  account: GeminiDesktopAccount;
  user_alias: string;
  switched: boolean;
  launched: boolean;
  launch_error?: string | null;
  session_status?: 'established' | 'login_required' | 'rejected' | 'unconfirmed';
}

export interface GeminiRecycledAccount {
  recycle_id: string;
  deleted_at: number;
  account: GeminiDesktopAccount;
}
