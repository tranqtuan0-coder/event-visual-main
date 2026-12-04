# EVENT//VISUAL

Web app Rust full-stack (Leptos + Axum + Postgres/Neon) theme anime cyberpunk.
Lấy phiếu đặt tiệc PDF (WP.VVK) từ mail MDaemon, đọc dữ liệu, lưu vào database và hiển thị lịch tuần.

## Tính năng

- **Quét mail thủ công** (admin bấm nút ở trang *Quản trị*): POP3, chỉ mail có tiêu đề `[beo.np.vvk]`,
  chỉ lấy PDF có tên chứa `WP.VVK` hoặc `W.VVK`. Không xóa mail trên server; chỉ xét mail mới từ lần quét trước (nhớ theo UIDL).
- **Trích xuất**: ngày, loại hình sự kiện, tên (cô dâu chú rể / hội nghị / tên bé), thông tin hướng dẫn,
  giờ set up, giờ sự kiện, vị trí, kỹ thuật. PDF gốc được lưu trong database để xem lại ở trang chi tiết (tiệc nhập trước đó cần quét lại từ ngày cần xem mới có PDF).
- **Ghi đè**: khóa là *Hợp đồng dịch vụ số*. Phiếu "LẦN n" mới (n ≥ lần đã lưu) ghi đè bản cũ;
  phiếu có lần thấp hơn bị bỏ qua. Tiệc khác hợp đồng (cùng ngày, khác giờ/vị trí) được thêm mới.
- **Lịch tuần**: hàng Sáng / Chiều (tiệc bắt đầu trước ~14h30 vào Sáng, sau đó vào Chiều). Admin có nút "LÀM MỚI" cạnh "HÔM NAY" để quét mail mới trong 3 ngày gần đây.
  Bấm vào tiệc để xem chi tiết.
- **Bảo mật**: đăng nhập bắt buộc, tối đa 20 tài khoản do admin tạo, mật khẩu argon2, phiên cookie HttpOnly,
  khóa 10 phút sau 5 lần sai, mọi truy vấn dữ liệu đều kiểm tra phiên ở server.

## Chạy trên máy

Yêu cầu: Rust, `rustup target add wasm32-unknown-unknown`, `cargo install --locked cargo-leptos`.

```powershell
Copy-Item .env.example .env   # rồi điền DATABASE_URL (Neon), ADMIN_*, MAIL_*
cargo leptos watch            # mở http://127.0.0.1:3000
```

Lần chạy đầu sẽ tự chạy migration và tạo admin từ `ADMIN_USERNAME` / `ADMIN_PASSWORD` (chỉ khi chưa có user nào).
Đừng commit `.env`; mật khẩu mail và database chỉ nằm trong `.env` hoặc biến môi trường của Render.

Kiểm tra parser trên một PDF: `cargo run -p beo-parser --bin dump -- file.pdf` (in text kèm tọa độ),
`cargo test -p beo-parser -- --nocapture` (chạy trên `samples/beo-sample-29-11.pdf`, thư mục `samples/` không đưa lên git).

## Deploy Render (free) + Neon

1. Neon: tạo project, copy *Connection string* (có `sslmode=require`) vào biến `DATABASE_URL`.
2. Render build trực tiếp từ repo bằng `Dockerfile` (không cần GitHub Actions). Cách nhanh nhất là dùng
   Blueprint: *New → Blueprint*, chọn repo, Render đọc `render.yaml` rồi hỏi các biến bí mật
   (`DATABASE_URL`, `ADMIN_*`, `MAIL_*`; các biến này không nằm trong git). Health check path: `/healthz`.
   Muốn làm tay: *New → Web Service → Docker*, nhánh `main`, đặt biến như `.env.example` với `COOKIE_SECURE=true`.
3. Mail server phải mở POP3 ra internet (nên dùng cổng 995/SSL).

Gói free của Render có ~512 MB RAM; build Rust + WASM rất nặng nên `Dockerfile` đã giảm tải (1 tiến trình,
không LTO). Nếu build vẫn báo hết bộ nhớ (out of memory), tạm nâng service lên gói Starter để build rồi hạ lại.
Service free tự ngủ khi không có truy cập; lần mở đầu sẽ chậm vài chục giây.

## Giới hạn đã biết

- Parser đọc theo vị trí trên trang, được viết và kiểm thử trên đúng mẫu BEO ngày 29.11.2026.
  Nếu phiếu khác bố cục, các trường không đọc được sẽ hiện trong báo cáo sau khi quét.
- Mục Kỹ thuật chỉ đọc trong cùng một trang; nếu dài tràn sang trang kế sẽ bị cắt.
