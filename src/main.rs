#[cfg(feature = "ssr")]
async fn security_headers(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::HeaderValue;
    let is_pkg = req.uri().path().starts_with("/pkg/");
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    // Tên file trong /pkg không đổi giữa các lần deploy: cấm dùng CSS/WASM cũ trong cache.
    // shortcut: tải lại mỗi lần mở trang; nếu chậm thì bật hash-files của cargo-leptos.
    if is_pkg {
        h.insert("cache-control", HeaderValue::from_static("no-cache"));
    }
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert("referrer-policy", HeaderValue::from_static("same-origin"));
    h.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    if std::env::var("COOKIE_SECURE").map(|v| v != "false").unwrap_or(true) {
        h.insert(
            "strict-transport-security",
            HeaderValue::from_static("max-age=31536000"),
        );
    }
    res
}

#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use axum::{middleware, routing::get, Router};
    use event_visual::app::{shell, App};
    use leptos::prelude::*;
    use leptos_axum::{generate_route_list, LeptosRoutes};
    use sqlx::postgres::PgPoolOptions;
    use std::time::Duration;

    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let db_url = std::env::var("DATABASE_URL")
        .expect("Thiếu biến môi trường DATABASE_URL (chuỗi kết nối Neon Postgres)");
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(30))
        .connect(&db_url)
        .await
        .expect("Không kết nối được cơ sở dữ liệu");
    sqlx::migrate!()
        .run(&pool)
        .await
        .expect("Chạy migration thất bại");
    if let Err(e) = event_visual::server::auth::seed_admin(&pool).await {
        tracing::error!("Không tạo được admin ban đầu: {e}");
    }

    let conf = get_configuration(None).expect("Không đọc được cấu hình Leptos");
    let mut leptos_options = conf.leptos_options;
    // Render (và các PaaS khác) cấp cổng qua biến PORT.
    if let Ok(port) = std::env::var("PORT") {
        if let Ok(addr) = format!("0.0.0.0:{port}").parse() {
            leptos_options.site_addr = addr;
        }
    }
    let addr = leptos_options.site_addr;
    let routes = generate_route_list(App);

    let ctx_pool = pool.clone();
    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route(
            "/event/{id}/pdf",
            get(event_visual::server::events::pdf_handler).with_state(pool.clone()),
        )
        .leptos_routes_with_context(
            &leptos_options,
            routes,
            move || provide_context(ctx_pool.clone()),
            {
                let o = leptos_options.clone();
                move || shell(o.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler(shell))
        .layer(middleware::from_fn(security_headers))
        .with_state(leptos_options);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("Không mở được cổng");
    tracing::info!("Đang chạy tại http://{addr}");
    axum::serve(listener, app.into_make_service())
        .await
        .expect("Server dừng bất thường");
}

#[cfg(not(feature = "ssr"))]
fn main() {
    // Bản WASM dùng hàm `hydrate` trong lib.rs, không cần main.
}
