//! 02 · 环境与变量（可切换环境、编辑变量并驱动 {{变量}} 替换）

use crate::app::{ApilogueApp, MainScreen, RenameTarget, SidebarTab, SyncStatus, View};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::resolve_template;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_row()
        .child(sidebar(app, &t, cx))
        .child(main_area(app, &t, cx))
        .into_any_element()
}

/* ----------------------------- sidebar ----------------------------- */

fn sidebar(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let seg_btn = |ic: Ic, label: &'static str, active: bool| -> Div {
        let b = row()
            .flex_1()
            .h_full()
            .justify_center()
            .gap(px(5.))
            .rounded(px(6.))
            .cursor_pointer();
        if active {
            b.bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(icon(ic, t.text, 13.))
                .child(semibold(label, 12., t.text))
        } else {
            b.hover(move |s| s.bg(t.panel))
                .child(icon(ic, t.text_muted, 13.))
                .child(normal(label, 12., t.text_muted))
        }
    };

    let seg = row()
        .mt(px(12.))
        .mx(px(12.))
        .mb(px(6.))
        .p(px(3.))
        .gap(px(2.))
        .h(px(32.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .rounded(px(9.))
        .child(
            seg_btn(Ic::Layers, "集合", false)
                .id("env-seg-collections")
                .role(Role::Tab)
                .aria_selected(false)
                .aria_label(crate::i18n::tr("集合"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Main(MainScreen::Workspace), cx)
                })),
        )
        .child(
            seg_btn(Ic::Globe, "环境", true)
                .id("env-seg-current")
                .role(Role::Tab)
                .aria_selected(true)
                .aria_label(crate::i18n::tr("环境")),
        )
        .child(
            seg_btn(Ic::History, "历史", false)
                .id("env-seg-history")
                .role(Role::Tab)
                .aria_selected(false)
                .aria_label(crate::i18n::tr("历史"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sidebar_tab = SidebarTab::History;
                    this.go(View::Main(MainScreen::Workspace), cx)
                })),
        );

    let head = row()
        .justify_between()
        .pt(px(10.))
        .pb(px(6.))
        .pl(px(16.))
        .pr(px(12.))
        .child(
            row()
                .gap(px(6.))
                .child(normal("环境", 11., t.text_faint))
                .child(txt(
                    app.environments.len().to_string(),
                    11.,
                    t.text_muted,
                    FontWeight::SEMIBOLD,
                )),
        )
        .child(
            div()
                .id("env-new")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.add_environment(window, cx)))
                .child(icon_btn(Ic::Plus, t.text_muted, 13., 24., t.panel_2)),
        );

    let mut tree = col().flex_1().min_h(px(0.)).px(px(8.)).overflow_hidden();
    for (idx, env) in app.environments.iter().enumerate() {
        let active = env.id == app.active_environment && !app.viewing_global;
        let count = app.enable_count(env).to_string();
        let dot_color = match idx {
            0 => t.accent,
            1 => t.m_put,
            _ => t.warn,
        };
        let env_id = env.id.clone();
        let renaming = app.rename_target == Some(RenameTarget::Environment(env_id.clone()));

        let base = row()
            .relative()
            .h(px(30.))
            .px(px(4.))
            .gap(px(2.))
            .rounded(px(7.));
        let base = if active {
            base.bg(t.sel).child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(7.))
                    .w(px(2.))
                    .h(px(16.))
                    .rounded(px(1.))
                    .bg(t.accent),
            )
        } else {
            base
        };

        let base_main = row()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .gap(px(7.))
            .items_center();
        let main: AnyElement = if renaming {
            base_main
                .child(dot(7., dot_color))
                .child(rename_inline_env(app, &t))
                .into_any_element()
        } else {
            let id_click = env_id.clone();
            base_main
                .id(("env-row", idx))
                .role(Role::Tab)
                .aria_selected(active)
                .aria_label(format!("环境 {}", env.name))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.switch_environment(id_click.clone(), window, cx);
                }))
                .child(dot(7., dot_color))
                .child(
                    div().flex_1().min_w(px(0.)).overflow_hidden().child(
                        if active {
                            raw_semibold(env.name.clone(), 12.5, t.text)
                        } else {
                            raw_normal(env.name.clone(), 12.5, t.text_2)
                        }
                        .truncate(),
                    ),
                )
                .into_any_element()
        };

        let mut row_el = base.child(main);
        if !renaming {
            row_el = row_el
                .child(count_badge(&t, &count))
                .child(env_btn(
                    &t,
                    cx,
                    SharedString::from(format!("env-rename-{idx}")),
                    Ic::Pencil,
                    {
                        let target = RenameTarget::Environment(env_id.clone());
                        move |this, window, cx| this.begin_rename(target.clone(), window, cx)
                    },
                ))
                .child(env_btn(
                    &t,
                    cx,
                    SharedString::from(format!("env-dup-{idx}")),
                    Ic::Copy,
                    {
                        let eid = env_id.clone();
                        move |this, window, cx| this.duplicate_environment(&eid, window, cx)
                    },
                ));
            if app.environments.len() > 1 {
                row_el = row_el.child(env_btn(
                    &t,
                    cx,
                    SharedString::from(format!("env-del-{idx}")),
                    Ic::Trash,
                    {
                        let eid = env_id.clone();
                        move |this, window, cx| this.delete_environment(&eid, window, cx)
                    },
                ));
            }
        }
        tree = tree.child(row_el);
    }

    let global_enabled = if app.viewing_global {
        app.env_rows.iter().filter(|r| r.enabled).count()
    } else {
        app.globals.iter().filter(|g| g.enabled).count()
    };
    let global_row = {
        let base = row()
            .relative()
            .h(px(30.))
            .px(px(7.))
            .gap(px(7.))
            .rounded(px(7.))
            .cursor_pointer();
        if app.viewing_global {
            base.bg(t.sel)
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(7.))
                        .w(px(2.))
                        .h(px(16.))
                        .rounded(px(1.))
                        .bg(t.accent),
                )
                .child(icon(Ic::Globe, t.accent_text, 13.))
                .child(semibold("全局变量", 12.5, t.text))
                .child(div().flex_1())
                .child(count_badge(&t, &global_enabled.to_string()))
        } else {
            base.hover(move |s| s.bg(t.panel))
                .child(icon(Ic::Globe, t.text_muted, 13.))
                .child(normal("全局变量", 12.5, t.text_2))
                .child(div().flex_1())
                .child(count_badge(&t, &global_enabled.to_string()))
        }
    };
    tree = tree
        .child(spacer(0., 6.))
        .child(
            row()
                .justify_between()
                .pt(px(6.))
                .pb(px(4.))
                .pl(px(8.))
                .pr(px(4.))
                .child(
                    row()
                        .gap(px(6.))
                        .child(normal("全局变量", 11., t.text_faint))
                        .child(txt(
                            global_enabled.to_string(),
                            11.,
                            t.text_muted,
                            FontWeight::SEMIBOLD,
                        )),
                )
                .child(
                    div()
                        .id("global-add-var")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.viewing_global {
                                this.switch_to_globals(window, cx);
                            }
                            this.add_env_variable(window, cx);
                        }))
                        .child(icon_btn(Ic::Plus, t.text_muted, 13., 24., t.panel_2)),
                ),
        )
        .child(
            global_row
                .id("global-vars-row")
                .role(Role::Tab)
                .aria_selected(app.viewing_global)
                .aria_label(crate::i18n::tr("全局变量"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.switch_to_globals(window, cx);
                })),
        )
        .child(
            row()
                .h(px(30.))
                .px(px(7.))
                .gap(px(6.))
                .rounded(px(7.))
                .child(icon(Ic::History, t.text_muted, 13.))
                .child(normal("环境历史", 12.5, t.text_2)),
        );

    let footer = row()
        .flex_none()
        .id("env-side-webdav")
        .border_t_1()
        .border_color(t.line)
        .px(px(12.))
        .pt(px(10.))
        .pb(px(11.))
        .gap(px(10.))
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel))
        .on_click(cx.listener(|this, _, _, cx| {
            this.go(View::Settings(crate::app::SettingsTab::WebDav), cx)
        }))
        .child(icon_box(Ic::Cloud, t.accent_text, 16., 32., 9., t.accent_soft))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(
                    match &app.sync_status {
                        SyncStatus::Idle => "WebDAV 未同步",
                        SyncStatus::Busy(_) => "WebDAV 同步中",
                        SyncStatus::Ok(_) => "WebDAV 已同步",
                        SyncStatus::Error(_) => "WebDAV 同步失败",
                    },
                    12.,
                    t.text,
                ))
                .child(
                    normal(
                        match &app.sync_status {
                            SyncStatus::Idle => "点击配置服务器".to_string(),
                            SyncStatus::Busy(m) | SyncStatus::Ok(m) => m.clone(),
                            SyncStatus::Error(_) => "点击查看详情".to_string(),
                        },
                        11.,
                        t.text_faint,
                    )
                    .truncate(),
                ),
        )
        .child(icon_btn(Ic::Refresh, t.text_muted, 13., 24., t.panel_2));

    col()
        .flex_none()
        .w(px(286.))
        .min_h(px(0.))
        .bg(t.sidebar)
        .border_r_1()
        .border_color(t.line)
        .child(seg)
        .child(head)
        .child(tree)
        .child(footer)
        .into_any_element()
}

fn count_badge(t: &Tokens, label: &str) -> Div {
    row()
        .flex_none()
        .h(px(17.))
        .px(px(6.))
        .rounded(px(9.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(mono(label, 10., t.text_faint, FontWeight::SEMIBOLD))
}

fn env_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: SharedString,
    ic: Ic,
    handler: impl Fn(&mut ApilogueApp, &mut Window, &mut Context<ApilogueApp>) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex_none()
        .size(px(20.))
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel_3))
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
        .child(icon(ic, t.text_faint, 11.))
        .into_any_element()
}

fn rename_inline_env(app: &ApilogueApp, t: &Tokens) -> Div {
    row()
        .flex_1()
        .min_w(px(0.))
        .h(px(24.))
        .px(px(6.))
        .rounded(px(5.))
        .bg(t.input)
        .border_1()
        .border_color(t.accent_line)
        .child(
            div().flex_1().min_w(px(0.)).child(
                Input::new(&app.rename_input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .h(px(22.))
                    .w_full()
                    .text_size(px(11.5))
                    .text_color(t.text),
            ),
        )
}

/* ----------------------------- main ----------------------------- */

fn search_box(t: &Tokens, width: f32, placeholder: &'static str) -> Div {
    row()
        .w(px(width))
        .h(px(26.))
        .px(px(8.))
        .gap(px(6.))
        .rounded(px(7.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Search, t.text_faint, 11.))
        .child(normal(placeholder, 11.5, t.text_faint))
}

fn var_input(
    entity: &Entity<gpui_kit::component::input::InputState>,
    _t: &Tokens,
    mono_font: bool,
    color: Rgba,
) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(12.))
        .text_color(color);
    let input = if mono_font {
        input.font_family(mono_family())
    } else {
        input
    };
    div().w_full().child(input)
}

fn main_area(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let viewing_global = app.viewing_global;
    let env_name = app.active_env_name();
    let enabled = app.env_rows.iter().filter(|r| r.enabled).count();
    let total = app.env_rows.len();
    let title = if viewing_global {
        "全局变量".to_string()
    } else {
        env_name.clone()
    };
    let subtitle = if viewing_global {
        format!("{enabled} 个已启用变量 · 共 {total} 个 · 所有环境共享，同名变量会被环境变量覆盖")
    } else {
        format!("{enabled} 个已启用变量 · 共 {total} 个 · 用于本地联调与测试环境")
    };

    let head = row()
        .items_start()
        .flex_none()
        .gap(px(12.))
        .mb(px(14.))
        .child(
            col()
                .child(
                    row()
                        .gap(px(9.))
                        .child(bold(title, 18., t.text))
                        .child(if viewing_global {
                            pill(&t, Tone::Neutral, Some(Ic::Globe), "全局作用域")
                        } else {
                            pill(&t, Tone::Ok, Some(Ic::Check), "当前激活")
                        }),
                )
                .child(
                    div().mt(px(4.)).child(normal(subtitle, 12., t.text_muted)),
                ),
        )
        .child(div().flex_1())
        .child(
            row()
                .gap(px(8.))
                .pt(px(2.))
                .child(
                    button(&t, BtnKind::Ghost, Some(Ic::Upload), "从 .env 导入", 28., true)
                        .id("env-import-dotenv")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.import_dotenv_file(window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::Ghost, Some(Ic::Download), "导出 .env", 28., true)
                        .id("env-export-dotenv")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.export_dotenv_file(window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::Ghost, Some(Ic::Upload), "导入 Postman", 28., true)
                        .id("env-import-postman")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.import_postman_environment_file(window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::Ghost, Some(Ic::Download), "导出 Postman", 28., true)
                        .id("env-export-postman")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.export_postman_environment_file(window, cx)
                        })),
                )
                .child(
                    div()
                        .id("env-export-secrets-toggle")
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .h(px(28.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .bg(if app.export_include_secrets {
                            t.danger_soft
                        } else {
                            t.panel
                        })
                        .border_1()
                        .border_color(if app.export_include_secrets {
                            t.danger_text
                        } else {
                            t.line
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_export_include_secrets(cx)))
                        .child(checkbox_box(app.export_include_secrets, &t))
                        .child(normal(
                            "导出含敏感值",
                            11.,
                            if app.export_include_secrets {
                                t.danger_text
                            } else {
                                t.text_muted
                            },
                        )),
                )
                .child(if viewing_global {
                    div().into_any_element()
                } else {
                    let dup_id = app.active_environment.clone();
                    button(&t, BtnKind::Secondary, Some(Ic::Copy), "复制环境", 28., true)
                        .id("env-duplicate")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.duplicate_environment(&dup_id, window, cx)
                        }))
                        .into_any_element()
                })
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Plus), "新增变量", 28., true)
                        .id("env-add-var")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_env_variable(window, cx);
                        })),
                ),
        );

    // Stats for the scope / preview / reference cards.
    let global_enabled = if viewing_global {
        enabled
    } else {
        app.globals.iter().filter(|g| g.enabled).count()
    };
    let env_enabled = if viewing_global {
        app.environments
            .iter()
            .find(|e| e.id == app.active_environment)
            .map(|e| e.variables.iter().filter(|v| v.enabled).count())
            .unwrap_or(0)
    } else {
        enabled
    };
    let url_text = app.url_input.read(cx).value().to_string();
    let headers_text = app.headers_input.read(cx).value().to_string();
    let body_text = app.body_input.read(cx).value().to_string();

    let grid = row()
        .flex_1()
        .min_h(px(0.))
        .items_start()
        .gap(px(14.))
        .child(variables_card(app, &t, cx, enabled, total))
        .child(
            col()
                .id("env-right-scroll")
                .flex_none()
                .w(px(322.))
                .min_w(px(322.))
                .max_w(px(322.))
                .h_full()
                .overflow_y_scroll()
                .gap(px(12.))
                .child(scope_card(
                    app,
                    &t,
                    cx,
                    &env_name,
                    env_enabled,
                    global_enabled,
                    viewing_global,
                ))
                .child(preview_card(app, &t, cx))
                .child(refs_card(app, &t, cx, &url_text, &headers_text, &body_text))
                .child(tip_card(&t)),
        );

    let feedback: AnyElement = match &app.env_feedback {
        Some((ok, msg)) => {
            let (fg, bg, border, ic) = if *ok {
                (t.ok_text, t.ok_soft, t.accent_line, Ic::Check)
            } else {
                (
                    t.danger_text,
                    t.danger_soft,
                    alpha_hex(0xf87171, 0.28),
                    Ic::Alert,
                )
            };
            row()
                .flex_none()
                .mb(px(10.))
                .px(px(12.))
                .py(px(8.))
                .gap(px(8.))
                .rounded(px(8.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .child(icon(ic, fg, 13.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(msg.clone(), 11.5, fg)),
                )
                .into_any_element()
        }
        None => div().into_any_element(),
    };

    col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(16.))
        .px(px(22.))
        .pb(px(14.))
        .child(head)
        .child(feedback)
        .child(grid)
        .into_any_element()
}

fn variables_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    enabled: usize,
    total: usize,
) -> AnyElement {
    let t = *t;
    let unused_keys = app.unused_scope_variable_keys(cx);
    let unused_count = unused_keys.len();

    let header = row()
        .flex_none()
        .h(px(32.))
        .px(px(16.))
        .gap(px(8.))
        .bg(t.bg_2)
        .border_t_1()
        .border_b_1()
        .border_color(t.line)
        .child(div().w(px(15.)).child(normal("启用", 11., t.text_faint)))
        .child(div().w(px(164.)).child(normal("变量名", 11., t.text_faint)))
        .child(div().w(px(140.)).child(normal("初始值（持久化）", 11., t.text_faint)))
        .child(div().w(px(140.)).child(normal("当前值（本地）", 11., t.text_faint)))
        .child(div().w(px(76.)).child(normal("类型", 11., t.text_faint)))
        .child(div().flex_1().child(normal("说明", 11., t.text_faint)))
        .child(div().w(px(24.)));

    let mut rows = col().w_full();
    if app.env_rows.is_empty() {
        rows = rows.child(
            row()
                .h(px(64.))
                .px(px(16.))
                .justify_center()
                .child(normal("暂无变量，点击右上角「新增变量」或下方「添加变量」", 12., t.text_faint)),
        );
    }
    for (idx, row_data) in app.env_rows.iter().enumerate() {
        let is_secret = row_data.secret;
        let hidden_secret = is_secret && !app.reveal_secrets;
        let mut row_el = row()
            .h(px(48.))
            .px(px(16.))
            .gap(px(8.))
            .border_b_1()
            .border_color(t.line);

        // enabled checkbox
        let check_box = if row_data.enabled {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.on_accent, 10.))
        } else {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.input)
                .border_1()
                .border_color(t.line_3)
        };
        row_el = row_el.child(
            div()
                .id(("env-check", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_env_variable_enabled(idx, cx);
                }))
                .child(check_box),
        );

        // key
        row_el = row_el.child(
            div()
                .w(px(164.))
                .child(var_input(&row_data.key, &t, true, t.text)),
        );

        // value (secret rows are masked unless revealed)
        let eye_btn = if is_secret {
            let ic = if app.reveal_secrets {
                Ic::Eye
            } else {
                Ic::EyeOff
            };
            Some(
                div()
                    .id(("env-eye", idx))
                    .flex_none()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_reveal_secrets(cx)))
                    .child(icon_btn(ic, t.text_faint, 13., 22., t.panel_2)),
            )
        } else {
            None
        };

        if hidden_secret {
            row_el = row_el.child(
                row()
                    .w(px(140.))
                    .child(mono("••••••", 13., t.text_2, FontWeight::NORMAL)),
            );
        } else {
            row_el = row_el.child(
                div()
                    .w(px(140.))
                    .child(var_input(&row_data.initial, &t, true, t.text_2)),
            );
        }
        if hidden_secret {
            let mut v = row()
                .w(px(140.))
                .gap(px(6.))
                .child(mono("••••••", 13., t.text_2, FontWeight::NORMAL));
            v = v.child(div().flex_1());
            if let Some(eye) = eye_btn {
                v = v.child(eye);
            }
            row_el = row_el.child(v);
        } else {
            let mut v = row().w(px(140.)).gap(px(6.)).child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(var_input(&row_data.value, &t, true, t.text_2)),
            );
            if let Some(eye) = eye_btn {
                v = v.child(eye);
            }
            row_el = row_el.child(v);
        }

        // type (click toggles Secret)
        let type_el = if is_secret {
            row()
                .flex_none()
                .h(px(20.))
                .px(px(6.))
                .gap(px(4.))
                .rounded(px(5.))
                .bg(t.warn_soft)
                .child(icon(Ic::Lock, t.warn_text, 10.))
                .child(txt("Secret", 10., t.warn_text, FontWeight::SEMIBOLD))
        } else {
            tag(&t, t.text_muted, t.panel_2, "默认")
        };
        row_el = row_el.child(
            row()
                .w(px(76.))
                .child(
                    div()
                        .id(("env-type", idx))
                        .cursor_pointer()
                        .rounded(px(5.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_env_variable_secret(idx, cx);
                        }))
                        .child(type_el),
                ),
        );

        // description (+ unused marker, ENV-14)
        let row_key = row_data.key.read(cx).value().trim().to_string();
        let is_unused = !row_key.is_empty() && unused_keys.iter().any(|k| k == &row_key);
        let mut desc_cell = row()
            .flex_1()
            .min_w(px(0.))
            .gap(px(6.))
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(var_input(&row_data.desc, &t, false, t.text_muted)),
            );
        if is_unused {
            desc_cell = desc_cell.child(
                div()
                    .flex_none()
                    .child(tag(&t, t.warn_text, t.warn_soft, "未使用")),
            );
        }
        row_el = row_el.child(desc_cell);

        // delete
        row_el = row_el.child(
            div()
                .id(("env-del", idx))
                .rounded(px(7.))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.delete_env_variable(idx, window, cx);
                }))
                .child(icon_btn(Ic::Trash, t.text_faint, 12., 24., t.danger_soft)),
        );

        rows = rows.child(row_el);
    }

    let add_row = row()
        .id("env-add-row")
        .mx(px(16.))
        .mt(px(10.))
        .h(px(38.))
        .px(px(11.))
        .gap(px(7.))
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(t.line_2)
        .cursor_pointer()
        .hover(move |s| s.bg(t.bg_2))
        .on_click(cx.listener(|this, _, window, cx| {
            this.add_env_variable(window, cx);
        }))
        .child(icon(Ic::Plus, t.text_muted, 13.))
        .child(normal("添加变量", 12., t.text_muted));

    let mut foot = row()
        .flex_none()
        .border_t_1()
        .border_color(t.line)
        .px(px(16.))
        .py(px(10.))
        .gap(px(8.))
        .child(icon(Ic::Info, t.text_faint, 13.))
        .child(normal(
            "变量名区分大小写，在 URL、Headers、Body 与脚本中使用 {{变量名}} 引用；初始值用于导出与持久化镜像，当前值在本机发送 / 预览 / 运行器运行时生效；点击类型可切换 Secret",
            11.5,
            t.text_faint,
        ))
        .child(div().flex_1());
    if unused_count > 0 {
        foot = foot.child(
            button(
                &t,
                BtnKind::Ghost,
                Some(Ic::Trash),
                &format!("清理未使用 ({unused_count})"),
                28.,
                true,
            )
            .id("env-clean-unused")
            .on_click(cx.listener(|this, _, _, cx| this.request_clean_unused_variables(cx))),
        );
    }
    foot = foot.child(
        button(&t, BtnKind::Ghost, Some(Ic::Pencil), "批量编辑", 28., true)
            .id("env-batch-open")
            .on_click(cx.listener(|this, _, window, cx| this.open_env_batch_editor(window, cx))),
    );

    let head = row()
        .flex_none()
        .justify_between()
        .px(px(16.))
        .pt(px(13.))
        .pb(px(12.))
        .border_b_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Braces, t.text_muted, 14.))
                .child(bold(if app.viewing_global { "全局变量" } else { "变量" }, 12.5, t.text)),
        )
        .child(
            row()
                .gap(px(8.))
                .child(normal(format!("已启用 {enabled} / {total}"), 11., t.text_faint))
                .child(search_box(&t, 168., "筛选变量…")),
        );

    card(&t)
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .child(head)
        .child(header)
        .child(
            col()
                .id("env-rows-scroll")
                .max_h(px(470.))
                .overflow_y_scroll()
                .child(rows),
        )
        .child(add_row)
        .child(div().flex_1())
        .child(foot)
        .into_any_element()
}

fn scope_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    env_name: &str,
    env_enabled: usize,
    global_enabled: usize,
    viewing_global: bool,
) -> AnyElement {
    let t = *t;
    let collection_name = app
        .active_collection()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "无集合".to_string());
    let collection_enabled = app
        .active_collection()
        .map(|c| {
            c.variables
                .iter()
                .filter(|v| v.enabled && !v.key.trim().is_empty())
                .count()
        })
        .unwrap_or(0);
    let item = |rank: &'static str,
                name: &'static str,
                src: String,
                cnt: String,
                active: bool,
                dim: bool|
     -> AnyElement {
        let mut r = row().h(px(33.)).px(px(8.)).gap(px(7.)).rounded(px(7.));
        if active {
            r = r.bg(t.accent_soft);
        }
        if dim {
            r = r.opacity(0.55);
        }
        r.child(div().w(px(14.)).child(mono(rank, 10., t.text_faint, FontWeight::SEMIBOLD)))
            .child(semibold(name, 12., if active { t.accent_text } else { t.text }))
            .child(normal(src, 11., t.text_faint))
            .child(div().flex_1())
            .child(mono(cnt, 10.5, if active { t.accent_text } else { t.text_faint }, FontWeight::MEDIUM))
            .into_any_element()
    };

    card(&t)
        .flex_none()
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Layers, t.text_muted, 14.))
                        .child(bold("作用域解析", 12.5, t.text)),
                )
                .child(normal("优先级 高 → 低", 11., t.text_faint)),
        )
        .child(
            col()
                .px(px(10.))
                .pt(px(8.))
                .gap(px(2.))
                .child(item("1", "Local", "运行时 / 脚本".into(), "0".into(), false, true))
                .child(item("2", "Data", "Runner 数据文件".into(), "0".into(), false, true))
                .child(item(
                    "3",
                    "Environment",
                    env_name.to_string(),
                    env_enabled.to_string(),
                    !viewing_global,
                    false,
                ))
                .child(item(
                    "4",
                    "Collection",
                    collection_name,
                    collection_enabled.to_string(),
                    false,
                    collection_enabled == 0,
                ))
                .child(item(
                    "5",
                    "Global",
                    "全局".into(),
                    global_enabled.to_string(),
                    viewing_global,
                    false,
                ))
                .child(item("6", "Dynamic", "内置动态变量".into(), "$".into(), false, true)),
        )
        .child(
            div()
                .px(px(16.))
                .pt(px(4.))
                .pb(px(10.))
                .child(normal("同名变量按序号靠前者生效", 10.5, t.text_faint)),
        )
        .child(div().mx(px(12.)).h(px(1.)).bg(t.line))
        .child({
            let probe_key = app.scope_probe_input.read(cx).value().trim().to_string();
            let resolution = if probe_key.is_empty() {
                None
            } else {
                Some(app.resolve_variable_scope(&probe_key, cx))
            };
            let mut block = col()
                .px(px(12.))
                .pt(px(10.))
                .pb(px(12.))
                .gap(px(7.))
                .child(
                    row()
                        .gap(px(5.))
                        .items_center()
                        .child(icon(Ic::Search, t.text_faint, 11.))
                        .child(normal("作用域解析预览", 10.5, t.text_faint)),
                )
                .child(
                    row()
                        .h(px(32.))
                        .px(px(8.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Braces, t.text_faint, 11.))
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Input::new(&app.scope_probe_input)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .h(px(28.))
                                    .w_full()
                                    .text_size(px(11.5))
                                    .text_color(t.text),
                            ),
                        ),
                );
            match resolution {
                None => {
                    block = block.child(paragraph(
                        "输入变量名即可查看最终命中的作用域、当前值与是否覆盖了低优先级同名变量。",
                        10.,
                        t.text_faint,
                    ));
                }
                Some(res) if res.scope == "未定义" => {
                    block = block.child(
                        row()
                            .items_start()
                            .gap(px(6.))
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(7.))
                            .bg(t.warn_soft)
                            .border_1()
                            .border_color(t.line)
                            .child(icon(Ic::Alert, t.warn_text, 12.))
                            .child(
                                div().flex_1().min_w(px(0.)).child(paragraph(
                                    format!(
                                        "未命中任何作用域：{{{{{}}}}} 发送时将保留原文并提示未定义。",
                                        res.key
                                    ),
                                    10.5,
                                    t.warn_text,
                                )),
                            ),
                    );
                }
                Some(res) => {
                    let fg = t.accent_text;
                    let display = if res.secret {
                        "••••••••（Secret 已掩码）".to_string()
                    } else if res.value.is_empty() {
                        "（未填写）".to_string()
                    } else {
                        res.value.clone()
                    };
                    let mut box_el = col()
                        .gap(px(4.))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(7.))
                        .bg(t.accent_soft)
                        .border_1()
                        .border_color(t.accent_line)
                        .child(
                            row()
                                .gap(px(5.))
                                .items_center()
                                .child(icon(Ic::Check, fg, 11.))
                                .child(semibold(
                                    format!("{} · {}", res.scope, res.detail),
                                    10.5,
                                    fg,
                                ))
                                .child(div().flex_1())
                                .child(tag(
                                    &t,
                                    if res.secret { t.warn_text } else { fg },
                                    if res.secret { t.warn_soft } else { t.panel },
                                    if res.secret { "Secret" } else { "命中" },
                                )),
                        )
                        .child(
                            div()
                                .child(format!("{} = {}", res.key, display))
                                .text_size(px(10.5))
                                .text_color(t.text_2)
                                .font_family(mono_family())
                                .line_height(relative(1.4)),
                        );
                    if !res.overridden.is_empty() {
                        box_el = box_el.child(paragraph(
                            format!(
                                "同名变量在 {} 中也有定义，已被当前作用域覆盖。",
                                res.overridden.join("、")
                            ),
                            10.,
                            t.text_faint,
                        ));
                    }
                    block = block.child(box_el);
                }
            }
            block
        })
        .into_any_element()
}

fn preview_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let vars = app.active_variable_map(cx);
    let template = "{{base_url}}/{{api_version}}/users";
    let resolved = resolve_template(template, &vars);
    let missing_count = resolved.missing.len();
    let cycle_count = resolved.cycles.len();
    let cycle_chains: Vec<String> = resolved
        .cycles
        .iter()
        .map(|cycle| cycle.join(" → "))
        .collect();
    let ok = missing_count == 0 && cycle_count == 0;
    let resolved_text = resolved.text;
    let resolved_color = t.text;
    let placeholders = template.matches("{{").count();
    let resolved_count = placeholders.saturating_sub(missing_count);
    let _ = resolved_color;
    let footer = if missing_count > 0 {
        format!("存在 {missing_count} 个未定义变量，已保留 {{{{变量}}}} 原文")
    } else if cycle_count > 0 {
        format!("变量循环引用：{}（已保留占位符）", cycle_chains.join("；"))
    } else {
        format!("发送时按当前环境替换 {resolved_count} 个变量")
    };
    let footer_color = if ok { t.text_faint } else { t.warn_text };

    let resolved_row = if ok {
        row()
            .gap(px(6.))
            .child(icon(Ic::ArrowRight, t.accent, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(mono(resolved_text, 11.5, t.text, FontWeight::NORMAL)),
            )
    } else {
        row()
            .gap(px(6.))
            .child(icon(Ic::Alert, t.warn, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(mono(resolved_text, 11.5, t.warn_text, FontWeight::NORMAL).truncate()),
            )
    };

    card(&t)
        .flex_none()
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Eye, t.text_muted, 14.))
                        .child(bold("实时预览", 12.5, t.text)),
                )
                .child(normal("请求地址", 11., t.text_faint)),
        )
        .child(
            col()
                .px(px(14.))
                .pt(px(10.))
                .pb(px(2.))
                .gap(px(8.))
                .child(
                    row()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(t.code_bg)
                        .border_1()
                        .border_color(t.line)
                        .child(mono("{{base_url}}", 11.5, t.accent_text, FontWeight::SEMIBOLD))
                        .child(mono("/", 11.5, t.text_2, FontWeight::NORMAL))
                        .child(mono("{{api_version}}", 11.5, t.accent_text, FontWeight::SEMIBOLD))
                        .child(mono("/users", 11.5, t.text_2, FontWeight::NORMAL)),
                )
                .child(resolved_row)
                .child(paragraph(footer, 11., footer_color)),
        )
        .into_any_element()
}

fn placeholder_count(text: &str, key: &str) -> usize {
    if key.trim().is_empty() {
        return 0;
    }
    let pattern = format!("{{{{{}}}}}", key);
    text.matches(&pattern).count()
}

fn refs_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    url: &str,
    headers: &str,
    body: &str,
) -> AnyElement {
    let t = *t;
    let mut list = col().pt(px(8.)).pb(px(4.));
    if app.env_rows.is_empty() {
        list = list.child(
            row()
                .px(px(14.))
                .py(px(6.))
                .child(normal("暂无变量", 11.5, t.text_faint)),
        );
    }
    for row_data in app.env_rows.iter().take(6) {
        let key = row_data.key.read(cx).value().to_string();
        let count = placeholder_count(url, &key)
            + placeholder_count(headers, &key)
            + placeholder_count(body, &key);
        let width = (count as f32 * 11.0).min(132.0);
        let label = if key.trim().is_empty() {
            "（未命名）".to_string()
        } else {
            key
        };
        list = list.child(
            row()
                .px(px(14.))
                .py(px(6.))
                .gap(px(8.))
                .child(
                    div()
                        .w(px(92.))
                        .min_w(px(92.))
                        .overflow_hidden()
                        .child(mono(label, 11.5, t.text, FontWeight::MEDIUM).truncate()),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(5.))
                        .rounded(px(3.))
                        .bg(t.panel_2)
                        .overflow_hidden()
                        .child(div().w(px(width)).h_full().rounded(px(3.)).bg(t.accent)),
                )
                .child(
                    div()
                        .w(px(46.))
                        .child(txt(
                            if count == 0 {
                                "当前未用".to_string()
                            } else {
                                format!("{count} 处")
                            },
                            10.5,
                            t.text_faint,
                            FontWeight::MEDIUM,
                        )),
                ),
        );
    }

    card(&t)
        .flex_none()
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Link, t.text_muted, 14.))
                        .child(bold("变量引用", 12.5, t.text)),
                )
                .child(normal("当前请求", 11., t.text_faint)),
        )
        .child(list)
        .into_any_element()
}

/// Text-mode batch variable editor modal (ENV-03): one `KEY=VALUE` per line.
pub fn env_batch_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let scope = if app.viewing_global {
        "全局变量"
    } else {
        "当前环境"
    };
    let count = app
        .env_rows
        .iter()
        .filter(|r| !r.key.read(cx).value().trim().is_empty())
        .count();
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Pencil, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("批量编辑变量", 14., t.text))
                        .child(normal(
                            format!(
                                "{scope} · 当前 {count} 个变量；应用后将直接替换当前作用域"
                            ),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("env-batch-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_env_batch_editor(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let editor = div()
        .mx(px(16.))
        .mt(px(10.))
        .h(px(300.))
        .rounded(px(9.))
        .bg(t.code_bg)
        .border_1()
        .border_color(if app.env_batch_error.is_some() {
            t.danger_text
        } else {
            t.line
        })
        .overflow_hidden()
        .child(
            div().size_full().px(px(12.)).py(px(10.)).child(
                Textarea::new(&app.env_batch_input)
                    .appearance(false)
                    .bordered(false)
                    .h(px(278.))
                    .w_full()
                    .text_size(px(12.))
                    .font_family(mono_family())
                    .text_color(t.text),
            ),
        );

    let mut hints = col()
        .mx(px(16.))
        .mt(px(10.))
        .gap(px(4.))
        .child(paragraph(
            "每行一个 KEY=VALUE；以 # 开头的行会被忽略，值首尾空白会被去掉。新增行会创建启用的普通变量；删除行会移除对应变量；已有变量的说明 / Secret / 启用状态会保留。",
            10.5,
            t.text_faint,
        ));
    if !app.reveal_secrets {
        hints = hints.child(paragraph(
            "Secret 值以 •••••••• 掩码显示；保持掩码不变会保留原值，输入新值即可覆盖。",
            10.,
            t.warn_text,
        ));
    }

    let error_bar: AnyElement = match &app.env_batch_error {
        Some(err) => row()
            .mx(px(16.))
            .mt(px(10.))
            .px(px(10.))
            .py(px(8.))
            .gap(px(7.))
            .rounded(px(8.))
            .bg(t.danger_soft)
            .border_1()
            .border_color(alpha_hex(0xf87171, 0.28))
            .child(icon(Ic::Alert, t.danger_text, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(err.clone(), 11., t.danger_text)),
            )
            .into_any_element(),
        None => div().into_any_element(),
    };

    let footer = row()
        .justify_between()
        .items_center()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .gap(px(8.))
        .child(normal(
            "应用后写入本地 state.json；Esc 取消。",
            10.5,
            t.text_faint,
        ))
        .child(
            row()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Secondary, None, "取消", 32., false)
                        .id("env-batch-cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.close_env_batch_editor(cx))),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Check), "应用更改", 32., false)
                        .id("env-batch-apply")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.apply_env_batch_edit(window, cx)),
                        ),
                ),
        );

    let panel = col()
        .id("env-batch-panel")
        .w(px(680.))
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
        .child(header)
        .child(editor)
        .child(hints)
        .child(error_bar)
        .child(footer);

    div()
        .id("env-batch-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_env_batch_editor(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_env_batch_editor(cx)),
        )
        .child(panel)
        .into_any_element()
}

fn tip_card(t: &Tokens) -> AnyElement {
    let t = *t;
    row()
        .flex_none()
        .items_start()
        .gap(px(9.))
        .px(px(13.))
        .py(px(11.))
        .rounded(px(12.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Shield, t.accent_text, 15.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold("Secret 变量自动保护", 12., t.text))
                .child(paragraph(
                    "值默认掩码显示；导出配置数据包时自动剔除，日志与历史记录中脱敏。",
                    11.,
                    t.text_muted,
                )),
        )
        .into_any_element()
}
