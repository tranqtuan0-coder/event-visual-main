use crate::api::*;
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::components::{Redirect, Route, Router, Routes, A};
use leptos_router::hooks::{use_params_map, use_query_map};
use leptos_router::path;

/// Giao diện mặc định là sáng. Chạy trong <head> để trang tối không bị nháy sáng khi tải.
const THEME_JS: &str = r#"
try { if (localStorage.getItem('theme') === 'dark') document.documentElement.dataset.theme = 'dark' } catch (e) {}
document.addEventListener('click', function (e) {
  if (!e.target.closest('.theme-toggle')) return;
  var d = document.documentElement, dark = d.dataset.theme !== 'dark';
  if (dark) d.dataset.theme = 'dark'; else delete d.dataset.theme;
  try { localStorage.setItem('theme', dark ? 'dark' : 'light') } catch (e) {}
});
"#;

#[component]
fn ThemeToggle() -> impl IntoView {
    // Chữ trên nút do CSS chọn theo data-theme.
    view! {
        <button type="button" class="btn ghost theme-toggle" aria-label="Đổi giao diện sáng/tối">
            <span class="to-dark">"☾ TỐI"</span>
            <span class="to-light">"☀ SÁNG"</span>
        </button>
    }
}

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="vi">
            <head>
                <meta charset="utf-8"/>
                <script inner_html=THEME_JS></script>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <link rel="preconnect" href="https://fonts.googleapis.com"/>
                <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin=""/>
                <link
                    rel="stylesheet"
                    href="https://fonts.googleapis.com/css2?family=Chakra+Petch:wght@400;600;700&family=JetBrains+Mono:wght@400;600&display=swap"
                />
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Stylesheet id="leptos" href="/pkg/ev-app.css"/>
        // Thay đổi hiển thị tên khi gửi đường link, ví dụ: "Thử nghiệm · Lịch tiệc" thay vì "Lịch tiệc".
        <Title text="Thử nghiệm · Lịch tiệc"/>
        <div class="scanlines"></div>
        <Router>
            <Routes fallback=|| view! { <NotFound/> }>
                <Route path=path!("/") view=HomePage/>
                <Route path=path!("/event/:id") view=EventPage/>
                <Route path=path!("/event/:id/stage") view=StageScreen/>
                <Route path=path!("/admin") view=AdminPage/>
                <Route path=path!("/banquet") view=BanquetPage/>
                <Route path=path!("/login") view=LoginPage/>
                //<Route path=path!("/lich-bao-tri") view=lichbaotriPage/> khi nào viết xong thì bỏ comment  

            </Routes>
        </Router>
    }
}

fn err_text(e: &ServerFnError) -> String {
    match e {
        ServerFnError::ServerError(m) => m.clone(),
        other => other.to_string(),
    }
}

#[component]
fn NotFound() -> impl IntoView {
    view! {
        <div class="center-wrap">
            <div class="panel">
                <h1 class="glitch" data-text="404">"404"</h1>
                <p>"Tín hiệu bị mất. Trang này không tồn tại."</p>
                <A href="/">"« Về lịch tiệc"</A>
            </div>
        </div>
    }
}

/// Trang chỉ cho người đã đăng nhập (và tùy chọn: chỉ admin).
#[component]
fn Protected(#[prop(optional)] admin: bool, children: ChildrenFn) -> impl IntoView {
    let user = Resource::new(|| (), |_| current_user());
    // Sau `await` trong Suspend, ngữ cảnh Leptos (pool DB...) không còn; phải vào lại đúng Owner
    // trước khi dựng view con, nếu không các Resource bên trong sẽ không truy cập được ngữ cảnh.
    let owner = Owner::current().expect("Protected phải nằm trong một Owner");
    view! {
        <Suspense fallback=|| view! { <p class="loading">"ĐANG KẾT NỐI…"</p> }>
            {move || {
                let children = children.clone();
                let owner = owner.clone();
                Suspend::new(async move {
                    match user.await {
                        Ok(Some(u)) if admin && !u.is_admin => {
                            owner
                                .with(|| {
                                    view! {
                                        <Header user=u/>
                                        <div class="page">
                                            <p class="error">"Bạn không có quyền truy cập trang này."</p>
                                        </div>
                                    }
                                        .into_any()
                                })
                        }
                        Ok(Some(u)) => {
                            owner
                                .with(|| {
                                    // Các trang con đọc quyền admin qua use_context::<UserInfo>().
                                    provide_context(u.clone());
                                    view! {
                                        <Header user=u/>
                                        <div class="page">{children()}</div>
                                    }
                                        .into_any()
                                })
                        }
                        Ok(None) => view! { <Redirect path="/login"/> }.into_any(),
                        Err(e) => {
                            view! { <p class="error">{err_text(&e)}</p> }.into_any()
                        }
                    }
                })
            }}
        </Suspense>
    }
}

#[component]
fn Header(user: UserInfo) -> impl IntoView {
    let logout = ServerAction::<Logout>::new();
    view! {
        <header class="topbar">
            <A href="/" attr:class="brand">
                <span class="brand-mark">"◢◤"</span>
                "EVENT"
                <span class="slash">"//"</span>
                "VISUAL"
            </A>
            <nav>
            // Thêm các trang mới vào đây. ví dụ Lịch bảo trì...// thêm trang mới là LỊCH BẢO TRÌ. mỗi lần thêm trang là phải thêm #[component]
                <A href="/">"LỊCH"</A>
                <A href="/banquet">"BANQUET"</A>
                {user.is_admin.then(|| view! { <A href="/admin">"QUẢN TRỊ"</A> })}
            </nav>
            <div class="who">
                <ThemeToggle/>
                <span class="user-tag">{user.username.clone()}</span>
                <ActionForm action=logout>
                    <button type="submit" class="btn ghost">"THOÁT"</button>
                </ActionForm>
            </div>
        </header>
    }
}

// ---------------------------------------------------------------- Đăng nhập

#[component]
fn LoginPage() -> impl IntoView {
    let login = ServerAction::<Login>::new();
    let error = move || {
        login
            .value()
            .get()
            .and_then(|r| r.err())
            .map(|e| err_text(&e))
    };
    view! {
        <div class="center-wrap">
            <div class="panel login">
                <h1 class="glitch" data-text="EVENT//VISUAL">"EVENT//VISUAL"</h1>
                <p class="sub">"NEURAL LINK · TRUY CẬP NỘI BỘ"</p>
                <ThemeToggle/>
                <ActionForm action=login attr:class="form">
                    <label>
                        "TÊN ĐĂNG NHẬP"
                        <input
                            type="text"
                            name="username"
                            autocomplete="username"
                            required
                            autofocus
                        />
                    </label>
                    <label>
                        "MẬT KHẨU"
                        <input
                            type="password"
                            name="password"
                            autocomplete="current-password"
                            required
                        />
                    </label>
                    <button type="submit" class="btn" disabled=move || login.pending().get()>
                        {move || if login.pending().get() { "ĐANG XÁC THỰC…" } else { "ĐĂNG NHẬP" }}
                    </button>
                    {move || error().map(|e| view! { <p class="error">{e}</p> })}
                </ActionForm>
            </div>
        </div>
    }
}

// ---------------------------------------------------------------- Lịch tuần

#[component]
fn HomePage() -> impl IntoView {
    let query = use_query_map();
    let refresh = ServerAction::<RefreshMail>::new();
    let data = Resource::new(
        move || {
            let q = query.get();
            (
                q.get("y").and_then(|v| v.parse::<i32>().ok()),
                q.get("w").and_then(|v| v.parse::<u32>().ok()),
                // Quét mail xong thì nạp lại lịch.
                refresh.version().get(),
            )
        },
        |(y, w, _)| load_week(y, w),
    );
    view! {
        <Protected>
            <Transition fallback=|| view! { <p class="loading">"ĐANG TẢI LỊCH…"</p> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(w) => view! { <WeekPage w refresh/> }.into_any(),
                        Err(e) => view! { <p class="error">{err_text(&e)}</p> }.into_any(),
                    }
                })}
            </Transition>
        </Protected>
    }
}

/// Hàng Sáng gồm các khung 8h và 11h cũ; hàng Chiều là khung 18h.
const ROWS: [(&str, &str, &[i32]); 2] = [("SÁNG", "am", &[8, 11]), ("CHIỀU", "pm", &[18])];

fn slot_label(slot: i32) -> &'static str {
    if slot <= 11 { "SÁNG" } else { "CHIỀU" }
}

#[component]
fn WeekPage(w: WeekView, refresh: ServerAction<RefreshMail>) -> impl IntoView {
    let link = |(y, wk): (i32, u32)| format!("/?y={y}&w={wk}");
    let is_admin = use_context::<UserInfo>().map(|u| u.is_admin).unwrap_or(false);
    let refresh_msg = move || {
        refresh.value().get().map(|r| match r {
            Ok(r) => format!(
                "Mail 3 ngày: {} mới, {} cập nhật, {} bỏ qua{}",
                r.inserted,
                r.updated,
                r.skipped_older,
                r.messages.first().map(|m| format!(" · {m}")).unwrap_or_default()
            ),
            Err(e) => err_text(&e),
        })
    };
    let body = ROWS
        .iter()
        .map(|&(row_label, row_class, slots)| {
            let per_day: Vec<Vec<EventSummary>> = w
                .days
                .iter()
                .map(|d| {
                    w.events
                        .iter()
                        .filter(|e| e.date == d.date && slots.contains(&e.slot))
                        .cloned()
                        .collect()
                })
                .collect();
            let n = per_day.iter().map(|v| v.len()).max().unwrap_or(0).max(1);
            (0..n)
                .map(|r| {
                    let cells = per_day
                        .iter()
                        .zip(w.days.iter())
                        .map(|(evs, d)| {
                            let today = if d.date == w.today { " today" } else { "" };
                            match evs.get(r) {
                                Some(e) => {
                                    let href = format!("/event/{}", e.id);
                                    let (ty, name,loc) = (e.event_type.clone(), e.event_name.clone(), e.location.clone());
                                    view! {
                                        <td class=format!("cell has{today}")>
                                            <A href=href attr:class="chip">
                                                <span class="chip-type">{ty}</span>
                                                <span class="chip-name">{name}</span>
                                                <span class="chip-loc">{loc}</span>
                                            </A>
                                        </td>
                                    }
                                    .into_any()
                                }
                                None => view! { <td class=format!("cell{today}")></td> }.into_any(),
                            }
                        })
                        .collect_view();
                    view! {
                        <tr class=row_class>
                            {(r == 0)
                                .then(|| {
                                    view! { <th class="slot" rowspan=n>{row_label}</th> }
                                })} {cells}
                        </tr>
                    }
                })
                .collect_view()
        })
        .collect_view();

    let heads = w
        .days
        .iter()
        .map(|d| {
            let today = if d.date == w.today { "today" } else { "" };
            view! {
                <th class=today>
                    <span class="dow">{d.label.clone()}</span>
                    <span class="dmy">{d.display.clone()}</span>
                </th>
            }
        })
        .collect_view();

    view! {
        <div class="toolbar">
            <div class="pager">
                <A href=link(w.prev_week) attr:class="btn" attr:aria-label="Tuần trước">"◀"</A>
                <span class="pager-label">{format!("TUẦN {}", w.week)}</span>
                <A href=link(w.next_week) attr:class="btn" attr:aria-label="Tuần sau">"▶"</A>
            </div>
            <div class="pager">
                <A href=link(w.prev_year) attr:class="btn" attr:aria-label="Năm trước">"◀"</A>
                <span class="pager-label">{format!("NĂM {}", w.year)}</span>
                <A href=link(w.next_year) attr:class="btn" attr:aria-label="Năm sau">"▶"</A>
            </div>
            <A href="/" attr:class="btn ghost">"HÔM NAY"</A>
            {is_admin
                .then(|| {
                    view! {
                        <ActionForm action=refresh>
                            <button
                                type="submit"
                                class="btn ghost"
                                title="Quét mail mới trong 3 ngày gần đây"
                                disabled=move || refresh.pending().get()
                            >
                                {move || {
                                    if refresh.pending().get() { "ĐANG QUÉT…" } else { "⟳ LÀM MỚI" }
                                }}
                            </button>
                        </ActionForm>
                    }
                })}
        </div>
        {move || refresh_msg().map(|m| view! { <p class="meta">{m}</p> })}
        <div class="table-wrap">
            <table class="week">
                <thead>
                    <tr>
                        <th class="corner">"BUỔI"</th>
                        {heads}
                    </tr>
                </thead>
                <tbody>{body}</tbody>
            </table>
        </div>
    }
}

// ---------------------------------------------------------------- Chi tiết tiệc

#[component]
fn EventPage() -> impl IntoView {
    let params = use_params_map();
    let ev = Resource::new(
        move || params.read().get("id").and_then(|s| s.parse::<i64>().ok()),
        |id| async move {
            match id {
                Some(id) => get_event(id).await,
                None => Err(ServerFnError::new("Mã tiệc không hợp lệ.")),
            }
        },
    );
    view! {
        <Protected>
            <Suspense fallback=|| view! { <p class="loading">"ĐANG TẢI…"</p> }>
                {move || Suspend::new(async move {
                    match ev.await {
                        Ok(e) => view! { <EventView e/> }.into_any(),
                        Err(e) => {
                            view! {
                                <p class="error">{err_text(&e)}</p>
                                <A href="/">"« Về lịch tiệc"</A>
                            }
                                .into_any()
                        }
                    }
                })}
            </Suspense>
        </Protected>
    }
}

#[component]
fn Field(
    label: &'static str,
    value: String,
    #[prop(optional)] block: bool,
    /// Nút ở góc phải tiêu đề: (đường dẫn, chữ trên nút).
    #[prop(optional)]
    action: Option<(String, String)>,
) -> impl IntoView {
    let empty = value.trim().is_empty();
    view! {
        <section class=if block { "field block" } else { "field" }>
            <div class="field-head">
                <h3>{label}</h3>
                {action
                    .map(|(href, text)| {
                        view! {
                            <A href=href attr:class="btn sim">
                                {text}
                            </A>
                        }
                    })}
            </div>
            <div class="val">
                {if empty { "—".to_string() } else { value }}
            </div>
        </section>
    }
}

#[component]
fn EventView(e: EventDetail) -> impl IntoView {
    let back = format!("/?y={}&w={}", e.week.0, e.week.1);
    let title = if e.event_name.is_empty() {
        e.event_type.clone()
    } else {
        format!("{} · {}", e.event_type, e.event_name)
    };
    view! {
        <A href=back attr:class="back">"« QUAY LẠI LỊCH"</A>
        <div class="detail-head">
            <p class="eyebrow">{format!("{} · {} · {}", e.weekday, e.date, slot_label(e.slot))}</p>
            <h1 class="glitch" data-text=title.clone()>{title.clone()}</h1>
            {if e.has_pdf {
                view! {
                    <a class="btn sim" href=format!("/event/{}/pdf", e.id) target="_blank" rel="noopener">
                        "XEM PDF PHIẾU ▸"
                    </a>
                }
                    .into_any()
            } else {
                view! {
                    <p class="meta">
                        "Chưa có PDF cho tiệc này. Admin quét lại từ ngày cần xem (trang Quản trị) để lưu PDF."
                    </p>
                }
                    .into_any()
            }}
        </div>
        <div class="grid">
            <Field label="NGÀY" value=format!("{}, {}", e.weekday, e.date)/>
            <Field label="LOẠI HÌNH SỰ KIỆN" value=e.event_type.clone()/>
            <Field label="TÊN" value=e.event_name.clone()/>
            <Field label="VỊ TRÍ" value=e.location.clone()/>
            <Field label="GIỜ SET UP" value=e.setup_time.clone()/>
            <Field label="GIỜ SỰ KIỆN" value=e.event_time.clone()/>
            <Field label="THÔNG TIN HƯỚNG DẪN" value=e.guide_info.clone() block=true/>
            <Field
                label="KỸ THUẬT"
                value=e.technical.clone()
                block=true
                action=(format!("/event/{}/stage", e.id), "MÔ PHỎNG SÂN KHẤU ▸".to_string())
            />
        </div>
        <p class="meta">
            {format!(
                "Hợp đồng {} · Phiếu đặt tiệc lần {} · Cập nhật {}",
                if e.contract_no.is_empty() { "—" } else { &e.contract_no },
                e.revision,
                e.updated_at,
            )}
        </p>
    }
}

// ---------------------------------------------------------------- Quản trị

#[component]
fn AdminPage() -> impl IntoView {
    view! {
        <Protected admin=true>
            <ScanPanel/>
            <UsersPanel/>
        </Protected>
    }
}

#[component]
fn ScanPanel() -> impl IntoView {
    let scan = ServerAction::<ScanMail>::new();
    view! {
        <section class="panel">
            <h2>"QUÉT MAIL"</h2>
            <p class="hint">
                "Lấy mail mới có tiêu đề [beo.np.vvk], đọc PDF WP.VVK và lưu vào cơ sở dữ liệu. "
                "Để trống ngày để chỉ lấy mail mới từ lần quét trước."
            </p>
            <ActionForm action=scan attr:class="form row">
                <label>
                    "QUÉT LẠI TỪ NGÀY (TÙY CHỌN)"
                    <input type="date" name="since"/>
                </label>
                <button type="submit" class="btn" disabled=move || scan.pending().get()>
                    {move || if scan.pending().get() { "ĐANG QUÉT…" } else { "QUÉT NGAY" }}
                </button>
            </ActionForm>
            {move || {
                scan.value()
                    .get()
                    .map(|r| match r {
                        Ok(rep) => {
                            view! {
                                <div class="report">
                                    <p>
                                        {format!(
                                            "Mail tìm thấy: {} · PDF đã đọc: {} · Thêm mới: {} · Ghi đè: {} · Bỏ qua (phiếu cũ hơn): {}",
                                            rep.mails_found,
                                            rep.pdfs_read,
                                            rep.inserted,
                                            rep.updated,
                                            rep.skipped_older,
                                        )}
                                    </p>
                                    <ul>
                                        {rep
                                            .messages
                                            .iter()
                                            .map(|m| view! { <li>{m.clone()}</li> })
                                            .collect_view()}
                                    </ul>
                                </div>
                            }
                                .into_any()
                        }
                        Err(e) => view! { <p class="error">{err_text(&e)}</p> }.into_any(),
                    })
            }}
        </section>
    }
}

#[component]
fn UsersPanel() -> impl IntoView {
    let create = ServerAction::<CreateUser>::new();
    let delete = ServerAction::<DeleteUser>::new();
    let reset = ServerAction::<ResetPassword>::new();
    let users = Resource::new(
        move || (create.version().get(), delete.version().get(), reset.version().get()),
        |_| list_users(),
    );
    let action_error = move || {
        let mut msgs: Vec<String> = Vec::new();
        if let Some(Err(e)) = create.value().get() {
            msgs.push(err_text(&e));
        }
        if let Some(Err(e)) = delete.value().get() {
            msgs.push(err_text(&e));
        }
        if let Some(Err(e)) = reset.value().get() {
            msgs.push(err_text(&e));
        }
        msgs
    };
    view! {
        <section class="panel">
            <h2>"TÀI KHOẢN NỘI BỘ (TỐI ĐA 20)"</h2>
            <ActionForm action=create attr:class="form row">
                <label>
                    "TÊN ĐĂNG NHẬP"
                    <input type="text" name="username" required autocomplete="off"/>
                </label>
                <label>
                    "MẬT KHẨU (≥ 8 KÝ TỰ)"
                    <input type="password" name="password" required autocomplete="new-password"/>
                </label>
                <label>
                    "QUYỀN"
                    <select name="role">
                        <option value="viewer">"Chỉ xem"</option>
                        <option value="admin">"Admin"</option>
                    </select>
                </label>
                <button type="submit" class="btn">"TẠO TÀI KHOẢN"</button>
            </ActionForm>
            {move || {
                action_error().into_iter().map(|m| view! { <p class="error">{m}</p> }).collect_view()
            }}
            <Suspense fallback=|| view! { <p class="loading">"ĐANG TẢI…"</p> }>
                {move || Suspend::new(async move {
                    match users.await {
                        Ok(list) => {
                            view! {
                                <table class="users">
                                    <thead>
                                        <tr>
                                            <th>"TÀI KHOẢN"</th>
                                            <th>"QUYỀN"</th>
                                            <th>"ĐẶT LẠI MẬT KHẨU"</th>
                                            <th></th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {list
                                            .into_iter()
                                            .map(|u| {
                                                view! {
                                                    <tr>
                                                        <td>{u.username.clone()}</td>
                                                        <td>{if u.is_admin { "Admin" } else { "Chỉ xem" }}</td>
                                                        <td>
                                                            <ActionForm action=reset attr:class="inline">
                                                                <input type="hidden" name="id" value=u.id.to_string()/>
                                                                <input
                                                                    type="password"
                                                                    name="password"
                                                                    placeholder="mật khẩu mới"
                                                                    required
                                                                    autocomplete="new-password"
                                                                />
                                                                <button type="submit" class="btn ghost">"ĐẶT"</button>
                                                            </ActionForm>
                                                        </td>
                                                        <td>
                                                            <ActionForm action=delete attr:class="inline">
                                                                <input type="hidden" name="id" value=u.id.to_string()/>
                                                                <button type="submit" class="btn danger">"XÓA"</button>
                                                            </ActionForm>
                                                        </td>
                                                    </tr>
                                                }
                                            })
                                            .collect_view()}
                                    </tbody>
                                </table>
                            }
                                .into_any()
                        }
                        Err(e) => view! { <p class="error">{err_text(&e)}</p> }.into_any(),
                    }
                })}
            </Suspense>
        </section>
    }
}

// ---------------------------------------------------------------- Mô phỏng sân khấu

/// 7.2 -> "7,2 m"; 6.0 -> "6 m"; 0.15 -> "0,15 m"
fn fm(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{} m", s.replace('.', ","))
}

#[component]
fn StageScreen() -> impl IntoView {
    let params = use_params_map();
    let data = Resource::new(
        move || params.read().get("id").and_then(|s| s.parse::<i64>().ok()),
        |id| async move {
            match id {
                Some(id) => get_stage(id).await,
                None => Err(ServerFnError::new("Mã tiệc không hợp lệ.")),
            }
        },
    );
    view! {
        <Protected>
            <Suspense fallback=|| view! { <p class="loading">"ĐANG DỰNG MÔ HÌNH…"</p> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(v) => view! { <StageBody v/> }.into_any(),
                        Err(e) => {
                            view! {
                                <p class="error">{err_text(&e)}</p>
                                <A href="/">"« Về lịch tiệc"</A>
                            }
                                .into_any()
                        }
                    }
                })}
            </Suspense>
        </Protected>
    }
}

#[component]
fn StageBody(v: StageView) -> impl IntoView {
    let back = format!("/event/{}", v.id);
    let found = v.stage.is_some() || v.catwalk.is_some();
    let chip = |name: &'static str, d: Option<DimsDto>| {
        d.map(|d| {
            let h = d.height.map(|h| format!(" · cao {}", fm(h))).unwrap_or_default();
            view! {
                <li>
                    <b>{name}</b>
                    {format!(": {} × {}{}", fm(d.width), fm(d.length), h)}
                </li>
            }
        })
    };
    view! {
        <A href=back attr:class="back">"« QUAY LẠI CHI TIẾT TIỆC"</A>
        <div class="detail-head">
            <p class="eyebrow">
                {format!("MÔ PHỎNG SÂN KHẤU · {} · {}", v.date, v.location)}
            </p>
            <h1 class="glitch" data-text=v.title.clone()>{v.title.clone()}</h1>
        </div>
        {if found {
            view! {
                <div class="stage-wrap">
                    <StageDrawing stage=v.stage catwalk=v.catwalk/>
                </div>
                <ul class="spec">
                    {chip("Sân khấu", v.stage)} {chip("Catwalk / lối đi", v.catwalk)}
                </ul>
            }
                .into_any()
        } else {
            view! {
                <p class="error">
                    "Không tìm thấy kích thước sân khấu / catwalk trong mục Kỹ thuật của phiếu này."
                </p>
            }
                .into_any()
        }}
        {(!v.sources.is_empty())
            .then(|| {
                view! {
                    <section class="field block">
                        <div class="field-head">
                            <h3>"DÒNG TRONG PHIẾU DÙNG ĐỂ VẼ"</h3>
                        </div>
                        <div class="val">{v.sources.join("\n")}</div>
                    </section>
                }
            })}
        <p class="meta">
            "Sơ đồ nhìn từ trên xuống, vẽ theo tỉ lệ từ số liệu đọc tự động trong phiếu; "
            "sân khấu rộng = cạnh dài, catwalk đặt giữa trục sân khấu. Không phải bản vẽ thi công."
        </p>
    }
}

#[component]
fn HDim(x1: f64, x2: f64, y: f64, label: String) -> impl IntoView {
    let mid = (x1 + x2) / 2.0;
    view! {
        <g class="dim">
            <line x1=x1 y1=y x2=x2 y2=y/>
            <line x1=x1 y1=y - 6.0 x2=x1 y2=y + 6.0/>
            <line x1=x2 y1=y - 6.0 x2=x2 y2=y + 6.0/>
            <text x=mid y=y - 9.0 text-anchor="middle">{label}</text>
        </g>
    }
}

#[component]
fn VDim(x: f64, y1: f64, y2: f64, label: String, #[prop(optional)] right: bool) -> impl IntoView {
    let mid = (y1 + y2) / 2.0;
    let (tx, anchor) = if right { (x + 10.0, "start") } else { (x - 10.0, "end") };
    view! {
        <g class="dim">
            <line x1=x y1=y1 x2=x y2=y2/>
            <line x1=x - 6.0 y1=y1 x2=x + 6.0 y2=y1/>
            <line x1=x - 6.0 y1=y2 x2=x + 6.0 y2=y2/>
            <text x=tx y=mid + 4.0 text-anchor=anchor>{label}</text>
        </g>
    }
}

#[component]
fn StageDrawing(stage: Option<DimsDto>, catwalk: Option<DimsDto>) -> impl IntoView {
    let (sw, sd) = stage.map(|s| (s.width, s.length)).unwrap_or((0.0, 0.0));
    let (cw, cl) = catwalk.map(|c| (c.width, c.length)).unwrap_or((0.0, 0.0));
    let wm = sw.max(cw).max(1.0);
    let hm = (sd + cl).max(1.0);
    let s = (720.0 / wm).min(400.0 / hm).clamp(6.0, 80.0);
    let (ml, mr, mt, mb) = (120.0, 120.0, 90.0, 100.0);
    let vw = wm * s + ml + mr;
    let vh = hm * s + mt + mb;
    let cx = ml + wm * s / 2.0;
    let left = cx - wm * s / 2.0;
    let right = cx + wm * s / 2.0;
    let bottom = mt + hm * s;

    // Lưới 1 m (2 m nếu sân khấu rất rộng) để người xem cảm nhận tỉ lệ.
    let step = if wm > 24.0 { 2.4 } else { 1.2 };
    let mut grid: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut gx = 0.0;
    while gx <= wm + 1e-6 {
        grid.push((left + gx * s, mt, left + gx * s, bottom));
        gx += step;
    }
    let mut gy = 0.0;
    while gy <= hm + 1e-6 {
        grid.push((left, mt + gy * s, right, mt + gy * s));
        gy += step;
    }
    let grid = grid
        .into_iter()
        .map(|(x1, y1, x2, y2)| view! { <line x1=x1 y1=y1 x2=x2 y2=y2/> })
        .collect_view();

    let stage_view = stage.map(|d| {
        let (x, w, h) = (cx - d.width * s / 2.0, d.width * s, d.length * s);
        view! {
            <g>
                <rect class="st-stage" x=x y=mt width=w height=h/>
                <text class="st-name" x=cx y=mt + h / 2.0 text-anchor="middle">"SÂN KHẤU"</text>
                <text class="st-size" x=cx y=mt + h / 2.0 + 20.0 text-anchor="middle">
                    {format!("{} × {}", fm(d.width), fm(d.length))}
                </text>
                <HDim x1=x x2=x + w y=mt - 22.0 label=fm(d.width)/>
                <VDim x=left - 24.0 y1=mt y2=mt + h label=fm(d.length)/>
            </g>
        }
    });
    let catwalk_view = catwalk.map(|d| {
        let (x, w, h) = (cx - d.width * s / 2.0, d.width * s, d.length * s);
        let y0 = mt + sd * s;
        view! {
            <g>
                <rect class="st-catwalk" x=x y=y0 width=w height=h/>
                <text class="st-name" x=cx y=y0 + h / 2.0 text-anchor="middle">"CATWALK"</text>
                <text class="st-size" x=cx y=y0 + h / 2.0 + 20.0 text-anchor="middle">
                    {format!("{} × {}", fm(d.width), fm(d.length))}
                </text>
                <HDim x1=x x2=x + w y=bottom + 28.0 label=fm(d.width)/>
                <VDim x=right + 24.0 y1=y0 y2=y0 + h label=fm(d.length) right=true/>
            </g>
        }
    });

    view! {
        <svg
            class="stage-svg"
            viewBox=format!("0 0 {vw} {vh}")
            role="img"
            aria-label="Sơ đồ sân khấu và catwalk nhìn từ trên xuống"
        >
            <g class="grid">{grid}</g>
            {stage_view} {catwalk_view}
            <text class="aud" x=cx y=vh - 18.0 text-anchor="middle">
                "▼  KHÁN GIẢ / SẢNH TIỆC  ▼"
            </text>
        </svg>
    }
}
// thêm trang mới là Banquet. mỗi lần thêm trang là phải thêm #[component]

#[component]
fn BanquetPage() -> impl IntoView {
    let query = use_query_map();
    let sync = ServerAction::<SyncBanquet>::new();
    let data = Resource::new(
        move || {
            let q = query.get();
            (
                q.get("y").and_then(|v| v.parse::<i32>().ok()),
                q.get("w").and_then(|v| v.parse::<u32>().ok()),
                // Đồng bộ xong thì nạp lại lịch.
                sync.version().get(),
            )
        },
        |(y, w, _)| load_banquet_week(y, w),
    );
    view! {
        <Protected>
            <Transition fallback=|| view! { <p class="loading">"ĐANG TẢI LỊCH BANQUET…"</p> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(w) => view! { <BanquetWeek w sync/> }.into_any(),
                        Err(e) => view! { <p class="error">{err_text(&e)}</p> }.into_any(),
                    }
                })}
            </Transition>
        </Protected>
    }
}

#[component]
fn BanquetWeek(w: WeekView, sync: ServerAction<SyncBanquet>) -> impl IntoView {
    let link = |(y, wk): (i32, u32)| format!("/banquet?y={y}&w={wk}");
    let is_admin = use_context::<UserInfo>().map(|u| u.is_admin).unwrap_or(false);
    let sync_msg = move || {
        sync.value().get().map(|r| match r {
            Ok(m) => m,
            Err(e) => err_text(&e),
        })
    };
    let body = ROWS
        .iter()
        .map(|&(row_label, row_class, slots)| {
            let per_day: Vec<Vec<EventSummary>> = w
                .days
                .iter()
                .map(|d| {
                    w.events
                        .iter()
                        .filter(|e| e.date == d.date && slots.contains(&e.slot))
                        .cloned()
                        .collect()
                })
                .collect();
            let n = per_day.iter().map(|v| v.len()).max().unwrap_or(0).max(1);
            (0..n)
                .map(|r| {
                    let cells = per_day
                        .iter()
                        .zip(w.days.iter())
                        .map(|(evs, d)| {
                            let today = if d.date == w.today { " today" } else { "" };
                            match evs.get(r) {
                                Some(e) => {
                                    let (ty, name, loc) =
                                        (e.event_type.clone(), e.event_name.clone(), e.location.clone());
                                    view! {
                                        <td class=format!("cell has{today}")>
                                            <div class="chip">
                                                <span class="chip-type">{ty}</span>
                                                <span class="chip-name">{name}</span>
                                                <span class="chip-loc">{loc}</span>
                                            </div>
                                        </td>
                                    }
                                    .into_any()
                                }
                                None => view! { <td class=format!("cell{today}")></td> }.into_any(),
                            }
                        })
                        .collect_view();
                    view! {
                        <tr class=row_class>
                            {(r == 0)
                                .then(|| {
                                    view! { <th class="slot" rowspan=n>{row_label}</th> }
                                })} {cells}
                        </tr>
                    }
                })
                .collect_view()
        })
        .collect_view();

    let heads = w
        .days
        .iter()
        .map(|d| {
            let today = if d.date == w.today { "today" } else { "" };
            view! {
                <th class=today>
                    <span class="dow">{d.label.clone()}</span>
                    <span class="dmy">{d.display.clone()}</span>
                </th>
            }
        })
        .collect_view();

    view! {
        <div class="toolbar">
            <div class="pager">
                <A href=link(w.prev_week) attr:class="btn" attr:aria-label="Tuần trước">"◀"</A>
                <span class="pager-label">{format!("TUẦN {}", w.week)}</span>
                <A href=link(w.next_week) attr:class="btn" attr:aria-label="Tuần sau">"▶"</A>
            </div>
            <div class="pager">
                <A href=link(w.prev_year) attr:class="btn" attr:aria-label="Năm trước">"◀"</A>
                <span class="pager-label">{format!("NĂM {}", w.year)}</span>
                <A href=link(w.next_year) attr:class="btn" attr:aria-label="Năm sau">"▶"</A>
            </div>
            <A href="/banquet" attr:class="btn ghost">"HÔM NAY"</A>
            {is_admin
                .then(|| {
                    view! {
                        <ActionForm action=sync>
                            <button
                                type="submit"
                                class="btn ghost"
                                title="Đọc lại Google Sheet và lưu vào cơ sở dữ liệu"
                                disabled=move || sync.pending().get()
                            >
                                {move || {
                                    if sync.pending().get() { "ĐANG ĐỒNG BỘ…" } else { "⟳ ĐỒNG BỘ" }
                                }}
                            </button>
                        </ActionForm>
                    }
                })}
        </div>
        {move || sync_msg().map(|m| view! { <p class="meta">{m}</p> })}
        <div class="table-wrap">
            <table class="week">
                <thead>
                    <tr>
                        <th class="corner">"BUỔI"</th>
                        {heads}
                    </tr>
                </thead>
                <tbody>{body}</tbody>
            </table>
        </div>
    }
}