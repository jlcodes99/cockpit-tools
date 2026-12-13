//! A small last-completed KPI snapshot for the account overview.
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};

use super::types::{DashboardBundleResponse, DashboardQueryRequest, KpiSummary};
use super::{read_persisted_settings, sanitize_custom_dir};

const MAX_OVERVIEW_CACHE_BYTES: u64 = 8 * 1024;

#[derive(Serialize, Deserialize)]
struct CachedOverview {
    day: NaiveDate,
    offset_seconds: i32,
    default_data_dir: String,
    custom_data_dir: Option<String>,
    kpi: KpiSummary,
}

fn cache_path(storage: &Path, preset: &str) -> Option<PathBuf> {
    matches!(preset, "today" | "7d" | "30d" | "month" | "all")
        .then(|| storage.join(format!("account-overview-v1-{preset}.json")))
}

fn read_cache_file(path: &Path) -> Option<CachedOverview> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_OVERVIEW_CACHE_BYTES {
        return None;
    }
    serde_json::from_reader(BufReader::new(file.take(MAX_OVERVIEW_CACHE_BYTES))).ok()
}

pub(super) fn read_overview(storage: &Path, preset: &str) -> Option<KpiSummary> {
    let cached = read_cache_file(&cache_path(storage, preset)?)?;
    let now = Local::now();
    if cached.day != now.date_naive() || cached.offset_seconds != now.offset().local_minus_utc() {
        return None;
    }
    let settings = read_persisted_settings(storage);
    if cached.custom_data_dir != sanitize_custom_dir(settings.custom_data_dir.as_deref())
        || cached.default_data_dir
            != super::scanner::get_default_antigravity_data_dir().to_string_lossy()
    {
        return None;
    }
    Some(cached.kpi)
}

pub(super) fn save_overview(
    storage: &Path,
    query: Option<&DashboardQueryRequest>,
    bundle: &DashboardBundleResponse,
) {
    let Some(query) = query else { return };
    if *query
        != (DashboardQueryRequest {
            preset: query.preset.clone(),
            page_size: Some(1),
            ..Default::default()
        })
        || !bundle.summary.scan.data_dir_exists
    {
        return;
    }
    let Some(path) = cache_path(storage, query.preset.as_deref().unwrap_or("30d")) else {
        return;
    };
    let source = Path::new(&bundle.summary.scan.data_dir);
    if let Err(error) = super::scanner::make_usage_cache_dir(storage, source) {
        crate::modules::logger::log_warn(&format!("[Antigravity Token Usage] {error}"));
        return;
    }
    let now = Local::now();
    let day = now.date_naive();
    let offset_seconds = now.offset().local_minus_utc();
    if read_cache_file(&path).is_some_and(|cached| {
        cached.day == day
            && cached.offset_seconds == offset_seconds
            && cached.custom_data_dir == bundle.settings.custom_data_dir
            && cached.default_data_dir == bundle.settings.default_data_dir
            && cached.kpi == bundle.summary.kpi
    }) {
        return;
    }
    let cached = CachedOverview {
        day,
        offset_seconds,
        default_data_dir: bundle.settings.default_data_dir.clone(),
        custom_data_dir: bundle.settings.custom_data_dir.clone(),
        kpi: bundle.summary.kpi.clone(),
    };
    let Ok(data) = super::scanner::bounded_json(&cached, MAX_OVERVIEW_CACHE_BYTES as usize) else {
        return;
    };
    if let Err(error) = crate::modules::atomic_write::write_bytes_atomic(&path, &data) {
        crate::modules::logger::log_warn(&format!(
            "[Antigravity Token Usage] Could not save account usage overview: {error}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_overview_requires_matching_date_and_source() {
        let temp = tempfile::tempdir().unwrap();
        let now = Local::now();
        let mut cached = CachedOverview {
            day: now.date_naive(),
            offset_seconds: now.offset().local_minus_utc(),
            default_data_dir: super::super::scanner::get_default_antigravity_data_dir()
                .to_string_lossy()
                .into_owned(),
            custom_data_dir: None,
            kpi: KpiSummary {
                total_conversations: 7,
                ..Default::default()
            },
        };
        let path = cache_path(temp.path(), "today").unwrap();
        let save = |cached: &CachedOverview| {
            let file = File::create(&path).unwrap();
            serde_json::to_writer(file, cached).unwrap();
        };
        save(&cached);
        assert_eq!(
            read_overview(temp.path(), "today")
                .unwrap()
                .total_conversations,
            7
        );
        assert!(read_overview(temp.path(), "all").is_none());

        cached.custom_data_dir = Some(temp.path().to_string_lossy().into_owned());
        save(&cached);
        assert!(read_overview(temp.path(), "today").is_none());

        cached.custom_data_dir = None;
        cached.day = cached.day.pred_opt().unwrap();
        save(&cached);
        assert!(read_overview(temp.path(), "today").is_none());
    }
}
