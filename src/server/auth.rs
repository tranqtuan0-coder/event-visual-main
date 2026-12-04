use super::{internal, pool};
use crate::api::UserInfo;
use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::http::{header, HeaderMap, HeaderValue};
use leptos::prelude::*;
use leptos_axum::ResponseOptions;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const COOKIE: &str = "sid";
pub const MAX_USERS: i64 = 20;
const SESSION_DAYS: i64 = 7;
const LOCK_WINDOW: Duration = Duration::from_secs(600);

// ---------- giới hạn đăng nhập sai ----------

static LIMITER: OnceLock<Mutex<HashMap<String, (u32, Instant)>>> = OnceLock::new();

fn limiter() -> &'static Mutex<HashMap<String, (u32, Instant)>> {
    LIMITER.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_locked(key: &str, max: u32) -> bool {
    let mut m = limiter().lock().unwrap();
    match m.get(key) {
        Some((n, at)) if at.elapsed() < LOCK_WINDOW => *n >= max,
        Some(_) => {
            m.remove(key);
            false
        }
        None => false,
    }
}

fn record_fail(key: &str) {
    let mut m = limiter().lock().unwrap();
    let e = m.entry(key.to_string()).or_insert((0, Instant::now()));
    if e.1.elapsed() >= LOCK_WINDOW {
        *e = (0, Instant::now());
    }
    e.0 += 1;
}

fn clear_fails(key: &str) {
    limiter().lock().unwrap().remove(key);
}

// ---------- tiện ích ----------

pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn cookie_from(headers: &HeaderMap) -> Option<String> {
    for v in headers.get_all(header::COOKIE) {
        if let Ok(s) = v.to_str() {
            for part in s.split(';') {
                if let Some((k, val)) = part.trim().split_once('=') {
                    if k == COOKIE && !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

fn cookie_secure() -> bool {
    std::env::var("COOKIE_SECURE")
        .map(|v| !matches!(v.trim().to_lowercase().as_str(), "false" | "0" | "no"))
        .unwrap_or(true)
}

fn set_cookie(value: &str, max_age: i64) {
    let mut c = format!("{COOKIE}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}");
    if cookie_secure() {
        c.push_str("; Secure");
    }
    if let (Ok(v), Some(res)) = (HeaderValue::from_str(&c), use_context::<ResponseOptions>()) {
        res.append_header(header::SET_COOKIE, v);
    }
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

static DUMMY: OnceLock<String> = OnceLock::new();

/// Băm giả để thời gian phản hồi không lộ việc tên đăng nhập có tồn tại hay không.
fn dummy_hash() -> String {
    DUMMY
        .get_or_init(|| hash_password("khong-phai-mat-khau-that").unwrap_or_default())
        .clone()
}

pub fn validate_username(u: &str) -> Result<(), ServerFnError> {
    let ok = (3..=32).contains(&u.len())
        && u.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(ServerFnError::new(
            "Tên đăng nhập 3-32 ký tự: chữ thường không dấu, số, . _ -",
        ))
    }
}

pub fn validate_password(p: &str) -> Result<(), ServerFnError> {
    if p.chars().count() < 8 {
        return Err(ServerFnError::new("Mật khẩu tối thiểu 8 ký tự."));
    }
    if p.len() > 128 {
        return Err(ServerFnError::new("Mật khẩu quá dài."));
    }
    Ok(())
}

// ---------- phiên đăng nhập ----------

pub async fn current_user() -> Result<Option<UserInfo>, ServerFnError> {
    let headers = leptos_axum::extract::<HeaderMap>().await.map_err(internal)?;
    let Some(token) = cookie_from(&headers) else {
        return Ok(None);
    };
    let row: Option<(i64, String, bool)> = sqlx::query_as(
        "SELECT u.id, u.username, u.is_admin FROM sessions s \
         JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(token_hash(&token))
    .fetch_optional(&pool())
    .await
    .map_err(internal)?;
    Ok(row.map(|(id, username, is_admin)| UserInfo {
        id,
        username,
        is_admin,
    }))
}

/// Phiên hợp lệ hay không, dùng cho route thường (không phải server function).
pub async fn session_ok(pool: &sqlx::PgPool, headers: &HeaderMap) -> bool {
    let Some(token) = cookie_from(headers) else {
        return false;
    };
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM sessions WHERE token_hash = $1 AND expires_at > now())",
    )
    .bind(token_hash(&token))
    .fetch_one(pool)
    .await
    .inspect_err(|e| tracing::error!("kiểm tra phiên: {e}"))
    .unwrap_or(false)
}

pub async fn require_user()-> Result<UserInfo, ServerFnError> {
    current_user()
        .await?
        .ok_or_else(|| ServerFnError::new("Bạn chưa đăng nhập."))
}

pub async fn require_admin() -> Result<UserInfo, ServerFnError> {
    let u = require_user().await?;
    if u.is_admin {
        Ok(u)
    } else {
        Err(ServerFnError::new("Bạn không có quyền thực hiện thao tác này."))
    }
}

pub async fn login(username: String, password: String) -> Result<(), ServerFnError> {
    let headers = leptos_axum::extract::<HeaderMap>().await.map_err(internal)?;
    let uname = username.trim().to_lowercase();
    let ukey = format!("u:{uname}");
    let ikey = format!("ip:{}", client_ip(&headers));
    if is_locked(&ukey, 5) || is_locked(&ikey, 30) {
        return Err(ServerFnError::new(
            "Quá nhiều lần thử sai. Vui lòng đợi 10 phút rồi thử lại.",
        ));
    }

    let pool = pool();
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE username = $1")
            .bind(&uname)
            .fetch_optional(&pool)
            .await
            .map_err(internal)?;
    let known = row.is_some();
    let hash = row
        .as_ref()
        .map(|r| r.1.clone())
        .unwrap_or_else(dummy_hash);
    let pw = password.clone();
    let ok = tokio::task::spawn_blocking(move || verify_password(&pw, &hash))
        .await
        .map_err(internal)?;

    let Some((user_id, _)) = row.filter(|_| ok && known) else {
        record_fail(&ukey);
        record_fail(&ikey);
        return Err(ServerFnError::new("Sai tên đăng nhập hoặc mật khẩu."));
    };
    clear_fails(&ukey);

    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    let token = hex::encode(raw);
    sqlx::query("DELETE FROM sessions WHERE expires_at < now()")
        .execute(&pool)
        .await
        .map_err(internal)?;
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at) \
         VALUES ($1, $2, now() + make_interval(days => $3))",
    )
    .bind(token_hash(&token))
    .bind(user_id)
    .bind(SESSION_DAYS as i32)
    .execute(&pool)
    .await
    .map_err(internal)?;
    set_cookie(&token, SESSION_DAYS * 86400);
    leptos_axum::redirect("/");
    Ok(())
}

pub async fn logout() -> Result<(), ServerFnError> {
    let headers = leptos_axum::extract::<HeaderMap>().await.map_err(internal)?;
    if let Some(token) = cookie_from(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(token_hash(&token))
            .execute(&pool())
            .await
            .map_err(internal)?;
    }
    set_cookie("", 0);
    leptos_axum::redirect("/login");
    Ok(())
}

// ---------- quản lý người dùng (admin) ----------

pub async fn list_users() -> Result<Vec<UserInfo>, ServerFnError> {
    require_admin().await?;
    let rows: Vec<(i64, String, bool)> =
        sqlx::query_as("SELECT id, username, is_admin FROM users ORDER BY username")
            .fetch_all(&pool())
            .await
            .map_err(internal)?;
    Ok(rows
        .into_iter()
        .map(|(id, username, is_admin)| UserInfo {
            id,
            username,
            is_admin,
        })
        .collect())
}

pub async fn create_user(
    username: String,
    password: String,
    role: String,
) -> Result<(), ServerFnError> {
    require_admin().await?;
    let uname = username.trim().to_lowercase();
    validate_username(&uname)?;
    validate_password(&password)?;
    let pool = pool();
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .map_err(internal)?;
    if count >= MAX_USERS {
        return Err(ServerFnError::new(format!(
            "Đã đạt giới hạn {MAX_USERS} tài khoản. Hãy xóa bớt trước khi tạo mới."
        )));
    }
    let exists: Option<(i64,)> = sqlx::query_as("SELECT id FROM users WHERE username = $1")
        .bind(&uname)
        .fetch_optional(&pool)
        .await
        .map_err(internal)?;
    if exists.is_some() {
        return Err(ServerFnError::new("Tên đăng nhập đã tồn tại."));
    }
    let hash = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    sqlx::query("INSERT INTO users (username, password_hash, is_admin) VALUES ($1, $2, $3)")
        .bind(&uname)
        .bind(hash)
        .bind(role == "admin")
        .execute(&pool)
        .await
        .map_err(internal)?;
    Ok(())
}

pub async fn delete_user(id: i64) -> Result<(), ServerFnError> {
    let me = require_admin().await?;
    if me.id == id {
        return Err(ServerFnError::new("Không thể tự xóa tài khoản đang đăng nhập."));
    }
    let pool = pool();
    let (admins,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM users WHERE is_admin AND id <> $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .map_err(internal)?;
    if admins == 0 {
        return Err(ServerFnError::new("Phải còn ít nhất một admin."));
    }
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(internal)?;
    Ok(())
}

pub async fn reset_password(id: i64, password: String) -> Result<(), ServerFnError> {
    require_admin().await?;
    validate_password(&password)?;
    let hash = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let pool = pool();
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(hash)
        .bind(id)
        .execute(&pool)
        .await
        .map_err(internal)?;
    // Đăng xuất mọi phiên cũ của người đó
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(internal)?;
    Ok(())
}

/// Tạo admin đầu tiên từ biến môi trường nếu bảng users còn trống.
pub async fn seed_admin(pool: &sqlx::PgPool) -> Result<(), String> {
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    if count > 0 {
        return Ok(());
    }
    let (Ok(u), Ok(p)) = (std::env::var("ADMIN_USERNAME"), std::env::var("ADMIN_PASSWORD")) else {
        tracing::warn!("Chưa có user nào và chưa đặt ADMIN_USERNAME/ADMIN_PASSWORD, không thể đăng nhập.");
        return Ok(());
    };
    let u = u.trim().to_lowercase();
    validate_username(&u).map_err(|e| e.to_string())?;
    validate_password(&p).map_err(|e| e.to_string())?;
    let hash = hash_password(&p)?;
    sqlx::query("INSERT INTO users (username, password_hash, is_admin) VALUES ($1, $2, TRUE)")
        .bind(&u)
        .bind(hash)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    tracing::info!("Đã tạo admin ban đầu: {u}");
    Ok(())
}

/// Cần DATABASE_URL và đã có ít nhất một user. Chạy: cargo test --features ssr --lib -- --ignored
#[cfg(test)]
mod db_tests {
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn session_ok_accepts_only_live_session() {
        let _ = dotenvy::dotenv();
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let mut raw = [0u8; 32];
        OsRng.fill_bytes(&mut raw);
        let token = hex::encode(raw);
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, format!("{COOKIE}={token}").parse().unwrap());
        assert!(!session_ok(&pool, &headers).await);

        sqlx::query(
            "INSERT INTO sessions (token_hash, user_id, expires_at) \
             SELECT $1, id, now() + interval '1 minute' FROM users LIMIT 1",
        )
        .bind(token_hash(&token))
        .execute(&pool)
        .await
        .unwrap();
        let ok = session_ok(&pool, &headers).await;
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(token_hash(&token))
            .execute(&pool)
            .await
            .unwrap();
        assert!(ok, "phiên còn hạn phải được chấp nhận");
    }
}
