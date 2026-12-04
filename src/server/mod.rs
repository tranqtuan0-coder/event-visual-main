//! Mã chỉ chạy trên server.

pub mod auth;
pub mod events;
pub mod mail;
//pub mod baotri; bỏ coment vì chưa viết xong, nếu muốn viết thì bỏ comment
pub mod banquet; //bỏ coment vì chưa viết xong, nếu muốn viết thì bỏ comment
use leptos::prelude::ServerFnError;
use sqlx::PgPool;
use std::fmt::Display;

pub fn pool() -> PgPool {
    leptos::prelude::expect_context::<PgPool>()
}

/// Ghi log chi tiết, chỉ trả thông báo chung cho người dùng (không lộ chi tiết nội bộ).
pub fn internal(e: impl Display) -> ServerFnError {
    tracing::error!("lỗi nội bộ: {e}");
    ServerFnError::new("Lỗi hệ thống, vui lòng thử lại.")
}
