use super::{internal, pool};
use crate::api::{DayCol, EventDetail, EventSummary, WeekView};
use beo_parser::Beo;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Utc, Weekday};
use leptos::prelude::ServerFnError;
use sqlx::PgPool;

const LABELS: [&str; 7] = ["Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7", "CN"];

fn today_vn() -> NaiveDate {
    (Utc::now() + Duration::hours(7)).date_naive()
}

fn iso(d: NaiveDate) -> (i32, u32) {
    let w = d.iso_week();
    (w.year(), w.week())
}

fn fmt(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Cùng số tuần của năm `year`; nếu năm đó không có tuần 53 thì lùi về tuần cuối.
fn clamp_week(year: i32, week: u32) -> (i32, u32) {
    let mut w = week.clamp(1, 53);
    while w > 1 && NaiveDate::from_isoywd_opt(year, w, Weekday::Mon).is_none() {
        w -= 1;
    }
    (year, w)
}

pub async fn week_view(year: Option<i32>, week: Option<u32>) -> Result<WeekView, ServerFnError> {
    let today = today_vn();
    let (cy, cw) = iso(today);
    let (year, week) = match (year, week) {
        (Some(y), Some(w)) if (2000..=2100).contains(&y) => clamp_week(y, w),
        _ => (cy, cw),
    };
    let monday = NaiveDate::from_isoywd_opt(year, week, Weekday::Mon)
        .ok_or_else(|| ServerFnError::new("Tuần không hợp lệ."))?;
    let sunday = monday + Duration::days(6);

    let days = (0..7)
        .map(|i| {
            let d = monday + Duration::days(i);
            DayCol {
                date: d.format("%Y-%m-%d").to_string(),
                label: LABELS[i as usize].to_string(),
                display: fmt(d),
            }
        })
        .collect();

    let rows: Vec<(i64, NaiveDate, i32, String, String, String)> = sqlx::query_as(
        "SELECT id, event_date, slot, event_type, event_name, location FROM events \
         WHERE event_date BETWEEN $1 AND $2 \
         ORDER BY event_date, slot, event_start NULLS LAST, id",
    )
    .bind(monday)
    .bind(sunday)
    .fetch_all(&pool())
    .await
    .map_err(internal)?;
    let events = rows
        .into_iter()
        .map(|(id, d, slot, event_type, event_name, location)| EventSummary {
            id,
            date: d.format("%Y-%m-%d").to_string(),
            slot,
            event_type,
            event_name,
            location
        })
        .collect();

    Ok(WeekView {
        year,
        week,
        today: today.format("%Y-%m-%d").to_string(),
        days,
        events,
        prev_week: iso(monday - Duration::days(7)),
        next_week: iso(monday + Duration::days(7)),
        prev_year: clamp_week(year - 1, week),
        next_year: clamp_week(year + 1, week),
    })
}

type DetailRow = (
    i64,
    Option<String>,
    i32,
    NaiveDate,
    i32,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    bool,
);

pub async fn get_event(id: i64) -> Result<EventDetail, ServerFnError> {
    let row: Option<DetailRow> = sqlx::query_as(
        "SELECT id, contract_no, revision, event_date, slot, event_type, event_name, guide_info, \
         setup_time, event_time, location, technical, \
         to_char(updated_at AT TIME ZONE 'Asia/Ho_Chi_Minh', 'DD/MM/YYYY HH24:MI'), \
         pdf IS NOT NULL \
         FROM events WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&pool())
    .await
    .map_err(internal)?;
    let Some((
        id,
        contract_no,
        revision,
        date,
        slot,
        event_type,
        event_name,
        guide_info,
        setup_time,
        event_time,
        location,
        technical,
        updated_at,
        has_pdf,
    )) = row
    else {
        return Err(ServerFnError::new("Không tìm thấy tiệc này."));
    };
    Ok(EventDetail {
        id,
        contract_no: contract_no.unwrap_or_default(),
        revision,
        date: fmt(date),
        weekday: LABELS[date.weekday().num_days_from_monday() as usize].to_string(),
        slot,
        event_type,
        event_name,
        guide_info,
        setup_time,
        event_time,
        location,
        technical,
        updated_at,
        has_pdf,
        week: iso(date),
    })
}

/// GET /event/{id}/pdf: trả PDF gốc, chỉ cho người đã đăng nhập.
pub async fn pdf_handler(
    axum::extract::State(pool): axum::extract::State<PgPool>,
    axum::extract::Path(id): axum::extract::Path<i64>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::{http::{header, StatusCode}, response::IntoResponse};
    if !super::auth::session_ok(&pool, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match sqlx::query_scalar::<_, Option<Vec<u8>>>("SELECT pdf FROM events WHERE id = $1")
        .bind(id)
        .fetch_optional(&pool)
        .await
    {
        Ok(Some(Some(bytes))) => (
            [
                (header::CONTENT_TYPE, "application/pdf"),
                (header::CONTENT_DISPOSITION, "inline; filename=\"beo.pdf\""),
            ],
            bytes,
        )
            .into_response(),
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!("đọc PDF: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum UpsertResult {
    Inserted,
    Updated,
    /// Phiếu cũ hơn bản đã lưu nên bỏ qua.
    SkippedOlder,
}

/// Khóa nhận diện tiệc: số hợp đồng; nếu thiếu thì dùng ngày + giờ + vị trí.
pub fn event_key(b: &Beo) -> String {
    match &b.contract_no {
        Some(c) if !c.trim().is_empty() => c.trim().to_uppercase(),
        _ => format!(
            "nokey|{}|{}|{}",
            b.event_date,
            b.event_start.map(|t| t.format("%H:%M").to_string()).unwrap_or_default(),
            b.location.to_uppercase()
        ),
    }
}

pub fn slot_of(b: &Beo) -> i32 {
    let t: NaiveTime = b
        .event_start
        .or(b.setup_start)
        .unwrap_or_else(|| NaiveTime::from_hms_opt(11, 0, 0).unwrap());
    beo_parser::slot_for(t) as i32
}

/// Thêm mới, hoặc ghi đè nếu trùng số hợp đồng và phiếu mới có LẦN >= bản đã lưu.
pub async fn upsert(
    pool: &PgPool,
    b: &Beo,
    pdf: Option<&[u8]>,
) -> Result<UpsertResult, sqlx::Error> {
    let row: Option<(bool,)> = sqlx::query_as(
        "INSERT INTO events (event_key, contract_no, appendix_no, revision, event_date, slot, \
            event_type, event_name, guide_info, setup_time, event_time, event_start, event_end, \
            location, technical, pdf) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16) \
         ON CONFLICT (event_key) DO UPDATE SET \
            contract_no = EXCLUDED.contract_no, appendix_no = EXCLUDED.appendix_no, \
            revision = EXCLUDED.revision, event_date = EXCLUDED.event_date, slot = EXCLUDED.slot, \
            event_type = EXCLUDED.event_type, event_name = EXCLUDED.event_name, \
            guide_info = EXCLUDED.guide_info, setup_time = EXCLUDED.setup_time, \
            event_time = EXCLUDED.event_time, event_start = EXCLUDED.event_start, \
            event_end = EXCLUDED.event_end, location = EXCLUDED.location, \
            technical = EXCLUDED.technical, pdf = COALESCE(EXCLUDED.pdf, events.pdf), \
            updated_at = now() \
         WHERE events.revision <= EXCLUDED.revision \
         RETURNING (xmax = 0)",
    )
    .bind(event_key(b))
    .bind(&b.contract_no)
    .bind(&b.appendix_no)
    .bind(b.revision)
    .bind(b.event_date)
    .bind(slot_of(b))
    .bind(&b.event_type)
    .bind(&b.event_name)
    .bind(&b.guide_info)
    .bind(&b.setup_time)
    .bind(&b.event_time)
    .bind(b.event_start)
    .bind(b.event_end)
    .bind(&b.location)
    .bind(&b.technical)
    .bind(pdf)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some((true,)) => UpsertResult::Inserted,
        Some((false,)) => UpsertResult::Updated,
        None => UpsertResult::SkippedOlder,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beo(contract: Option<&str>) -> Beo {
        Beo {
            contract_no: contract.map(String::from),
            appendix_no: None,
            revision: 1,
            event_date: NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(),
            event_type: "HAPPY WEDDING".into(),
            event_name: String::new(),
            guide_info: String::new(),
            setup_time: String::new(),
            setup_start: None,
            event_time: String::new(),
            event_start: NaiveTime::from_hms_opt(18, 0, 0),
            event_end: None,
            location: "Felix 1".into(),
            technical: String::new(),
            warnings: vec![],
        }
    }

    #[test]
    fn key_prefers_contract() {
        assert_eq!(event_key(&beo(Some(" pe/261129/007 "))), "PE/261129/007");
        assert_eq!(event_key(&beo(None)), "nokey|2026-11-29|18:00|FELIX 1");
    }

    #[test]
    fn slot_defaults() {
        assert_eq!(slot_of(&beo(None)), 18);
    }

    #[test]
    fn week_clamp_and_nav() {
        // 2027 không có tuần 53
        assert_eq!(clamp_week(2027, 53), (2027, 52));
        // 2026 có tuần 53
        assert_eq!(clamp_week(2026, 53), (2026, 53));
        // 29/11/2026 là Chủ nhật tuần 48 (ISO)
        assert_eq!(iso(NaiveDate::from_ymd_opt(2026, 11, 29).unwrap()), (2026, 48));
    }
}

/// Kiểm thử tích hợp với database thật (cần DATABASE_URL và samples/beo-sample-29-11.pdf).
/// Chạy: cargo test -p event-visual --features ssr -- --ignored --nocapture
#[cfg(test)]
mod db_tests {
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn import_sample_and_override_by_revision() {
        let _ = dotenvy::dotenv();
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).connect(&url).await.unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/beo-sample-29-11.pdf");
        let bytes = std::fs::read(path).unwrap();
        let sample = beo_parser::parse_beo_pdf(&bytes).unwrap();
        assert_eq!(sample.revision, 3);

        // Dọn bản cũ của chính tiệc này để test lặp lại được.
        sqlx::query("DELETE FROM events WHERE event_key = $1")
            .bind(event_key(&sample)).execute(&pool).await.unwrap();

        assert_eq!(upsert(&pool, &sample, Some(bytes.as_slice())).await.unwrap(), UpsertResult::Inserted);

        // Phiếu LẦN 2 (cũ hơn lần 3 đã lưu) phải bị bỏ qua.
        let mut older = sample.clone();
        older.revision = 2;
        older.event_type = "BAN CU".into();
        assert_eq!(upsert(&pool, &older, Some(bytes.as_slice())).await.unwrap(), UpsertResult::SkippedOlder);

        // Phiếu LẦN 4 ghi đè, không tạo thêm dòng.
        let mut newer = sample.clone();
        newer.revision = 4;
        newer.event_name = "TEN MOI".into();
        assert_eq!(upsert(&pool, &newer, Some(bytes.as_slice())).await.unwrap(), UpsertResult::Updated);
        let (n, name, rev): (i64, String, i32) = sqlx::query_as(
            "SELECT count(*) OVER (), event_name, revision FROM events WHERE event_key = $1",
        ).bind(event_key(&sample)).fetch_one(&pool).await.unwrap();
        assert_eq!((n, name.as_str(), rev), (1, "TEN MOI", 4));

        // Tiệc khác hợp đồng, cùng ngày cùng giờ: thêm mới.
        let mut other = sample.clone();
        other.contract_no = Some("TEST/OTHER/001".into());
        assert_eq!(upsert(&pool, &other, Some(bytes.as_slice())).await.unwrap(), UpsertResult::Inserted);
        sqlx::query("DELETE FROM events WHERE event_key = 'TEST/OTHER/001'").execute(&pool).await.unwrap();

        // Cuối cùng nạp lại đúng dữ liệu thật (lần 3) để dùng thử trên web: lần 3 < 4 nên xóa trước.
        sqlx::query("DELETE FROM events WHERE event_key = $1").bind(event_key(&sample)).execute(&pool).await.unwrap();
        assert_eq!(upsert(&pool, &sample, Some(bytes.as_slice())).await.unwrap(), UpsertResult::Inserted);
        println!("OK: đã nạp phiếu 29/11 vào database");
    }
}

pub async fn get_stage(id: i64) -> Result<crate::api::StageView, ServerFnError> {
    use crate::api::{DimsDto, StageView};
    let e = get_event(id).await?;
    let plan = beo_parser::parse_stage(&e.technical);
    let dto = |d: beo_parser::Dims| DimsDto {
        width: d.width,
        length: d.length,
        height: d.height,
    };
    let title = if e.event_name.is_empty() {
        e.event_type.clone()
    } else {
        format!("{} · {}", e.event_type, e.event_name)
    };
    Ok(StageView {
        id: e.id,
        title,
        date: e.date,
        location: e.location,
        stage: plan.stage.map(dto),
        catwalk: plan.catwalk.map(dto),
        sources: plan.sources,
    })
}
// lấy thông tin từ google sheet banquet