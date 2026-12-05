//! Kiểu dữ liệu dùng chung và các server function (gọi từ trình duyệt).

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub is_admin: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EventSummary {
    pub id: i64,
    /// YYYY-MM-DD
    pub date: String,
    /// 8, 11 hoặc 18
    pub slot: i32,
    pub event_type: String,
    pub event_name: String,
    pub location: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DayCol {
    /// YYYY-MM-DD
    pub date: String,
    /// "Thứ 2" ... "CN"
    pub label: String,
    /// dd/mm/yyyy
    pub display: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WeekView {
    pub year: i32,
    pub week: u32,
    /// YYYY-MM-DD theo giờ Việt Nam
    pub today: String,
    pub days: Vec<DayCol>,
    pub events: Vec<EventSummary>,
    pub prev_week: (i32, u32),
    pub next_week: (i32, u32),
    pub prev_year: (i32, u32),
    pub next_year: (i32, u32),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EventDetail {
    pub id: i64,
    pub contract_no: String,
    pub revision: i32,
    /// dd/mm/yyyy
    pub date: String,
    pub weekday: String,
    pub slot: i32,
    pub event_type: String,
    pub event_name: String,
    pub guide_info: String,
    pub setup_time: String,
    pub event_time: String,
    pub location: String,
    pub technical: String,
    pub updated_at: String,
    /// Đã lưu PDF gốc (tiệc nhập trước khi có tính năng này thì chưa có).
    pub has_pdf: bool,
    /// (năm, tuần) để quay lại lịch đúng tuần
    pub week: (i32, u32),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ScanReport {
    pub mails_found: i32,
    pub pdfs_read: i32,
    pub inserted: i32,
    pub updated: i32,
    pub skipped_older: i32,
    pub messages: Vec<String>,
}

#[server]
pub async fn current_user() -> Result<Option<UserInfo>, ServerFnError> {
    crate::server::auth::current_user().await
}

#[server]
pub async fn login(username: String, password: String) -> Result<(), ServerFnError> {
    crate::server::auth::login(username, password).await
}

#[server]
pub async fn logout() -> Result<(), ServerFnError> {
    crate::server::auth::logout().await
}

#[server]
pub async fn load_week(year: Option<i32>, week: Option<u32>) -> Result<WeekView, ServerFnError> {
    crate::server::auth::require_user().await?;
    crate::server::events::week_view(year, week).await
}

#[server]
pub async fn get_event(id: i64) -> Result<EventDetail, ServerFnError> {
    crate::server::auth::require_user().await?;
    crate::server::events::get_event(id).await
}

#[server]
pub async fn list_users() -> Result<Vec<UserInfo>, ServerFnError> {
    crate::server::auth::list_users().await
}

#[server]
pub async fn create_user(
    username: String,
    password: String,
    role: String,
) -> Result<(), ServerFnError> {
    crate::server::auth::create_user(username, password, role).await
}

#[server]
pub async fn delete_user(id: i64) -> Result<(), ServerFnError> {
    crate::server::auth::delete_user(id).await
}

#[server]
pub async fn reset_password(id: i64, password: String) -> Result<(), ServerFnError> {
    crate::server::auth::reset_password(id, password).await
}

/// Quét hộp thư thủ công. `since` (YYYY-MM-DD, có thể để trống) buộc quét lại từ ngày đó.
#[server]
pub async fn scan_mail(since: String) -> Result<ScanReport, ServerFnError> {
    crate::server::auth::require_admin().await?;
    crate::server::mail::scan(since, None).await
}

/// Nút làm mới ở trang lịch: chỉ mail mới trong 3 ngày gần đây.
#[server]
pub async fn refresh_mail() -> Result<ScanReport, ServerFnError> {
    crate::server::auth::require_admin().await?;
    crate::server::mail::scan(String::new(), Some(3)).await
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct DimsDto {
    /// mét
    pub width: f64,
    /// mét (chiều sâu sân khấu / chiều dài catwalk)
    pub length: f64,
    /// mét
    pub height: Option<f64>,
}

/// Dữ liệu cho trang mô phỏng sân khấu.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StageView {
    pub id: i64,
    pub title: String,
    /// dd/mm/yyyy
    pub date: String,
    pub location: String,
    pub stage: Option<DimsDto>,
    pub catwalk: Option<DimsDto>,
    /// Dòng nguồn trong mục kỹ thuật dùng để suy ra kích thước.
    pub sources: Vec<String>,
}

#[server]
pub async fn get_stage(id: i64) -> Result<StageView, ServerFnError> {
    crate::server::auth::require_user().await?;
    crate::server::events::get_stage(id).await
}

// Thêm server function load_banquet() vào api.rs
#[server]
pub async fn load_banquet() -> Result<Vec<Vec<String>>, ServerFnError> {
    crate::server::auth::require_user().await?;
    crate::server::banquet::fetch_rows().await
}
#[server]
pub async fn load_banquet_week(
    year: Option<i32>,
    week: Option<u32>,
) -> Result<WeekView, ServerFnError> {
    crate::server::auth::require_user().await?;
    crate::server::banquet::week_view_db(year, week).await
}

/// Đọc lại Google Sheet và lưu vào Neon (chỉ admin).
#[server]
pub async fn sync_banquet() -> Result<String, ServerFnError> {
    crate::server::auth::require_admin().await?;
    let n = crate::server::banquet::sync().await?;
    Ok(format!("Đã đồng bộ {n} dòng"))
}