use crate::modules::announcement;
use crate::modules::announcement::AnnouncementState;
use crate::modules::announcement::SponsorModuleState;
use crate::modules::announcement::TopRightAdState;
use crate::modules::sponsor_route_sync::SponsorRouteSyncSummary;

#[tauri::command]
pub async fn announcement_get_state() -> Result<AnnouncementState, String> {
    announcement::get_announcement_state().await
}

#[tauri::command]
pub async fn announcement_mark_as_read(id: String) -> Result<(), String> {
    announcement::mark_announcement_as_read(&id).await
}

#[tauri::command]
pub async fn announcement_mark_all_as_read(ids: Vec<String>) -> Result<(), String> {
    announcement::mark_all_announcements_as_read(ids).await
}

#[tauri::command]
pub async fn announcement_force_refresh() -> Result<AnnouncementState, String> {
    announcement::force_refresh_announcements().await
}

#[tauri::command]
pub async fn announcement_get_top_right_ad() -> Result<TopRightAdState, String> {
    announcement::get_top_right_ad_state().await
}

#[tauri::command]
pub async fn announcement_force_refresh_top_right_ad() -> Result<TopRightAdState, String> {
    announcement::force_refresh_top_right_ad().await
}

#[tauri::command]
pub async fn announcement_get_sponsor_module() -> Result<SponsorModuleState, String> {
    announcement::get_sponsor_module_state().await
}

#[tauri::command]
pub async fn announcement_force_refresh_sponsor_module() -> Result<SponsorModuleState, String> {
    announcement::force_refresh_sponsor_module().await
}

#[tauri::command]
pub async fn announcement_sync_sponsor_routes() -> Result<SponsorRouteSyncSummary, String> {
    announcement::sync_sponsor_routes_from_announcements().await
}
