pub(super) fn usage_dialog_labels(locale: &str) -> Value {
    serde_json::Value::Object(
        [
            "available",
            "issues",
            "cooling",
            "overview",
            "requestsTitle",
            "quotaTitle",
            "statistics",
            "verifiedStatistics",
            "excludedHistory",
            "model",
            "provider",
            "periodToday",
            "periodWeek",
            "scopeChat",
            "scopeService",
            "newestFirst",
            "shownRows",
            "more",
            "allLoaded",
            "loading",
            "dataFailed",
            "retry",
            "noRequests",
            "unlinkedSession",
            "statsUnavailable",
            "serviceUnavailable",
            "averageSpeed",
            "averageCache",
            "requestTime",
            "account",
            "token",
            "performance",
            "result",
            "input",
            "output",
            "cached",
            "total",
            "firstResponse",
            "totalDuration",
            "success",
            "failed",
            "cancelled",
            "clientDisconnected",
            "upstreamOverloaded",
            "requestServiceUnavailable",
            "incomplete",
            "recovered",
            "official",
            "local",
            "serviceUnknown",
            "refreshData",
            "requestsCount",
            "totalTokens",
            "estimatedValue",
            "avgLatency",
            "successRate",
            "title",
            "session",
            "speed",
            "cache",
            "cacheShort",
            "speedHint",
            "cacheHint",
            "aggregateHint",
            "waiting",
            "refreshFailed",
            "accountRefreshFailed",
            "quotaReadFailed",
            "quotaReadAfterRefreshFailed",
            "refreshPartial",
            "hostUnavailable",
            "refreshing",
            "recent",
            "recentAccount",
            "noRecentAccount",
            "recentAccountHint",
            "averageRemaining",
            "choiceNext",
            "choiceAuto",
            "choicePinned",
            "choicePool",
            "choiceExhausted",
            "choiceExhaustedHint",
            "choiceRestore",
            "choiceHint",
            "choiceUnavailable",
            "choiceHistory",
            "choiceFailed",
            "choiceChanged",
            "choiceSaved",
            "choiceEmpty",
            "contextWindowPending",
        ]
        .into_iter()
        .map(|name| {
            (
                name.to_string(),
                json!(i18n::translate(
                    locale,
                    &format!("common.codexUsage.{}", name),
                    &[]
                )),
            )
        })
        .chain(
            [
                ("aiCredits", "accounts.credits.label"),
                ("poolAverage", "codex.localAccess.quotaPool.average"),
                ("accountPool", "codex.apiService.tabs.accounts"),
                ("nextReset", "common.apiBudget.resetsAt"),
                ("choicePrevPage", "pagination.prev"),
                ("choiceNextPage", "pagination.next"),
                ("choicePaused", "codex.localAccess.accountPoolHealth.paused"),
                ("choiceUnknown", "common.unknown"),
                ("choiceApiKey", "common.apiKeyAccount"),
                ("remoteBudget", "common.apiBudget.budget"),
                ("remoteGatewayName", "common.apiBudget.gatewayName"),
                ("remoteKeyScope", "common.apiBudget.keyScope"),
                ("remoteUpgradeRequired", "common.apiBudget.upgradeRequired"),
                ("remotePreparing", "common.apiBudget.preparing"),
                ("requestId", "common.requestId"),
                (
                    "imageGeneration",
                    "codex.localAccess.requestKind.imageGeneration",
                ),
                ("imageEdit", "codex.localAccess.requestKind.imageEdit"),
                ("remoteUsed", "common.apiBudget.consumed"),
                (
                    "remoteUnlimited",
                    "codex.apiService.keys.tokenLimitUnlimited",
                ),
                ("providerQuotaStale", "codex.apiService.providerQuotaStale"),
                (
                    "providerQuotaUnitUnknown",
                    "codex.apiService.providerQuotaUnitUnknown",
                ),
                ("providerQuotaFailed", "common.shared.quota.queryFailed"),
                ("providerQuotaUnavailable", "common.shared.quota.noData"),
                ("remoteBudgetHint", "common.apiBudget.hint"),
                ("speedAdjusted", "codex.apiService.logs.speedAdjusted"),
                ("turnAccounting", "codex.apiService.logs.turnAccounting"),
                ("usageUnknown", "common.unknown"),
                (
                    "officialDefaultSpeed",
                    "codex.apiService.logs.officialDefaultSpeed",
                ),
                ("tierFast", "codex.speed.fast"),
                ("tierUltrafast", "codex.speed.ultrafast"),
                ("tierStandard", "codex.speed.standard"),
                ("tierAuto", "codex.contextOverride.automatic"),
            ]
            .into_iter()
            .map(|(name, key)| (name.to_string(), json!(i18n::translate(locale, key, &[])))),
        )
        .collect(),
    )
}

#[derive(Default)]
struct StatuslineLocale {
    renderer_key: String,
    locale: String,
    labels: Value,
}

impl StatuslineLocale {
    fn update(&mut self, locale: &str) {
        if self.locale == locale && !self.labels.is_null() {
            return;
        }
        self.locale = locale.to_owned();
        // Replace a pre-update renderer even if the language stayed the same.
        self.renderer_key = format!("footer-client-tools-v13:{locale}");
        let translate = |key| i18n::translate(locale, key, &[]);
        self.labels = json!({
            "accountPoolLabel": translate("settings.general.codexAppUiInjectionPoolLabel"),
            "planLabel": translate("floatingCard.plan"),
            "weeklyLabel": translate("settings.general.codexAppUiInjectionWeeklyLabel"),
            "fiveHourLabel": translate("settings.general.codexAppUiInjectionFiveHourLabel"),
            "accountPoolTitle": translate("codex.localAccess.accountPoolHealth.title"),
            "quotaEmptyLabel": translate("codex.localAccess.quotaPool.empty"),
            "refreshLabel": translate("common.shared.refreshQuota"),
            "closeLabel": translate("common.close"),
            "missingLabel": translate("settings.general.codexAppUiInjectionMissingLabel"),
            "balanceLabel": translate("codex.modelProviders.usage.fields.balance"),
            "accountBalanceLabel": translate("codex.modelProviders.usage.accountBalance"),
            "totalBalanceLabel": translate("codex.modelProviders.usage.fields.totalBalance"),
            "quotaOverviewLabel": translate("codex.modelProviders.usage.title"),
            "grokEmptyLabel": translate("grok.quotaQuery.empty"),
            "officialLabel": translate("chatgptPlan.officialFlow.badge"),
            "usageLabels": usage_dialog_labels(locale),
            "acpProgressLabels": {
                "unavailable": translate("acpRuntime.help"),
                "antigravity": translate("acpRuntime.antigravity"),
                "workbuddy": translate("acpRuntime.workbuddy"),
                "reviewQuota": translate("acpProgress.reviewQuota"),
                "reviewRetry": translate("acpProgress.reviewRetry"),
                "reviewFailed": translate("acpProgress.reviewFailed"),
                "reviewHint": translate("acpProgress.reviewHint"),
                "starting": translate("acpProgress.starting"),
                "connecting": translate("acpProgress.connecting"),
                "resuming": translate("acpProgress.resuming"),
                "rebuilding": translate("acpProgress.rebuilding"),
                "reading": translate("acpProgress.reading"),
                "waiting": translate("acpProgress.waiting"),
                "reconnecting": translate("acpProgress.reconnecting"),
                "switchingExit": translate("acpProgress.switchingExit"),
                "waitTotal": translate("acpProgress.waitTotal"),
                "switching": translate("acpProgress.switching"),
                "quota": translate("acpProgress.quota"),
                "auth": translate("acpProgress.auth"),
                "seconds": translate("acpProgress.seconds"),
            },
            "acpLabels": {
                "context": translate("common.codexUsage.contextShort"),
                "contextWindowPending": translate("common.codexUsage.contextWindowPending"),
                "token": translate("common.codexUsage.token"),
                "noData": translate("common.noData"),
                "credits": translate("accounts.credits.label"),
                "aiCredits": translate("common.shared.credits.availableAiCredits"),
                "unknownPlan": translate("common.unknown"),
                "resetsAt": translate("common.apiBudget.resetsAt"),
                "resetsSoon": translate("common.codexUsage.resetsSoon"),
                "updatedAt": translate("common.codexUsage.updatedAt"),
                "justNow": translate("common.codexUsage.justNow"),
                "fiveHourRemaining": translate("common.codexUsage.fiveHourRemaining"),
                "weeklyRemaining": translate("common.codexUsage.weeklyRemaining"),
            }
        });
    }
}

fn statusline_definition(acp: bool) -> &'static str {
    static STANDARD: OnceLock<String> = OnceLock::new();
    static ACP: OnceLock<String> = OnceLock::new();
    let definition = if acp { &ACP } else { &STANDARD };
    definition.get_or_init(|| {
        let footer_styles = json!(include_str!("codex_app_injection_footer.css")).to_string();
        let plan_tokens = include_str!("../../../src/styles/plan-badge-tokens.css").replacen(
            ":root",
            "[data-cockpit-quota-details]",
            1,
        );
        let dialog_styles =
            json!(plan_tokens + include_str!("codex_app_injection_dialog.css")).to_string();
        let (adapter, context_usage) = if acp {
            (
                include_str!("codex_app_injection_acp.js"),
                include_str!("composer_context_usage.js"),
            )
        } else {
            ("null", "null")
        };
        let tier = crate::modules::antigravity_tier::injected_resolver().trim_end_matches(';');
        let mut source = include_str!("codex_app_injection_statusline_factory.js").to_owned();
        for (marker, replacement) in [
            (
                "__COCKPIT_BADGE_LAYOUT__",
                include_str!("codex_app_injection_layout.js"),
            ),
            (
                "__COCKPIT_USAGE_METRICS__",
                include_str!("codex_app_injection_usage.js"),
            ),
            ("__COCKPIT_ANTIGRAVITY_TIER__", tier),
            ("__COCKPIT_FOOTER_STYLES__", footer_styles.as_str()),
            ("__COCKPIT_DIALOG_STYLES__", dialog_styles.as_str()),
            (
                "__COCKPIT_QUOTA_SELECTION__",
                include_str!("t3code_app_injection_selection.js"),
            ),
            ("__COCKPIT_ACP_ADAPTER__", adapter),
            ("__COCKPIT_FOOTER_ACTIVITY__", include_str!("codex_app_injection_activity.js")),
            ("__COCKPIT_CONTEXT_USAGE__", context_usage),
            (
                "__COCKPIT_USAGE_DIALOG__",
                include_str!("codex_app_injection_dialog.js"),
            ),
            (
                "__COCKPIT_STATUSLINE__",
                include_str!("codex_app_injection_statusline.js"),
            ),
        ] {
            source = source.replace(marker, replacement);
        }
        source
    })
}

fn injection_script<'a>(
    provider_name: &str,
    quota: &QuotaResponse,
    local: &'a StatuslineLocale,
    refresh_in_progress: bool,
    handled_refresh_token: Option<&str>,
    balance_lines: &[InjectionBalanceLine],
    grok_lines: &[InjectionGrokQuotaLine],
    badge_kind: InjectionBadgeKind,
    fallback_model: Option<&str>,
    usage_state: &Value,
    refresh_error: Option<&str>,
) -> transport::RendererUpdate<'a> {
    let account_count = quota.account_count;
    let available = quota.available_account_count.or(account_count);
    let abnormal = quota.abnormal_account_count.unwrap_or(0);
    let cooldown = quota.cooldown_account_count.unwrap_or(0);
    let grok_badge_line = grok_lines.iter().max_by_key(|line| line.remaining_percent);
    let acp = usage_state.get("__acp").is_some();
    transport::RendererUpdate {
        kind: if acp { "acp-quota" } else { QUOTA_SCRIPT_KIND },
        definition: statusline_definition(acp),
        configuration_key: &local.renderer_key,
        configuration: &local.labels,
        install_before_document: false,
        payload: std::sync::Arc::new(json!({
            "providerName": provider_name,
            "weeklyPercent": quota.weekly_remaining_percent,
            "fiveHourPercent": quota.five_hour_remaining_percent,
            "accountCount": account_count,
            "availableAccountCount": available,
            "abnormalAccountCount": abnormal,
            "cooldownAccountCount": cooldown,
            "plans": quota.plans,
            "acpPools": quota.acp_pools,
            "providerQuotas": quota.provider_quotas,
            "grokLines": grok_lines,
            "grokBadgePercent": grok_badge_line.map(|line| line.remaining_percent),
            "grokBadgeProduct": grok_badge_line.map(|line| &line.product),
            "hostBadgeKind": badge_kind.as_js_str(),
            "fallbackModel": fallback_model,
            "availableText": i18n::translate(&local.locale, "codex.localAccess.accountPoolHealth.availableRatio", &[
                ("available", &available.unwrap_or(0).to_string()), ("total", &account_count.unwrap_or(0).to_string()),
            ]),
            "issueText": i18n::translate(&local.locale, "codex.localAccess.accountPoolHealth.issueSummary", &[
                ("abnormal", &abnormal.to_string()), ("cooldown", &cooldown.to_string()),
            ]),
            "balanceLines": balance_lines,
            "refreshInProgress": refresh_in_progress,
            "handledRefreshToken": handled_refresh_token,
            "usageState": usage_state,
            "refreshError": refresh_error,
        })),
    }
}

#[cfg(test)]
mod platform_pool_statusline_tests {
    use super::*;

    #[test]
    fn platform_names_take_precedence_over_the_underlying_provider() {
        for (model, expected) in [
            ("workbuddy/deepseek-v4.1-flash", "workbuddy"),
            ("personal/antigravity/gemini-4-neon", "antigravity"),
            ("WorkBuddy · DeepSeek-V4-Pro", "workbuddy"),
            ("Antigravity · GPT", "antigravity"),
            ("deepseek-v4.1-flash", "deepseek"),
            ("gpt-6.2-sol", "codex"),
        ] {
            let normalized = normalize_injection_model_slug(model);
            assert_eq!(
                injection_badge_kind_for_model(normalized.as_deref()).as_js_str(),
                expected
            );
        }
    }

    #[test]
    fn platform_only_quota_survives_normalization_without_fake_chatgpt_windows() {
        let response: QuotaResponse = serde_json::from_value(json!({
            "accountCount": 0,
            "acpPools": [
                {"driver":"workbuddy","name":"WorkBuddy","count":1,"reported":1,"credits":0},
                {"driver":"antigravity","name":"Antigravity","count":2,"windows":[
                    {"id":"gemini-weekly","remainingPercent":38,"count":1,"resetTime":"2027-01-01T00:00:00Z"}
                ]}
            ]
        })).unwrap();
        let quota = response.normalize_empty_pool();
        assert_eq!(quota.acp_pools[0]["credits"], 0);
        assert!(quota.plans.is_empty());
        assert!(quota.five_hour_remaining_percent.is_none());
        let mut windows = Vec::new();
        acp::append_pool_windows(&mut windows, &quota.acp_pools, "zh-CN");
        assert_eq!(windows.len(), 2);
        assert_eq!(
            windows[0].remaining,
            T3CodeQuotaRemaining::Amount {
                remaining_amount: 0.0
            }
        );
        assert_eq!(windows[1].label, "Antigravity · gemini · 周 (1/2)");
        assert_eq!(
            windows[1].reset_time.as_deref(),
            Some("2027-01-01T00:00:00Z")
        );
    }
}
