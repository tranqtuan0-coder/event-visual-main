//! Phân tích phiếu đặt tiệc (BEO) của WP. VVK theo vị trí trên trang.

use crate::layout::{extract_items, Item};
use chrono::{NaiveDate, NaiveTime};
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Beo {
    /// Số hợp đồng dịch vụ, ví dụ "PE/261129/007" (khóa ghi đè).
    pub contract_no: Option<String>,
    /// Phụ lục hợp đồng, ví dụ "PE/261129/007 - 1".
    pub appendix_no: Option<String>,
    /// "PHIẾU ĐẶT TIỆC LẦN n" (mặc định 1 nếu không ghi).
    pub revision: i32,
    pub event_date: NaiveDate,
    pub event_type: String,
    /// Tên cô dâu chú rể / tên hội nghị / tên bé...
    pub event_name: String,
    pub guide_info: String,
    pub setup_time: String,
    pub setup_start: Option<NaiveTime>,
    pub event_time: String,
    pub event_start: Option<NaiveTime>,
    pub event_end: Option<NaiveTime>,
    pub location: String,
    pub technical: String,
    /// Những trường không đọc được (hiển thị cho admin sau khi quét).
    pub warnings: Vec<String>,
}

pub const SLOTS: [u32; 3] = [8, 11, 18];

/// Quy giờ bắt đầu về mốc gần nhất (8h / 11h / 18h). Cách đều thì chọn mốc sớm hơn.
pub fn slot_for(start: NaiveTime) -> u32 {
    use chrono::Timelike;
    let minutes = start.hour() as i32 * 60 + start.minute() as i32;
    let mut best = SLOTS[0];
    let mut best_d = i32::MAX;
    for s in SLOTS {
        let d = (minutes - s as i32 * 60).abs();
        if d < best_d {
            best_d = d;
            best = s;
        }
    }
    best
}

pub fn parse_beo_pdf(bytes: &[u8]) -> Result<Beo, String> {
    let items = extract_items(bytes)?;
    parse_items(&items)
}

fn norm(s: &str) -> String {
    s.to_uppercase()
}

fn find<'a>(items: &'a [Item], pred: impl Fn(&str) -> bool) -> Option<&'a Item> {
    items.iter().find(|i| pred(&norm(&i.text)))
}

fn center(i: &Item) -> f64 {
    (i.x0 + i.x1) / 2.0
}

/// Gom các đoạn cùng dòng (cùng y) thành chuỗi, sắp từ trên xuống.
fn lines_of(mut items: Vec<&Item>) -> Vec<(f64, f64, String)> {
    items.sort_by(|a, b| {
        b.y.partial_cmp(&a.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut out: Vec<(f64, f64, String)> = Vec::new();
    for it in items {
        match out.last_mut() {
            Some((y, x1, text)) if (*y - it.y).abs() < 2.5 => {
                text.push(' ');
                text.push_str(&it.text);
                *x1 = x1.max(it.x1);
            }
            _ => out.push((it.y, it.x1, it.text.clone())),
        }
    }
    out
}

pub fn parse_items(items: &[Item]) -> Result<Beo, String> {
    let mut warnings = Vec::new();

    // ---- Tiêu đề, hợp đồng, lần ----
    let re_rev = Regex::new(r"(?i)PHIẾU\s+ĐẶT\s+TIỆC\s+LẦN\s*(\d+)").unwrap();
    let re_contract = Regex::new(r"(?i)Hợp\s+đồng\s+dịch\s+vụ\s+số\s*:?\s*(\S+)").unwrap();
    let re_appendix =
        Regex::new(r"(?i)Phụ\s+lục\s+hợp\s+đồng\s+số\s*:?\s*(.+)$").unwrap();
    let mut revision = 1;
    let mut contract_no = None;
    let mut appendix_no = None;
    for it in items {
        if let Some(c) = re_rev.captures(&it.text) {
            revision = c[1].parse().unwrap_or(1);
        }
        if let Some(c) = re_contract.captures(&it.text) {
            contract_no = Some(c[1].trim().to_string());
        }
        if let Some(c) = re_appendix.captures(&it.text) {
            appendix_no = Some(c[1].trim().to_string());
        }
    }
    if contract_no.is_none() {
        warnings.push("Không đọc được số hợp đồng dịch vụ".into());
    }

    // ---- Ngày ----
    let re_date = Regex::new(r"(\d{1,2})/(\d{1,2})/(\d{4})").unwrap();
    let to_date = |s: &str| -> Option<NaiveDate> {
        let c = re_date.captures(s)?;
        NaiveDate::from_ymd_opt(c[3].parse().ok()?, c[2].parse().ok()?, c[1].parse().ok()?)
    };
    let date_label = items.iter().find(|i| norm(&i.text) == "NGÀY");
    let mut event_date = date_label.and_then(|l| {
        items
            .iter()
            .filter(|i| i.page == l.page && (i.y - l.y).abs() < 8.0 && i.x0 > l.x1)
            .find_map(|i| to_date(&i.text))
    });
    if event_date.is_none() {
        event_date = items
            .iter()
            .filter(|i| !norm(&i.text).contains("XUẤT"))
            .find_map(|i| to_date(&i.text));
    }
    let event_date = event_date.ok_or("Không đọc được ngày tổ chức")?;

    // Dòng tiêu đề của hàng THỜI GIAN / VỊ TRÍ: chặn dưới của ô loại hình + hướng dẫn.
    let hdr_y = items
        .iter()
        .filter(|i| {
            date_label.map(|d| d.page == i.page).unwrap_or(true)
                && (norm(&i.text) == "VỊ TRÍ" || norm(&i.text) == "THỜI GIAN")
        })
        .map(|i| i.y)
        .fold(f64::MIN, f64::max);

    // ---- Loại hình sự kiện + tên + thông tin hướng dẫn ----
    // Ba thứ này nằm liền nhau trong một cột bên phải: dòng đầu là loại hình, tiếp theo là tên,
    // từ dòng "Nhà trai / Ông / Bà / Ba CR: ..." trở đi là thông tin hướng dẫn.
    let mut event_type = String::new();
    let mut event_name = String::new();
    let mut guide_info = String::new();
    if let Some(l) = find(items, |t| t.starts_with("LOẠI HÌNH SỰ")) {
        let thr = l.x1 + 20.0;
        let lower = if hdr_y > f64::MIN { hdr_y + 6.0 } else { l.y - 80.0 };
        let upper = date_label
            .filter(|d| d.page == l.page)
            .map(|d| d.y - 3.0)
            .unwrap_or(l.y + 20.0);
        let col: Vec<&Item> = items
            .iter()
            .filter(|i| i.page == l.page && i.x0 > thr && i.y > lower && i.y < upper)
            .collect();
        let mut lines: Vec<String> = lines_of(col)
            .into_iter()
            .map(|(_, _, t)| t)
            .filter(|t| !(re_date.is_match(t) && !t.chars().any(|c| c.is_alphabetic())))
            .collect();
        if !lines.is_empty() {
            event_type = lines.remove(0);
        }
        let mut name_lines = Vec::new();
        while !lines.is_empty() && name_lines.len() < 2 && !is_family_line(&lines[0]) {
            name_lines.push(lines.remove(0));
        }
        event_name = name_lines.join(" ");
        guide_info = lines
            .into_iter()
            .filter(|t| !t.trim_start().starts_with("--"))
            .collect::<Vec<_>>()
            .join("\n");
    }
    if event_type.is_empty() {
        warnings.push("Không đọc được loại hình sự kiện".into());
    }

    // ---- Thời gian set up và sự kiện ----
    let re_time = Regex::new(r"(?i)(\d{1,2})\s*(?:h|:|giờ)\s*(\d{2})?").unwrap();
    let times_in = |s: &str| -> Vec<NaiveTime> {
        re_time
            .captures_iter(s)
            .filter_map(|c| {
                let h: u32 = c[1].parse().ok()?;
                let m: u32 = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
                NaiveTime::from_hms_opt(h, m, 0)
            })
            .collect()
    };
    // Giá trị nằm dưới nhãn, trên dòng tiêu đề "KHÁCH ĐẢM BẢO" của hàng kế tiếp.
    let value_floor = |label: &Item| -> f64 {
        let g = items
            .iter()
            .filter(|i| {
                i.page == label.page
                    && i.y < label.y - 5.0
                    && (norm(&i.text).starts_with("KHÁCH ĐẢM") || norm(&i.text).starts_with("KHÁCH DỰ"))
            })
            .map(|i| i.y)
            .fold(f64::MIN, f64::max);
        if g > f64::MIN {
            g + 6.0
        } else {
            label.y - 30.0
        }
    };
    let column_text = |label: &Item, half_width: f64| -> String {
        let floor = value_floor(label);
        let col: Vec<&Item> = items
            .iter()
            .filter(|i| {
                i.page == label.page
                    && i.y < label.y - 3.0
                    && i.y > floor
                    && (center(i) - center(label)).abs() < half_width
            })
            .collect();
        lines_of(col)
            .into_iter()
            .map(|(_, _, t)| t)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let setup_label = items.iter().find(|i| norm(&i.text) == "SET UP");
    let event_label = items
        .iter()
        .find(|i| norm(&i.text).starts_with("SỰ KIỆN") && i.text.chars().count() < 12);
    let setup_time = setup_label.map(|l| column_text(l, 30.0)).unwrap_or_default();
    let event_time = event_label.map(|l| column_text(l, 30.0)).unwrap_or_default();
    let setup_start = times_in(&setup_time).first().copied();
    let ev_times = times_in(&event_time);
    let event_start = ev_times.first().copied();
    let event_end = ev_times.get(1).copied();
    if event_start.is_none() {
        warnings.push("Không đọc được giờ bắt đầu sự kiện".into());
    }
    if setup_time.trim().is_empty() {
        warnings.push("Không đọc được giờ set up".into());
    }

    // ---- Vị trí ----
    let mut location = String::new();
    if let Some(l) = items.iter().find(|i| norm(&i.text) == "VỊ TRÍ") {
        location = column_text(l, 45.0);
    }
    if location.is_empty() {
        warnings.push("Không đọc được vị trí".into());
    }

    // ---- Kỹ thuật ----
    let technical = section_lines(items, "KỸ THUẬT")
        .map(|g| join_wrapped(&g))
        .unwrap_or_default();
    if technical.is_empty() {
        warnings.push("Không đọc được mục kỹ thuật".into());
    }


    Ok(Beo {
        contract_no,
        appendix_no,
        revision,
        event_date,
        event_type,
        event_name,
        guide_info,
        setup_time,
        setup_start,
        event_time,
        event_start,
        event_end,
        location,
        technical,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_round_to_nearest() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        assert_eq!(slot_for(t(10, 0)), 11);
        assert_eq!(slot_for(t(12, 0)), 11);
        assert_eq!(slot_for(t(9, 0)), 8);
        assert_eq!(slot_for(t(18, 0)), 18);
        assert_eq!(slot_for(t(17, 0)), 18);
        assert_eq!(slot_for(t(9, 30)), 8);
    }

    #[test]
    fn sample_29_11() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/beo-sample-29-11.pdf");
        let Ok(bytes) = std::fs::read(&p) else {
            eprintln!("bỏ qua: không có file mẫu");
            return;
        };
        let b = parse_beo_pdf(&bytes).unwrap();
        println!("{}", serde_json::to_string_pretty(&b).unwrap());
        assert_eq!(b.event_date, NaiveDate::from_ymd_opt(2026, 11, 29).unwrap());
        assert_eq!(b.contract_no.as_deref(), Some("PE/261129/007"));
        assert_eq!(b.revision, 3);
        assert_eq!(b.event_type, "HAPPY WEDDING");
        assert_eq!(b.event_name, "DŨ PHONG & KIM NGỌC");
        assert_eq!(b.location, "FELIX 1 - 4 LINES");
        assert_eq!(b.setup_start, NaiveTime::from_hms_opt(13, 0, 0));
        assert_eq!(b.event_start, NaiveTime::from_hms_opt(18, 0, 0));
        assert_eq!(b.event_end, NaiveTime::from_hms_opt(22, 0, 0));
        assert!(b.guide_info.contains("Ba CR: LƯU QUẢNG ĐỨC"));
        assert!(b.guide_info.contains("Dì CD: TRẦN THỊ NGỌC TRÂM"));
        assert!(!b.guide_info.contains("DŨ PHONG"));
        assert!(b.technical.contains("Âm thanh tiêu chuẩn Personal."));
        assert!(b.technical.contains("Gia đình mang DJ từ ngoài vào."));
        assert!(!b.technical.contains("Xuất hóa đơn"));
        assert!(!b.technical.contains("Xem phần thực đơn"));
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    }
}

/// Dòng thuộc khối thông tin gia đình (không phải tên sự kiện)?
fn is_family_line(t: &str) -> bool {
    let t = t.trim();
    if t.starts_with("--") || t.contains(':') || t.to_lowercase().contains("báo sau") {
        return true;
    }
    let first = t
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(':')
        .to_lowercase();
    matches!(
        first.as_str(),
        "nhà" | "ông" | "bà" | "ba" | "bố" | "mẹ" | "cha" | "dì" | "cậu"
    )
}

/// Lấy các dòng nội dung của một mục (theo nhãn ở cột trái, ví dụ "KỸ THUẬT").
///
/// Các mục nằm sát nhau nên không tách được bằng khoảng trống. Nhưng nhãn luôn nằm giữa theo chiều
/// dọc của khối nội dung của nó, nên đi từ trên xuống: khối của nhãn thứ i kéo dài từ dòng cao nhất
/// còn lại đến vị trí đối xứng của dòng đó qua nhãn.
fn section_lines(items: &[Item], label: &str) -> Option<Vec<(f64, f64, String)>> {
    let target = items.iter().find(|i| {
        let n = norm(&i.text);
        n == label || (n.starts_with(label) && n.chars().count() < label.chars().count() + 3)
    })?;
    let page_items: Vec<&Item> = items.iter().filter(|i| i.page == target.page).collect();
    let min_x = page_items.iter().map(|i| i.x0).fold(f64::MAX, f64::min);
    let (label_items, content): (Vec<&Item>, Vec<&Item>) =
        page_items.into_iter().partition(|i| i.x0 < min_x + 6.0);
    // Chỉ giữ cột nội dung bên trái; bỏ các khối ở cột phải (thực đơn, "GHI CHÚ"...).
    let content_x0 = content.iter().map(|i| i.x0).fold(f64::MAX, f64::min);
    let content: Vec<&Item> = content.into_iter().filter(|i| i.x0 <= content_x0 + 150.0).collect();

    // Nhãn 2 dòng (vd "THÔNG TIN KHÁCH" / "HÀNG") gộp thành một, lấy y trung bình.
    let mut ys: Vec<(f64, usize, String)> = Vec::new(); // (tổng y, số dòng, chữ)
    let mut sorted = label_items;
    sorted.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal));
    for it in sorted {
        match ys.last_mut() {
            Some((sum, n, text)) if (*sum / *n as f64 - it.y).abs() < 12.0 => {
                *sum += it.y;
                *n += 1;
                text.push(' ');
                text.push_str(&norm(&it.text));
            }
            _ => ys.push((it.y, 1, norm(&it.text))),
        }
    }
    let labels: Vec<(f64, String)> = ys.into_iter().map(|(s, n, t)| (s / n as f64, t)).collect();

    let lines = lines_of(content);
    let mut start = 0;
    for (y, text) in &labels {
        let top = lines.get(start).map(|l| l.0).unwrap_or(*y);
        let d_up = (top - *y).max(0.0);
        let lower = *y - d_up - 4.0;
        let mut end = start;
        while end < lines.len() && lines[end].0 >= lower {
            end += 1;
        }
        if text.starts_with(label) {
            return Some(lines[start..end].to_vec());
        }
        start = end;
    }
    None
}

/// Ghép các dòng bị ngắt do hết chiều rộng ô thành một dòng; mỗi gạch đầu dòng là một dòng riêng.
fn join_wrapped(g: &[(f64, f64, String)]) -> String {
    let max_x1 = g.iter().map(|l| l.1).fold(0.0, f64::max);
    let mut out: Vec<String> = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    for (y, x1, text) in g {
        let cont = match prev {
            Some((py, px1)) => {
                !text.starts_with('-')
                    && !text.starts_with('+')
                    && !text.starts_with('*')
                    && !text.starts_with('=')
                    && py - y <= 12.0
                    && px1 >= max_x1 - 30.0
            }
            None => false,
        };
        if cont {
            if let Some(last) = out.last_mut() {
                last.push(' ');
                last.push_str(text);
            }
        } else {
            out.push(text.clone());
        }
        prev = Some((*y, *x1));
    }
    out.join("\n")
}
