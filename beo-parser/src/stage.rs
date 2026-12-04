//! Đọc kích thước sân khấu và catwalk (lối đi) từ mục Kỹ thuật.
//!
//! Các cách viết gặp trong phiếu thật: "7m2 x 3m6", "6m x 3m6 x 0.6m", "7,2m x 3,6m",
//! "9,6 x 3,6 x 0,6m". Số thứ ba (nếu có) là chiều cao.

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dims {
    /// Chiều rộng (mét): cạnh dài của sân khấu, cạnh ngắn của catwalk.
    pub width: f64,
    /// Chiều sâu của sân khấu / chiều dài của catwalk (mét).
    pub length: f64,
    /// Chiều cao (mét), nếu phiếu có ghi.
    pub height: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StagePlan {
    pub stage: Option<Dims>,
    pub catwalk: Option<Dims>,
    /// Các dòng nguồn trong phiếu đã dùng để suy ra kích thước (để người xem đối chiếu).
    pub sources: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Stage,
    Catwalk,
}

/// "7m2" -> 7.2, "7,2" -> 7.2, "6" -> 6.0
fn to_meters(token: &str) -> Option<f64> {
    token
        .to_lowercase()
        .replace('m', ".")
        .replace(',', ".")
        .parse()
        .ok()
}

pub fn parse_stage(technical: &str) -> StagePlan {
    let num = r"\d+(?:m\d+|[.,]\d+)?";
    let tuple = Regex::new(&format!(
        r"(?i)({num})\s*m?(?:\s*[x×*]\s*({num})\s*m?)+"
    ))
    .unwrap();
    let one = Regex::new(num).unwrap();
    let skip_words = ["backdrop", "phông", "màn", "truss", "đèn", "hoa "];

    let mut plan = StagePlan::default();
    for line in technical.lines() {
        let lower = line.to_lowercase();
        // Vị trí các từ khóa trong dòng (theo byte của bản lowercase; `lower` và `line` có thể
        // khác độ dài với vài ký tự đặc biệt nên chỉ dùng `lower` cho cả hai việc).
        let mut keys: Vec<(usize, Kind)> = Vec::new();
        for (kw, kind) in [
            ("sân khấu", Kind::Stage),
            ("catwalk", Kind::Catwalk),
            ("lối đi", Kind::Catwalk),
        ] {
            for (pos, _) in lower.match_indices(kw) {
                keys.push((pos, kind));
            }
        }
        keys.sort_by_key(|k| k.0);
        for m in tuple.find_iter(&lower) {
            // Từ khóa gần nhất đứng trước dãy kích thước.
            let Some(&(kpos, kind)) = keys.iter().rev().find(|k| k.0 < m.start()) else {
                continue;
            };
            if kind == Kind::Stage && skip_words.iter().any(|w| lower[..kpos].contains(w)) {
                continue;
            }
            let nums: Vec<f64> = one
                .find_iter(m.as_str())
                .filter_map(|t| to_meters(t.as_str()))
                .filter(|v| (0.05..=80.0).contains(v))
                .collect();
            if nums.len() < 2 {
                continue;
            }
            let (a, b) = (nums[0], nums[1]);
            let height = nums.get(2).copied();
            let (slot, dims) = match kind {
                Kind::Stage => (
                    &mut plan.stage,
                    Dims { width: a.max(b), length: a.min(b), height },
                ),
                Kind::Catwalk => (
                    &mut plan.catwalk,
                    Dims { width: a.min(b), length: a.max(b), height },
                ),
            };
            if slot.is_none() {
                *slot = Some(dims);
                plan.sources.push(line.trim().to_string());
            }
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(w: f64, l: f64, h: Option<f64>) -> Option<Dims> {
        Some(Dims { width: w, length: l, height: h })
    }

    #[test]
    fn style_m_notation() {
        let p = parse_stage(
            "- Sân khấu nâu do WP. VVK thi công: 7m2 x 3m6.\n- Lối đi nâu do WP. VVK thi công: 2m4 x 9m6.",
        );
        assert_eq!(p.stage, d(7.2, 3.6, None));
        assert_eq!(p.catwalk, d(2.4, 9.6, None));
        assert_eq!(p.sources.len(), 2);
    }

    #[test]
    fn with_height() {
        let p = parse_stage("- Sân khấu: 6m x 3m6 x 0.6m\n- Catwalk: 2m4 x 7m2 x 0.4m");
        assert_eq!(p.stage, d(6.0, 3.6, Some(0.6)));
        assert_eq!(p.catwalk, d(2.4, 7.2, Some(0.4)));
    }

    #[test]
    fn comma_decimals() {
        let p = parse_stage(
            "- Sân khấu: 7,2m x 3,6m - Sàn nâu tiêu chuẩn;\n- Catwalk: 2,4m x 4,8m - Sàn nâu tiêu chuẩn;",
        );
        assert_eq!(p.stage, d(7.2, 3.6, None));
        assert_eq!(p.catwalk, d(2.4, 4.8, None));
    }

    #[test]
    fn plain_numbers_and_floor() {
        let p = parse_stage(
            "- Sàn sân khấu + cover hiflex trắng 9,6 x 3,6 x 0,6m\n- Sàn catwalk + covver hiflex trắng 2,4 x 7,2 x 0,15m",
        );
        assert_eq!(p.stage, d(9.6, 3.6, Some(0.6)));
        assert_eq!(p.catwalk, d(2.4, 7.2, Some(0.15)));
    }

    #[test]
    fn ignores_unrelated_lines() {
        let p = parse_stage(
            "- Màn sao cover 1 mặt sân khấu 24m\n- Bọc đen sàn sân khấu - catwalk\n- Backdrop sân khấu 6m x 3m\nHệ thống âm thanh",
        );
        assert_eq!(p.stage, None);
        assert_eq!(p.catwalk, None);
    }

    #[test]
    fn two_items_on_one_line() {
        let p = parse_stage("Sân khấu 7,2 x 3,6 + catwalk 2,4 x 4,8");
        assert_eq!(p.stage, d(7.2, 3.6, None));
        assert_eq!(p.catwalk, d(2.4, 4.8, None));
    }
}
