//! Cookie Manager modal (REQ-15).
//!
//! Shows the local Cookie Jar (session vs persistent, domain / path / flags),
//! lets the user add, edit or delete cookies, clear session / all cookies and
//! toggle the automatic Cookie Jar. Values are masked unless revealed.

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_storage::CookieData;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use crate::scale::px;

fn expiry_text(expires_at: Option<i64>) -> String {
    match expires_at {
        None => "会话 · 不持久".to_string(),
        Some(ts) => time::OffsetDateTime::from_unix_timestamp(ts)
            .ok()
            .and_then(|dt| {
                let format =
                    time::macros::format_description!("[year]-[month]-[day] [hour]:[minute] UTC");
                dt.format(&format).ok()
            })
            .unwrap_or_else(|| format!("时间戳 {ts}")),
    }
}

fn cookie_attrs(cookie: &CookieData) -> String {
    let mut attrs: Vec<String> = Vec::new();
    if cookie.secure {
        attrs.push("Secure".to_string());
    }
    if cookie.http_only {
        attrs.push("HttpOnly".to_string());
    }
    if let Some(same_site) = &cookie.same_site {
        attrs.push(format!("SameSite={same_site}"));
    }
    if attrs.is_empty() {
        "—".to_string()
    } else {
        attrs.join(" · ")
    }
}

fn masked_value(cookie: &CookieData, reveal: bool) -> String {
    if reveal {
        cookie.value.clone()
    } else if cookie.value.is_empty() {
        String::new()
    } else {
        "••••••".to_string()
    }
}

fn cookie_input_box(entity: &Entity<InputState>, t: &Tokens, width: Option<f32>) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(28.))
        .w_full()
        .text_size(px(11.5))
        .text_color(t.text);
    let field = row()
        .h(px(32.))
        .px(px(8.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(div().flex_1().min_w(px(0.)).child(input));
    match width {
        Some(w) => div().w(px(w)).flex_none().child(field),
        None => div().flex_1().min_w(px(0.)).child(field),
    }
}

pub fn cookies_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let total = app.cookies.len();
    let session_count = app
        .cookies
        .iter()
        .filter(|cookie| cookie.is_session())
        .count();
    let persistent_count = total - session_count;

    // Header -----------------------------------------------------------------
    let toggle_kind = if app.cookie_jar_enabled {
        BtnKind::Soft
    } else {
        BtnKind::Secondary
    };
    let toggle_icon = if app.cookie_jar_enabled {
        Ic::Check
    } else {
        Ic::Close
    };
    let toggle_label = if app.cookie_jar_enabled {
        "自动 Cookie Jar · 已开启"
    } else {
        "自动 Cookie Jar · 已关闭"
    };
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .gap(px(12.))
        .child(
            row()
                .min_w(px(0.))
                .gap(px(10.))
                .child(icon_box(
                    Ic::Cookie,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(bold("Cookie 管理器", 14., t.text))
                                .child(tag(
                                    &t,
                                    t.accent_text,
                                    t.accent_soft,
                                    format!("{total} 个"),
                                )),
                        )
                        .child(normal(
                            "自动保存响应 Set-Cookie，并在匹配域名 / 路径 / Secure 的请求中携带 Cookie",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            row()
                .flex_none()
                .gap(px(8.))
                .child(
                    button(&t, toggle_kind, Some(toggle_icon), toggle_label, 30., true)
                        .id("cookie-jar-toggle")
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_cookie_jar(cx))),
                )
                .child(
                    div()
                        .id("cookies-close-x")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.close_cookies(cx)))
                        .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
                ),
        );

    // Feedback ---------------------------------------------------------------
    let feedback: Option<AnyElement> = app.cookie_feedback.as_ref().map(|(ok, message)| {
        let (fg, bg, border, ic) = if *ok {
            (t.ok_text, t.ok_soft, alpha_hex(0x34d399, 0.28), Ic::Check)
        } else {
            (
                t.danger_text,
                t.danger_soft,
                alpha_hex(0xf87171, 0.28),
                Ic::Alert,
            )
        };
        row()
            .mx(px(16.))
            .mb(px(10.))
            .px(px(10.))
            .py(px(8.))
            .gap(px(7.))
            .rounded(px(8.))
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(icon(ic, fg, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(message.clone(), 11., fg)),
            )
            .into_any_element()
    });

    // Toolbar: filter + actions ---------------------------------------------
    let filter_box = row()
        .flex_1()
        .min_w(px(0.))
        .h(px(32.))
        .px(px(9.))
        .gap(px(6.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Search, t.text_faint, 12.))
        .child(
            div().flex_1().min_w(px(0.)).child(
                Input::new(&app.cookie_filter_input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .h(px(28.))
                    .w_full()
                    .text_size(px(11.5))
                    .text_color(t.text),
            ),
        );
    let reveal_button = button(
        &t,
        BtnKind::Secondary,
        Some(if app.cookie_reveal_values {
            Ic::Eye
        } else {
            Ic::EyeOff
        }),
        if app.cookie_reveal_values {
            "隐藏值"
        } else {
            "显示值"
        },
        30.,
        true,
    )
    .id("cookie-reveal-toggle")
    .on_click(cx.listener(|this, _, _, cx| this.toggle_cookie_reveal(cx)));
    let toolbar = row()
        .px(px(16.))
        .pb(px(10.))
        .gap(px(8.))
        .items_center()
        .child(filter_box)
        .child(reveal_button)
        .child(
            button(
                &t,
                BtnKind::Secondary,
                Some(Ic::Reload),
                "清除会话",
                30.,
                true,
            )
            .id("cookies-clear-session")
            .on_click(cx.listener(|this, _, window, cx| {
                this.clear_session_cookies(window, cx)
            })),
        )
        .child(
            button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "清空全部", 30., true)
                .id("cookies-clear-all")
                .on_click(cx.listener(|this, _, _, cx| this.request_clear_cookies(cx))),
        );

    // Filtered / sorted entries ---------------------------------------------
    let filter = app
        .cookie_filter_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let mut entries: Vec<(usize, &CookieData)> = app
        .cookies
        .iter()
        .enumerate()
        .filter(|(_, cookie)| {
            filter.is_empty()
                || cookie.name.to_lowercase().contains(&filter)
                || cookie.domain.to_lowercase().contains(&filter)
                || cookie.path.to_lowercase().contains(&filter)
        })
        .collect();
    entries.sort_by(|(_, a), (_, b)| {
        a.domain
            .cmp(&b.domain)
            .then(a.path.cmp(&b.path))
            .then(a.name.cmp(&b.name))
    });

    let list_body: AnyElement = if entries.is_empty() {
        let (title, hint) = if total == 0 {
            (
                "Cookie Jar 为空",
                "发送返回 Set-Cookie 的请求会自动存入 Cookie，也可以在下方手动添加",
            )
        } else {
            (
                "没有匹配的 Cookie",
                "请调整筛选关键词（按名称 / 域名 / 路径匹配）",
            )
        };
        col()
            .h(px(140.))
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(icon_box(Ic::Cookie, t.text_faint, 20., 40., 11., t.panel_2))
            .child(semibold(title, 12., t.text_2))
            .child(normal(hint, 10.5, t.text_faint))
            .into_any_element()
    } else {
        let list_h = ((entries.len() as f32) * 46.0 + 2.0).clamp(96., 230.);
        let mut rows_col = col().w_full();
        for (idx, cookie) in &entries {
            let idx = *idx;
            let session = cookie.is_session();
            let is_editing = app.cookie_edit_index == Some(idx);
            let domain_text = if cookie.host_only {
                cookie.domain.clone()
            } else {
                format!(".{}", cookie.domain)
            };
            let type_tag = if session {
                tag(&t, t.warn_text, t.warn_soft, "会话")
            } else {
                tag(&t, t.ok_text, t.ok_soft, "持久")
            };
            let row_base = row()
                .h(px(46.))
                .px(px(10.))
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(
                            row()
                                .gap(px(0.))
                                .child(mono(
                                    cookie.name.clone(),
                                    11.5,
                                    t.syn_key,
                                    FontWeight::SEMIBOLD,
                                ))
                                .child(mono("=", 11.5, t.code_fg, FontWeight::NORMAL))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .overflow_hidden()
                                        .child(
                                            mono(
                                                masked_value(cookie, app.cookie_reveal_values),
                                                11.5,
                                                t.code_fg,
                                                FontWeight::NORMAL,
                                            )
                                            .truncate(),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(px(160.))
                        .flex_none()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(
                            mono(domain_text, 11., t.text_2, FontWeight::NORMAL).truncate(),
                        ),
                )
                .child(
                    div()
                        .w(px(76.))
                        .flex_none()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(mono(cookie.path.clone(), 11., t.text_muted, FontWeight::NORMAL).truncate()),
                )
                .child(
                    div()
                        .w(px(170.))
                        .flex_none()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(row().child(type_tag))
                        .child(
                            normal(cookie_attrs(cookie), 9.5, t.text_faint).truncate(),
                        ),
                )
                .child(
                    div()
                        .w(px(126.))
                        .flex_none()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(
                            normal(
                                expiry_text(cookie.expires_at),
                                10.,
                                if session { t.text_faint } else { t.text_muted },
                            )
                            .truncate(),
                        ),
                )
                .child(
                    row()
                        .flex_none()
                        .gap(px(2.))
                        .child(
                            div()
                                .id(SharedString::from(format!("cookie-edit-{idx}")))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.edit_cookie(idx, window, cx)
                                }))
                                .child(icon_btn(Ic::Pencil, t.text_muted, 12., 24., t.panel_2)),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("cookie-del-{idx}")))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.delete_cookie(idx, window, cx)
                                }))
                                .child(icon_btn(Ic::Trash, t.text_faint, 12., 24., t.danger_soft)),
                        ),
                );
            let row_el = if is_editing {
                row_base.bg(t.accent_soft)
            } else {
                row_base.hover(move |s| s.bg(t.panel_2))
            };
            rows_col = rows_col.child(row_el);
        }
        let table_header = row()
            .h(px(30.))
            .px(px(10.))
            .gap(px(8.))
            .bg(t.bg_2)
            .border_b_1()
            .border_color(t.line)
            .child(div().flex_1().min_w(px(0.)).child(normal("名称 / 值", 10.5, t.text_faint)))
            .child(div().w(px(160.)).flex_none().child(normal("域名", 10.5, t.text_faint)))
            .child(div().w(px(76.)).flex_none().child(normal("路径", 10.5, t.text_faint)))
            .child(div().w(px(170.)).flex_none().child(normal("类型 / 属性", 10.5, t.text_faint)))
            .child(div().w(px(126.)).flex_none().child(normal("过期时间", 10.5, t.text_faint)))
            .child(div().w(px(50.)).flex_none());
        col()
            .w_full()
            .child(table_header)
            .child(
                div()
                    .id("cookie-list-scroll")
                    .h(px(list_h))
                    .w_full()
                    .overflow_y_scroll()
                    .child(rows_col),
            )
            .into_any_element()
    };

    let table_card = col()
        .mx(px(16.))
        .mb(px(10.))
        .rounded(px(10.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(list_body);

    // Add / edit form --------------------------------------------------------
    let editing_name = app
        .cookie_edit_index
        .and_then(|idx| app.cookies.get(idx))
        .map(|cookie| cookie.name.clone());
    let is_editing = editing_name.is_some();
    let mut form_title = row()
        .items_center()
        .gap(px(7.))
        .child(icon(
            if is_editing { Ic::Pencil } else { Ic::Plus },
            t.accent_text,
            12.,
        ))
        .child(semibold(
            match &editing_name {
                Some(name) => format!("编辑 Cookie「{name}」"),
                None => "添加 Cookie".to_string(),
            },
            11.5,
            t.text_2,
        ))
        .child(
            div().flex_1().min_w(px(0.)).child(
                normal(
                    if is_editing {
                        "修改后保留原 Cookie 的过期时间、Secure / HttpOnly / SameSite 属性"
                    } else {
                        "手动添加的 Cookie 默认为会话 Cookie（关闭应用后失效）；域名前加 . 可匹配子域名"
                    },
                    10.5,
                    t.text_faint,
                )
                .truncate(),
            ),
        );
    if is_editing {
        form_title = form_title.child(
            button(&t, BtnKind::Secondary, Some(Ic::Close), "取消编辑", 28., true)
                .id("cookie-edit-cancel")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.cancel_cookie_edit(window, cx)
                })),
        );
    }
    let form_caption = row()
        .gap(px(8.))
        .mb(px(4.))
        .child(div().w(px(140.)).flex_none().child(normal("名称", 10., t.text_faint)))
        .child(div().flex_1().min_w(px(0.)).child(normal("值", 10., t.text_faint)))
        .child(
            div()
                .w(px(200.))
                .flex_none()
                .child(normal("域名（前导点匹配子域名）", 10., t.text_faint)),
        )
        .child(div().w(px(88.)).flex_none().child(normal("路径", 10., t.text_faint)))
        .child(div().flex_1().min_w(px(0.)));
    let form_inputs = row()
        .gap(px(8.))
        .items_center()
        .child(cookie_input_box(&app.cookie_name_input, &t, Some(140.)))
        .child(cookie_input_box(&app.cookie_value_input, &t, None))
        .child(cookie_input_box(&app.cookie_domain_input, &t, Some(200.)))
        .child(cookie_input_box(&app.cookie_path_input, &t, Some(88.)))
        .child(
            button(
                &t,
                BtnKind::Primary,
                Some(if is_editing { Ic::Check } else { Ic::Plus }),
                if is_editing {
                    "保存修改"
                } else {
                    "添加会话 Cookie"
                },
                32.,
                true,
            )
            .id("cookie-form-save")
            .on_click(cx.listener(|this, _, window, cx| {
                this.save_cookie_form(window, cx)
            })),
        );
    let form = col()
        .px(px(16.))
        .pt(px(10.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .gap(px(6.))
        .child(form_title)
        .child(form_caption)
        .child(form_inputs);

    // Footer -----------------------------------------------------------------
    let summary = format!(
        "共 {total} 个 · 会话 {session_count} · 持久 {persistent_count} · 手动 Cookie 头中同名项优先"
    );
    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(2.))
        .pb(px(12.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(
                    format!(
                        "{summary}。Cookie 仅保存在本机，持久 Cookie 的值加密写入 state.json，不随 .apilogue 数据包 / WebDAV 同步。"
                    ),
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                .id("cookies-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_cookies(cx))),
        );

    let mut panel = col()
        .id("cookies-panel")
        .role(Role::Dialog)
        .aria_label(crate::i18n::tr("Cookie 管理器"))
        .w(px(940.))
        .rounded(px(14.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .child(header);
    if let Some(feedback) = feedback {
        panel = panel.child(feedback);
    }
    let panel = panel
        .child(toolbar)
        .child(table_card)
        .child(form)
        .child(footer);

    div()
        .id("cookies-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_cookies(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_cookies(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}
