//! Quét hộp thư MDaemon qua POP3 (thủ công, do admin bấm nút).
//!
//! - Chỉ tải mail có tiêu đề chứa `MAIL_SUBJECT_PREFIX` (mặc định `[beo.np.vvk]`).
//! - Chỉ lấy file PDF đính kèm có tên chứa "WP.VVK" hoặc "W.VVK" (bỏ khoảng trắng, không phân biệt hoa thường).
//! - Không bao giờ gửi lệnh DELE, nên mail vẫn còn trên server.
//! - POP3 không có cờ "đã đọc": ta nhớ UIDL các mail đã kiểm tra trong bảng `processed_mails`,
//!   lần sau chỉ xét mail mới. Với mail lạ chỉ lấy tiêu đề (TOP) trước, tiêu đề khớp mới tải đủ (RETR).

use super::{events, internal, pool};
use crate::api::ScanReport;
use chrono::{Duration, NaiveDate, Utc};
use leptos::prelude::ServerFnError;
use mail_parser::MimeHeaders;
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::OnceLock;
use std::time::Duration as StdDuration;

#[derive(Clone, Copy, PartialEq)]
enum Tls {
    /// TLS ngay từ đầu (cổng 995).
    Ssl,
    /// Nâng cấp bằng lệnh STLS (cổng 110).
    StartTls,
    /// Không mã hóa (chỉ nên dùng trong mạng nội bộ).
    None,
}

struct Config {
    host: String,
    port: u16,
    tls: Tls,
    user: String,
    password: String,
    subject_prefix: String,
    accept_invalid_certs: bool,
    initial_days: i64,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn config() -> Result<Config, ServerFnError> {
    let need = |k: &str| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| ServerFnError::new(format!("Chưa cấu hình {k} trên server.")))
    };
    let tls = match env_or("MAIL_TLS", "ssl").to_lowercase().as_str() {
        "starttls" | "stls" => Tls::StartTls,
        "none" | "plain" => Tls::None,
        _ => Tls::Ssl,
    };
    let default_port = if tls == Tls::Ssl { "995" } else { "110" };
    Ok(Config {
        host: need("MAIL_HOST")?,
        port: env_or("MAIL_PORT", default_port).parse().unwrap_or(995),
        tls,
        user: need("MAIL_USER")?,
        password: need("MAIL_PASSWORD")?,
        subject_prefix: env_or("MAIL_SUBJECT_PREFIX", "[beo.np.vvk]"),
        accept_invalid_certs: matches!(
            env_or("MAIL_ACCEPT_INVALID_CERTS", "false").to_lowercase().as_str(),
            "true" | "1" | "yes"
        ),
        initial_days: env_or("MAIL_INITIAL_SINCE_DAYS", "7").parse().unwrap_or(7),
    })
}

// ------------------------------------------------------------ POP3 tối giản

trait Stream: Read + Write {}

fn handshake<S: Read + Write + 'static>(
    tls: &native_tls::TlsConnector,
    host: &str,
    s: S,
) -> Result<Box<dyn Stream>, String> {
    match tls.connect(host, s) {
        Ok(t) => Ok(Box::new(t)),
        Err(native_tls::HandshakeError::Failure(e)) => Err(format!("bắt tay TLS thất bại: {e}")),
        Err(native_tls::HandshakeError::WouldBlock(_)) => Err("bắt tay TLS bị chặn".into()),
    }
}
impl<T: Read + Write> Stream for T {}

struct Pop3 {
    r: BufReader<Box<dyn Stream>>,
}

const MAX_MAIL_BYTES: usize = 40 * 1024 * 1024;

impl Pop3 {
    fn connect(cfg: &Config) -> Result<Self, String> {
        let fail = |e: String| format!("Không kết nối được mail server ({}:{}): {e}", cfg.host, cfg.port);
        let addr = (cfg.host.as_str(), cfg.port)
            .to_socket_addrs()
            .map_err(|e| fail(e.to_string()))?
            .next()
            .ok_or_else(|| fail("không phân giải được địa chỉ".into()))?;
        let tcp = TcpStream::connect_timeout(&addr, StdDuration::from_secs(20))
            .map_err(|e| fail(e.to_string()))?;
        tcp.set_read_timeout(Some(StdDuration::from_secs(60))).ok();
        tcp.set_write_timeout(Some(StdDuration::from_secs(60))).ok();

        let tls = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(cfg.accept_invalid_certs)
            .danger_accept_invalid_hostnames(cfg.accept_invalid_certs)
            .build()
            .map_err(|e| format!("Lỗi TLS: {e}"))?;

        let stream: Box<dyn Stream> = if cfg.tls == Tls::Ssl {
            handshake(&tls, &cfg.host, tcp).map_err(|e| fail(e))?
        } else {
            Box::new(tcp)
        };
        let mut p = Pop3 {
            r: BufReader::new(stream),
        };
        p.status().map_err(|e| fail(e))?; // lời chào của server

        if cfg.tls == Tls::StartTls {
            p.cmd("STLS").map_err(|e| format!("Server không hỗ trợ STLS: {e}"))?;
            let inner = p.r.into_inner();
            let upgraded = handshake(&tls, &cfg.host, inner).map_err(|e| fail(e))?;
            p = Pop3 {
                r: BufReader::new(upgraded),
            };
        }
        p.cmd(&format!("USER {}", cfg.user))
            .map_err(|e| format!("Đăng nhập mail thất bại: {e}"))?;
        p.cmd(&format!("PASS {}", cfg.password))
            .map_err(|e| format!("Đăng nhập mail thất bại (server trả lời: {e}). Kiểm tra MAIL_USER, MAIL_PASSWORD và quyền POP3 của tài khoản."))?;
        Ok(p)
    }

    /// Đọc dòng trạng thái; trả phần sau "+OK".
    fn status(&mut self) -> Result<String, String> {
        let mut line = String::new();
        let n = self.r.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("kết nối bị ngắt".into());
        }
        let line = line.trim_end();
        match line.strip_prefix("+OK") {
            Some(rest) => Ok(rest.trim().to_string()),
            None => Err(line.trim_start_matches("-ERR").trim().to_string()),
        }
    }

    fn cmd(&mut self, c: &str) -> Result<String, String> {
        let w = self.r.get_mut();
        w.write_all(c.as_bytes()).map_err(|e| e.to_string())?;
        w.write_all(b"\r\n").map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())?;
        self.status()
    }

    /// Đọc phần thân nhiều dòng đến dòng ".", bỏ byte-stuffing.
    fn multiline(&mut self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        loop {
            let mut line = Vec::new();
            let n = self.r.read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("kết nối bị ngắt giữa chừng".into());
            }
            if line == b".\r\n" || line == b".\n" {
                break;
            }
            if line.starts_with(b"..") {
                line.remove(0);
            }
            out.extend_from_slice(&line);
            if out.len() > MAX_MAIL_BYTES {
                return Err("mail quá lớn".into());
            }
        }
        Ok(out)
    }

    fn uidl(&mut self) -> Result<Vec<(u32, String)>, String> {
        self.cmd("UIDL").map_err(|e| format!("UIDL: {e}"))?;
        let body = self.multiline()?;
        Ok(String::from_utf8_lossy(&body)
            .lines()
            .filter_map(|l| {
                let (n, id) = l.trim().split_once(' ')?;
                Some((n.parse().ok()?, id.trim().to_string()))
            })
            .collect())
    }

    fn top_headers(&mut self, n: u32) -> Result<Vec<u8>, String> {
        self.cmd(&format!("TOP {n} 0"))?;
        self.multiline()
    }

    fn retr(&mut self, n: u32) -> Result<Vec<u8>, String> {
        self.cmd(&format!("RETR {n}"))?;
        self.multiline()
    }

    fn quit(mut self) {
        let _ = self.cmd("QUIT");
    }
}

// ------------------------------------------------------------ lọc mail / PDF

/// Tên file PDF của phiếu BEO: chứa "WP.VVK" hoặc "W.VVK".
pub fn is_beo_filename(name: &str) -> bool {
    let n: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    n.ends_with(".pdf") && (n.contains("wp.vvk") || n.contains("w.vvk"))
}

fn subject_matches(subject: &str, prefix: &str) -> bool {
    subject.to_lowercase().contains(&prefix.to_lowercase())
}

struct FoundMail {
    subject: String,
    pdfs: Vec<(String, Vec<u8>)>,
}

struct Fetched {
    mails: Vec<FoundMail>,
    /// UIDL đã kiểm tra xong, sẽ được ghi nhớ để lần sau bỏ qua.
    checked: Vec<String>,
    notes: Vec<String>,
}

fn fetch_blocking(
    cfg: &Config,
    known: HashSet<String>,
    forced_since: Option<NaiveDate>,
    only_new: bool,
) -> Result<Fetched, String> {
    let mut pop = Pop3::connect(cfg)?;
    // Luôn QUIT (kể cả khi lỗi) để server nhả khóa hộp thư.
    let res = read_mailbox(&mut pop, cfg, known, forced_since, only_new);
    pop.quit();
    res
}

fn read_mailbox(
    pop: &mut Pop3,
    cfg: &Config,
    known: HashSet<String>,
    forced_since: Option<NaiveDate>,
    // true: vẫn giới hạn theo ngày nhưng bỏ qua mail đã xử lý (nút làm mới).
    only_new: bool,
) -> Result<Fetched, String> {
    let list = pop.uidl()?;
    // Chưa có mốc nào: chỉ xét mail trong N ngày gần đây.
    let floor = forced_since.or_else(|| {
        known
            .is_empty()
            .then(|| Utc::now().date_naive() - Duration::days(cfg.initial_days))
    });

    let mut out = Fetched {
        mails: Vec::new(),
        checked: Vec::new(),
        notes: Vec::new(),
    };
    for (n, uidl) in list {
        if (forced_since.is_none() || only_new) && known.contains(&uidl) {
            continue;
        }
        let head_raw = match pop.top_headers(n) {
            Ok(h) => h,
            Err(e) => {
                out.notes.push(format!("Mail #{n}: không đọc được tiêu đề: {e}"));
                continue;
            }
        };
        let parser = mail_parser::MessageParser::default();
        let Some(head) = parser.parse(&head_raw) else {
            out.checked.push(uidl);
            continue;
        };
        let subject = head.subject().unwrap_or("").to_string();
        if !subject_matches(&subject, &cfg.subject_prefix) {
            out.checked.push(uidl);
            continue;
        }
        if let (Some(floor), Some(d)) = (floor, head.date()) {
            let sent = NaiveDate::from_ymd_opt(d.year as i32, d.month as u32, d.day as u32);
            if sent.map(|s| s < floor).unwrap_or(false) {
                // Làm mới 3 ngày không được đánh dấu mail cũ là đã xử lý, để quét đầy đủ sau vẫn thấy.
                if !only_new {
                    out.checked.push(uidl);
                }
                continue;
            }
        }
        let raw = match pop.retr(n) {
            Ok(r) => r,
            Err(e) => {
                out.notes.push(format!("Mail \"{subject}\": không tải được: {e}"));
                continue; // không ghi nhớ, lần sau thử lại
            }
        };
        let Some(msg) = parser.parse(&raw) else {
            out.notes.push(format!("Mail \"{subject}\": không đọc được cấu trúc mail."));
            out.checked.push(uidl);
            continue;
        };
        let mut pdfs = Vec::new();
        for part in msg.attachments() {
            let name = part.attachment_name().unwrap_or("").to_string();
            if is_beo_filename(&name) {
                pdfs.push((name, part.contents().to_vec()));
            }
        }
        out.checked.push(uidl);
        out.mails.push(FoundMail { subject, pdfs });
    }
    Ok(out)
}

fn scan_lock() -> &'static tokio::sync::Mutex<()> {
    static L: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    L.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// Quét mail từ ngày `since` (YYYY-MM-DD, rỗng = chỉ mail mới).
/// `recent_days`: thay `since` bằng "N ngày gần đây" và chỉ lấy mail chưa xử lý.
pub async fn scan(since: String, recent_days: Option<i64>) -> Result<ScanReport, ServerFnError> {
    let Ok(_guard) = scan_lock().try_lock() else {
        return Err(ServerFnError::new("Đang có một lần quét khác chạy, vui lòng đợi."));
    };
    let cfg = config()?;
    let pool = pool();

    let only_new = recent_days.is_some();
    let since = since.trim();
    let forced: Option<NaiveDate> = if let Some(n) = recent_days {
        Some(Utc::now().date_naive() - Duration::days(n))
    } else if since.is_empty() {
        None
    } else {
        Some(
            NaiveDate::parse_from_str(since, "%Y-%m-%d")
                .map_err(|_| ServerFnError::new("Ngày không hợp lệ."))?,
        )
    };

    let known: HashSet<String> = sqlx::query_scalar::<_, String>("SELECT uidl FROM processed_mails")
        .fetch_all(&pool)
        .await
        .map_err(internal)?
        .into_iter()
        .collect();

    let fetched = tokio::task::spawn_blocking(move || fetch_blocking(&cfg, known, forced, only_new))
        .await
        .map_err(internal)?
        .map_err(|e| {
            tracing::error!("quét mail: {e}");
            ServerFnError::new(e)
        })?;

    let mut report = ScanReport {
        mails_found: fetched.mails.len() as i32,
        messages: fetched.notes.clone(),
        ..Default::default()
    };

    for mail in &fetched.mails {
        if mail.pdfs.is_empty() {
            report.messages.push(format!(
                "Mail \"{}\": không có PDF nào mang tên WP.VVK / W.VVK.",
                mail.subject
            ));
        }
        for (name, bytes) in &mail.pdfs {
            report.pdfs_read += 1;
            let owned = bytes.clone();
            let parsed = tokio::task::spawn_blocking(move || beo_parser::parse_beo_pdf(&owned))
                .await
                .map_err(internal)?;
            let beo = match parsed {
                Ok(b) => b,
                Err(e) => {
                    report.messages.push(format!("{name}: {e}"));
                    continue;
                }
            };
            for w in &beo.warnings {
                report.messages.push(format!("{name}: {w}"));
            }
            match events::upsert(&pool, &beo, Some(bytes.as_slice())).await {
                Ok(events::UpsertResult::Inserted) => report.inserted += 1,
                Ok(events::UpsertResult::Updated) => report.updated += 1,
                Ok(events::UpsertResult::SkippedOlder) => {
                    report.skipped_older += 1;
                    report.messages.push(format!(
                        "{name}: bỏ qua vì đã lưu phiếu có LẦN cao hơn ({}).",
                        beo.contract_no.clone().unwrap_or_default()
                    ));
                }
                Err(e) => {
                    tracing::error!("lưu sự kiện: {e}");
                    report.messages.push(format!("{name}: lỗi khi lưu vào cơ sở dữ liệu."));
                }
            }
        }
    }

    // Ghi nhớ các mail đã kiểm tra để lần sau chỉ xét mail mới.
    if !fetched.checked.is_empty() {
        sqlx::query(
            "INSERT INTO processed_mails (uidl) SELECT * FROM UNNEST($1::text[]) \
             ON CONFLICT (uidl) DO NOTHING",
        )
        .bind(&fetched.checked)
        .execute(&pool)
        .await
        .map_err(internal)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_filter() {
        assert!(is_beo_filename("WP. VVK - BEO 03 - DŨ PHONG & KIM NGỌC - 29.11.2026 - FELIX 1 - 18H - NP.pdf"));
        assert!(is_beo_filename("W.VVK - BEO 01.PDF"));
        assert!(!is_beo_filename("Agenda.pdf"));
        assert!(!is_beo_filename("Layout WP.VVK.docx"));
    }

    #[test]
    fn subject_filter() {
        assert!(subject_matches("[BEO.NP.VVK] Phiếu đặt tiệc lần 3", "[beo.np.vvk]"));
        assert!(!subject_matches("Re: báo giá", "[beo.np.vvk]"));
    }
}

#[cfg(test)]
mod pop3_tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const MATCH_MAIL: &str = "From: a@x\r\nSubject: [beo.np.vvk] Phieu dat tiec lan 3\r\nDate: Sat, 28 Nov 2026 17:14:35 +0700\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"B\"\r\n\r\n--B\r\nContent-Type: text/plain\r\n\r\nxin chao\r\n..dong bat dau bang cham\r\n--B\r\nContent-Type: application/pdf; name=\"WP. VVK - BEO 03.pdf\"\r\nContent-Disposition: attachment; filename=\"WP. VVK - BEO 03.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--B\r\nContent-Type: application/pdf; name=\"Agenda.pdf\"\r\nContent-Disposition: attachment; filename=\"Agenda.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nd29ybGQ=\r\n--B--\r\n";
    const OTHER_MAIL: &str = "From: b@x\r\nSubject: Re: bao gia\r\nDate: Sat, 28 Nov 2026 10:00:00 +0700\r\n\r\nnoi dung\r\n";

    /// Server POP3 giả: ghi lại các lệnh nhận được.
    fn fake_server(log: Arc<Mutex<Vec<String>>>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            s.write_all(b"+OK fake POP3 ready\r\n").unwrap();
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                let line = line.trim().to_string();
                log.lock().unwrap().push(line.clone());
                let up = line.to_uppercase();
                let stuff = |m: &str| m.replace("\r\n.", "\r\n..");
                if up.starts_with("USER") || up.starts_with("PASS") {
                    s.write_all(b"+OK\r\n").unwrap();
                } else if up == "UIDL" {
                    s.write_all(b"+OK\r\n1 uid-other\r\n2 uid-match\r\n.\r\n").unwrap();
                } else if up == "TOP 1 0" {
                    let h = OTHER_MAIL.split("\r\n\r\n").next().unwrap();
                    s.write_all(format!("+OK\r\n{h}\r\n\r\n.\r\n").as_bytes()).unwrap();
                } else if up == "TOP 2 0" {
                    let h = MATCH_MAIL.split("\r\n\r\n").next().unwrap();
                    s.write_all(format!("+OK\r\n{h}\r\n\r\n.\r\n").as_bytes()).unwrap();
                } else if up == "RETR 2" {
                    s.write_all(format!("+OK\r\n{}.\r\n", stuff(MATCH_MAIL)).as_bytes()).unwrap();
                } else if up == "QUIT" {
                    s.write_all(b"+OK bye\r\n").unwrap();
                    break;
                } else {
                    s.write_all(b"-ERR unknown\r\n").unwrap();
                }
            }
        });
        port
    }

    fn cfg(port: u16) -> Config {
        Config {
            host: "127.0.0.1".into(),
            port,
            tls: Tls::None,
            user: "u".into(),
            password: "p".into(),
            subject_prefix: "[beo.np.vvk]".into(),
            accept_invalid_certs: false,
            initial_days: 36500,
        }
    }

    #[test]
    fn fetches_only_matching_mail_and_pdf() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let port = fake_server(log.clone());
        let got = fetch_blocking(&cfg(port), HashSet::new(), None, false).unwrap();
        assert_eq!(got.mails.len(), 1);
        assert_eq!(got.mails[0].pdfs.len(), 1, "chỉ lấy PDF WP.VVK, bỏ Agenda.pdf");
        assert_eq!(got.mails[0].pdfs[0].1, b"hello");
        assert_eq!(got.checked.len(), 2);
        let cmds = log.lock().unwrap().clone();
        assert!(!cmds.iter().any(|c| c == "RETR 1"), "mail không liên quan không được tải đủ");
        assert!(!cmds.iter().any(|c| c.to_uppercase().starts_with("DELE")));
    }

    #[test]
    fn skips_known_mail() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let port = fake_server(log.clone());
        let known: HashSet<String> = ["uid-other".to_string(), "uid-match".to_string()].into();
        let got = fetch_blocking(&cfg(port), known, None, false).unwrap();
        assert!(got.mails.is_empty());
        let cmds = log.lock().unwrap().clone();
        assert!(!cmds.iter().any(|c| c.to_uppercase().starts_with("TOP") || c.to_uppercase().starts_with("RETR")));
    }
}

/// Công cụ dev: tải các PDF BEO từ mail về samples/mail/ để kiểm thử parser.
/// Chạy: cargo test -p event-visual --features ssr download_samples -- --ignored --nocapture
#[cfg(test)]
mod dev_tools {
    use super::*;

    #[test]
    #[ignore]
    fn download_samples() {
        let _ = dotenvy::dotenv();
        let cfg = config().map_err(|e| e.to_string()).unwrap();
        let since = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        let got = fetch_blocking(&cfg, HashSet::new(), Some(since), false).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/mail");
        std::fs::create_dir_all(&dir).unwrap();
        let mut i = 0;
        for m in got.mails {
            for (_, bytes) in m.pdfs {
                i += 1;
                std::fs::write(dir.join(format!("{i:02}.pdf")), bytes).unwrap();
            }
        }
        println!("đã lưu {i} PDF vào samples/mail");
    }
}
