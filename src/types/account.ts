export interface Account {
    id: string;
    email: string;
    name?: string;
    tags?: string[];
    notes?: string;
    two_factor_secret?: string;
    account_password?: string;
    phone_number?: string;
    mail_url?: string;
    pending_oauth?: boolean;
    token: TokenData;
    quota?: QuotaData;
    quota_error?: QuotaErrorInfo;
    agy_quota_check?: AgyQuotaCheck;
    direct_quota?: boolean;
    disabled?: boolean;
    disabled_reason?: string;
    disabled_at?: number;
    protected_models?: string[];
    created_at: number;
    last_used: number;
  last_switched_at?: number | null;
}

export interface AccountNoteUpdate {
    note?: string;
    twoFactorSecret?: string;
    accountPassword?: string;
    phoneNumber?: string;
    mailUrl?: string;
}

export interface TokenData {
    access_token: string;
    refresh_token: string;
    expires_in: number;
    expiry_timestamp: number;
    token_type: string;
    email?: string;
    project_id?: string;
    is_gcp_tos?: boolean;
    oauth_client_key?: string | null;
    granted_scopes?: string | null;
    session_id?: string;
}

export interface QuotaSummaryWindow {
    id: string;
    period: string;
    percentage: number;
    reset_time?: string;
    summary_exhausted?: boolean;
}

export interface QuotaSummaryGroup {
    id: string;
    name: string;
    models?: string[];
    windows: QuotaSummaryWindow[];
}

export interface QuotaData {
    models: ModelQuota[];
    last_updated: number;
    queried_with_agy?: boolean;
    quota_unsupported?: boolean;
    quota_data_stale?: boolean;
    quota_summary_stale?: boolean;
    quota_summary_updated_at?: number;
    quota_summary_groups?: QuotaSummaryGroup[];
    is_forbidden?: boolean;
    subscription_tier?: string;
    credits?: CreditInfo[];
    tier_id?: string;
    is_gcp_tos?: boolean;
    project_id?: string;
}

export interface AgyQuotaCheck {
    started_at: number;
    error?: AgyQuotaError;
    fallback_succeeded: boolean;
}

interface AgyQuotaError {
    reason: string;
    validation_url?: string;
    appeal_url?: string;
    detail?: string;
    exit_code?: number;
    cli?: AgyCliDiagnostic;
}

export type AgyProxySource = 'account' | 'cockpit' | 'direct' | 'inherited' | 'provider';

export interface AgyCliDiagnostic {
    path?: string;
    version?: string;
    proxy_source: AgyProxySource;
}

export interface CreditInfo {
    credit_type: string;
    credit_amount?: string;
    minimum_credit_amount_for_usage?: string;
}

export interface QuotaErrorInfo {
    code?: number;
    message: string;
    reason?: string;
    validation_url?: string;
    timestamp: number;
}

export interface ModelQuota {
    name: string;
    display_name?: string;
    percentage: number;
    reset_time: string;
    summary_exhausted?: boolean;
}

export interface RefreshStats {
    total: number;
    success: number;
    failed: number;
    details: string[];
}
