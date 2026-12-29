//! 本地 Mock 服务设置（MOCK-02 / MOCK-03 / MOCK-07 / MOCK-08）：
//! 服务启停与端口 / CORS / 延迟 / 可选 HTTPS、Mock 规则管理与编辑、请求日志。

use crate::app::{ApilogueApp, SettingsTab};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let running = app.mock_server.is_some();
    let logs = app
        .mock_server
        .as_ref()
        .map(|server| server.logs())
        .unwrap_or_default();
    let enabled_rules = app.mock.rules.iter().filter(|r| r.enabled).count();

    let header_right = row()
        .gap(px(6.))
        .child(pill(
            &t,
            if running { Tone::Ok } else { Tone::Neutral },
            Some(Ic::Terminal),
            if running {
                format!("运行中 · {}", app.mock_base_url)
            } else {
                "已停止".to_string()
            },
        ))
        .into_any_element();

    let main = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(16.))
        .px(px(24.))
        .pb(px(14.))
        .child(page_head(
            &t,
            "本地 Mock 服务",
            "内置 HTTP Mock 服务：仅监听 127.0.0.1，按保存的响应示例返回状态码、Headers 与模板响应体，支持环境 / 动态变量、延迟、CORS 与可选 HTTPS",
            Some(header_right),
        ))
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .items_start()
                .gap(px(14.))
                .child(
                    col()
                        .id("mock-main-scroll")
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .h_full()
                        .overflow_y_scroll()
                        .child(
                            col()
                                .flex_none()
                                .w_full()
                                .gap(px(12.))
                                .child(server_card(app, &t, cx, running, enabled_rules))
                                .child(rules_card(app, &t, cx)),
                        ),
                )
                .child(
                    col()
                        .flex_none()
                        .w(px(360.))
                        .min_w(px(360.))
                        .max_w(px(360.))
                        .h_full()
                        .gap(px(12.))
                        .child(overview_card(app, &t, running, enabled_rules))
                        .child(logs_card(app, &t, &logs, cx)),
                ),
        );

    settings_page(&t, SettingsTab::Mock, main.into_any_element(), cx)
}

fn card_head(
    t: &Tokens,
    ic: Ic,
    title: &'static str,
    right: impl Into<SharedString>,
) -> AnyElement {
    row()
        .justify_between()
        .px(px(16.))
        .pt(px(13.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(ic, t.text_muted, 14.))
                .child(bold(title, 12.5, t.text)),
        )
        .child(normal(right, 11., t.text_faint))
        .into_any_element()
}

fn mock_input(entity: &Entity<InputState>, t: &Tokens, mono: bool) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(32.))
        .w_full()
        .text_size(px(11.5))
        .text_color(t.text);
    let input = if mono {
        input.font_family(mono_family())
    } else {
        input
    };
    row()
        .h(px(34.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(div().flex_1().min_w(px(0.)).child(input))
}

fn field(t: &Tokens, label: &'static str, content: Div) -> Div {
    col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(5.))
        .child(normal(label, 11., t.text_muted))
        .child(content)
}

fn fixed_field(t: &Tokens, label: &'static str, width: f32, content: Div) -> Div {
    col()
        .flex_none()
        .w(px(width))
        .gap(px(5.))
        .child(normal(label, 11., t.text_muted))
        .child(content)
}

fn toggle_pill(
    t: &Tokens,
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    active: bool,
    cx: &mut Context<ApilogueApp>,
    on_click: impl Fn(&mut ApilogueApp, &mut Context<ApilogueApp>) + 'static,
) -> AnyElement {
    let mut el = row()
        .id(id)
        .items_start()
        .gap(px(8.))
        .p(px(9.))
        .rounded(px(9.))
        .bg(if active { t.accent_soft } else { t.panel_2 })
        .border_1()
        .border_color(if active { t.accent_line } else { t.line })
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .child(checkbox_box(active, t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(title, 11.5, if active { t.accent_text } else { t.text }))
                .child(paragraph(desc.to_string(), 10., t.text_muted)),
        );
    el = el.on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)));
    el.into_any_element()
}

fn server_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    running: bool,
    enabled_rules: usize,
) -> AnyElement {
    let mut body = col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(16.))
        .gap(px(12.));

    // Status strip.
    body = body.child(
        row()
            .items_start()
            .gap(px(10.))
            .p(px(11.))
            .rounded(px(9.))
            .bg(if running { t.ok_soft } else { t.panel_2 })
            .border_1()
            .border_color(if running { t.accent_line } else { t.line })
            .child(icon(
                if running { Ic::Terminal } else { Ic::Info },
                if running { t.ok_text } else { t.text_faint },
                15.,
            ))
            .child(
                col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(3.))
                    .child(semibold(
                        if running {
                            format!("Mock 服务运行中：{}", app.mock_base_url)
                        } else {
                            "Mock 服务已停止".to_string()
                        },
                        12.,
                        if running { t.ok_text } else { t.text_2 },
                    ))
                    .child(paragraph(
                        if running {
                            "使用上方地址作为请求 URL 即可访问；修改配置 / 规则 / 示例 / 环境变量后需重新启动服务生效。仅监听 127.0.0.1。"
                        } else {
                            "点击「启动服务」后在 127.0.0.1 上启动内置 HTTP 服务；端口被占用且开启自动换端口时会自动尝试后续端口（最多 +20）。"
                        },
                        10.5,
                        if running { t.ok_text } else { t.text_muted },
                    )),
            ),
    );

    // Port / delay / toggles row.
    body = body
        .child(
            row()
                .items_start()
                .gap(px(12.))
                .child(fixed_field(
                    t,
                    "端口（1–65535）",
                    120.,
                    mock_input(&app.mock_port_input, t, true),
                ))
                .child(fixed_field(
                    t,
                    "默认延迟（毫秒，0–60000）",
                    170.,
                    mock_input(&app.mock_delay_input, t, true),
                ))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(5.))
                        .child(normal("监听与传输", 11., t.text_muted))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(
                                    button(
                                        t,
                                        if running {
                                            BtnKind::Soft
                                        } else {
                                            BtnKind::Secondary
                                        },
                                        Some(Ic::Folder),
                                        if app.mock.auto_port {
                                            "自动换端口：开"
                                        } else {
                                            "自动换端口：关"
                                        },
                                        30.,
                                        true,
                                    )
                                    .id("mock-toggle-auto-port")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_mock_auto_port(cx)
                                    })),
                                )
                                .child(
                                    button(
                                        t,
                                        if app.mock.cors_enabled {
                                            BtnKind::Soft
                                        } else {
                                            BtnKind::Secondary
                                        },
                                        Some(Ic::Globe),
                                        if app.mock.cors_enabled {
                                            "CORS：开"
                                        } else {
                                            "CORS：关"
                                        },
                                        30.,
                                        true,
                                    )
                                    .id("mock-toggle-cors")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_mock_cors(cx)
                                    })),
                                ),
                        ),
                ),
        )
        .child(
            row()
                .items_start()
                .gap(px(8.))
                .child(
                    col()
                        .gap(px(5.))
                        .child(normal("Mock 环境（模板变量来源）", 11., t.text_muted))
                        .child({
                            let follow = app.mock.environment_id.trim().is_empty();
                            let mut chips = row().flex_wrap().gap(px(6.)).child(
                                button(
                                    t,
                                    if follow { BtnKind::Soft } else { BtnKind::Secondary },
                                    Some(Ic::Check),
                                    "跟随当前激活环境",
                                    28.,
                                    true,
                                )
                                .id("mock-env-active")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_mock_environment("", cx)
                                })),
                            );
                            for env in &app.environments {
                                let active = app.mock.environment_id == env.id;
                                chips = chips.child(
                                    button(
                                        t,
                                        if active { BtnKind::Soft } else { BtnKind::Secondary },
                                        None,
                                        &env.name,
                                        28.,
                                        true,
                                    )
                                    .id(SharedString::from(format!("mock-env-{}", env.id)))
                                    .on_click(cx.listener({
                                        let id = env.id.clone();
                                        move |this, _, _, cx| {
                                            this.set_mock_environment(&id, cx)
                                        }
                                    })),
                                );
                            }
                            chips
                        }),
                ),
        )
        .child(toggle_pill(
            t,
            "mock-toggle-https",
            "可选 HTTPS（PKCS#12 服务器证书）",
            "默认仅 HTTP 明文监听 127.0.0.1；开启后需要提供 PKCS#12（.p12/.pfx）服务器身份文件与密码，启动后地址为 https://127.0.0.1:端口。",
            app.mock.https_enabled,
            cx,
            |this, cx| this.toggle_mock_https(cx),
        ));

    if app.mock.https_enabled {
        body = body.child(
            row()
                .items_start()
                .gap(px(12.))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(5.))
                        .child(normal("PKCS#12 服务器证书（.p12 / .pfx）", 11., t.text_muted))
                        .child(
                            row()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(mock_input(&app.mock_identity_input, t, true)),
                                )
                                .child(
                                    button(
                                        t,
                                        BtnKind::Secondary,
                                        Some(Ic::Folder),
                                        "选择文件…",
                                        30.,
                                        true,
                                    )
                                    .id("mock-identity-pick")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_mock_identity_file(window, cx)
                                    })),
                                ),
                        ),
                )
                .child(
                    col()
                        .flex_none()
                        .w(px(200.))
                        .gap(px(5.))
                        .child(normal("PKCS#12 密码（保存时加密）", 11., t.text_muted))
                        .child(mock_input(&app.mock_identity_pass_input, t, false)),
                ),
        );
    }

    // Start / stop / feedback.
    let start_btn: AnyElement = if running {
        button(t, BtnKind::DangerSoft, Some(Ic::Close), "停止服务", 32., false)
            .id("mock-stop")
            .on_click(cx.listener(|this, _, _, cx| this.stop_mock_server(cx)))
            .into_any_element()
    } else {
        button(t, BtnKind::Primary, Some(Ic::Play), "启动服务", 32., false)
            .id("mock-start")
            .on_click(cx.listener(|this, _, _, cx| this.start_mock_server(cx)))
            .into_any_element()
    };

    body = body.child(
        row()
            .items_center()
            .gap(px(10.))
            .child(start_btn)
            .child(normal(
                format!(
                    "路由来自已启用规则：{} 条（共 {} 条规则）；修改后需重启服务生效",
                    enabled_rules,
                    app.mock.rules.len()
                ),
                10.5,
                t.text_faint,
            )),
    );

    if let Some((ok, msg)) = &app.mock_feedback {
        let (ic, fg, bg) = if *ok {
            (Ic::Check, t.ok_text, t.ok_soft)
        } else {
            (Ic::Alert, t.danger_text, t.danger_soft)
        };
        body = body.child(
            row()
                .items_start()
                .gap(px(7.))
                .p(px(9.))
                .rounded(px(8.))
                .bg(bg)
                .child(icon(ic, fg, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(msg.clone(), 10.5, fg)),
                ),
        );
    }

    card(t)
        .child(card_head(
            t,
            Ic::Terminal,
            "Mock 服务",
            "MOCK-02 / 03 / 07 / 08 · 本机设置",
        ))
        .child(body)
        .into_any_element()
}

fn rules_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let selected_id = app.mock_selected_rule.clone();
    let mut body = col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(16.))
        .gap(px(10.))
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "规则绑定「集合 / 请求」并从其保存的响应示例返回响应：可覆盖示例名（留空=最新示例）、方法、路径（支持 :param 与末尾 *）、状态码与延迟；响应体 / Header 支持 {{变量}} 与 {{$guid}} 等动态变量（使用上方 Mock 环境变量）。",
                        10.5,
                        t.text_muted,
                    )),
                )
                .child(
                    button(t, BtnKind::Secondary, Some(Ic::Plus), "从响应示例添加规则", 30., true)
                        .id("mock-add-rules")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_mock_rules_from_examples(window, cx)
                        })),
                ),
        );

    if app.mock.rules.is_empty() {
        body = body.child(
            row()
                .items_start()
                .gap(px(8.))
                .p(px(12.))
                .rounded(px(9.))
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(icon(Ic::Info, t.text_faint, 14.))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(3.))
                        .child(semibold("还没有 Mock 规则", 12., t.text_2))
                        .child(paragraph(
                            "先在请求的响应工具栏点击「保存示例」保存至少一个响应示例，再点击右上角「从响应示例添加规则」自动为每个带示例的请求生成一条规则。",
                            10.5,
                            t.text_faint,
                        )),
                ),
        );
    } else {
        let mut list = col().gap(px(5.));
        for (idx, rule) in app.mock.rules.iter().enumerate() {
            let selected = selected_id.as_deref() == Some(rule.id.as_str());
            let request_name = app
                .collections
                .iter()
                .find(|c| c.id == rule.collection_id)
                .and_then(|c| c.requests.iter().find(|r| r.id == rule.request_id))
                .map(|r| r.name.clone())
                .unwrap_or_else(|| "（请求已删除）".to_string());
            let example_label = if rule.example_name.trim().is_empty() {
                "最新示例".to_string()
            } else {
                rule.example_name.trim().to_string()
            };
            let method_label = if rule.method.trim().is_empty() {
                "请求方法".to_string()
            } else {
                rule.method.trim().to_ascii_uppercase()
            };
            let path_label = if rule.path.trim().is_empty() {
                "自动推导路径".to_string()
            } else {
                rule.path.trim().to_string()
            };
            let status_label = if rule.status == 0 {
                "示例状态码".to_string()
            } else {
                rule.status.to_string()
            };
            let delay_label = if rule.delay_ms == 0 {
                format!("延迟 {} ms（默认）", app.mock.default_delay_ms)
            } else {
                format!("延迟 {} ms", rule.delay_ms)
            };
            let row_el = row()
                .items_center()
                .gap(px(8.))
                .p(px(7.))
                .rounded(px(8.))
                .bg(if selected { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if selected { t.accent_line } else { t.line })
                .child(
                    div()
                        .id(SharedString::from(format!("mock-rule-toggle-{idx}")))
                        .flex_none()
                        .cursor_pointer()
                        .on_click(cx.listener({
                            let id = rule.id.clone();
                            move |this, _, _, cx| this.toggle_mock_rule(&id, cx)
                        }))
                        .child(checkbox_box(rule.enabled, t)),
                )
                .child(
                    col()
                        .id(SharedString::from(format!("mock-rule-select-{idx}")))
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .cursor_pointer()
                        .on_click(cx.listener({
                            let id = rule.id.clone();
                            move |this, _, window, cx| this.select_mock_rule(&id, window, cx)
                        }))
                        .child(
                            row()
                                .gap(px(7.))
                                .child(semibold(
                                    if rule.name.trim().is_empty() {
                                        rule.id.clone()
                                    } else {
                                        rule.name.clone()
                                    },
                                    11.5,
                                    if rule.enabled { t.text } else { t.text_faint },
                                ))
                                .child(tag(t, t.panel, t.text_muted, method_label))
                                .child(
                                    div()
                                        .min_w(px(0.))
                                        .flex_1()
                                        .overflow_hidden()
                                        .child(mono(path_label, 10.5, t.text_2, FontWeight::MEDIUM))
                                        .text_ellipsis(),
                                ),
                        )
                        .child(
                            row()
                                .gap(px(8.))
                                .child(normal(format!("请求：{request_name}"), 10., t.text_faint))
                                .child(normal(format!("示例：{example_label}"), 10., t.text_faint))
                                .child(normal(format!("状态：{status_label}"), 10., t.text_faint))
                                .child(normal(delay_label, 10., t.text_faint)),
                        ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("mock-rule-del-{idx}")))
                        .flex_none()
                        .cursor_pointer()
                        .child(icon(Ic::Trash, t.text_faint, 13.))
                        .on_click(cx.listener({
                            let id = rule.id.clone();
                            move |this, _, window, cx| this.delete_mock_rule(&id, window, cx)
                        })),
                );
            list = list.child(row_el);
        }
        body = body.child(
            col()
                .id("mock-rules-scroll")
                .max_h(px(230.))
                .overflow_y_scroll()
                .child(list),
        );

        // Selected rule editor.
        let has_selected = selected_id
            .as_deref()
            .map(|id| app.mock.rules.iter().any(|r| r.id == id))
            .unwrap_or(false);
        if has_selected {
            body = body
                .child(div().w_full().h(px(1.)).bg(t.line))
                .child(
                    row()
                        .items_start()
                        .gap(px(10.))
                        .child(field(
                            t,
                            "规则名称（留空保留原名称）",
                            mock_input(&app.mock_rule_name_input, t, false),
                        ))
                        .child(fixed_field(
                            t,
                            "方法覆盖",
                            100.,
                            mock_input(&app.mock_rule_method_input, t, true),
                        ))
                        .child(field(
                            t,
                            "路径覆盖（/v1/users/:id）",
                            mock_input(&app.mock_rule_path_input, t, true),
                        )),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(10.))
                        .child(field(
                            t,
                            "示例名（留空=最新；支持部分匹配）",
                            mock_input(&app.mock_rule_example_input, t, false),
                        ))
                        .child(fixed_field(
                            t,
                            "状态码覆盖",
                            100.,
                            mock_input(&app.mock_rule_status_input, t, true),
                        ))
                        .child(fixed_field(
                            t,
                            "延迟（毫秒）",
                            100.,
                            mock_input(&app.mock_rule_delay_input, t, true),
                        ))
                        .child(
                            col()
                                .flex_none()
                                .gap(px(5.))
                                .child(normal("操作", 11., t.text_muted))
                                .child(
                                    button(t, BtnKind::Primary, Some(Ic::Check), "保存规则", 34., true)
                                        .id("mock-rule-save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_mock_rule(cx)
                                        })),
                                ),
                        ),
                )
                .child(normal(
                    "保存规则会写入 state.json；服务运行中时需点击「停止服务」后重新启动以加载新规则。",
                    10.5,
                    t.text_faint,
                ));
        } else {
            body = body.child(normal(
                "点击上方规则可编辑名称 / 方法 / 路径 / 示例名 / 状态码 / 延迟；勾选框可直接启用或停用规则。",
                10.5,
                t.text_faint,
            ));
        }
    }

    card(t)
        .child(card_head(
            t,
            Ic::Layers,
            "Mock 规则",
            format!(
                "{} / {} 启用 · MOCK-03",
                app.mock.rules.iter().filter(|r| r.enabled).count(),
                app.mock.rules.len()
            ),
        ))
        .child(body)
        .into_any_element()
}

fn overview_card(
    app: &ApilogueApp,
    t: &Tokens,
    running: bool,
    enabled_rules: usize,
) -> AnyElement {
    let env_label = if app.mock.environment_id.trim().is_empty() {
        let active = app
            .environments
            .iter()
            .find(|e| e.id == app.active_environment)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| "未选择".to_string());
        format!("跟随当前激活环境（{active}）")
    } else {
        app.environments
            .iter()
            .find(|e| e.id == app.mock.environment_id)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| format!("未知环境（{}）", app.mock.environment_id))
    };
    let info_row = |label: &'static str, value: String, color: Rgba| -> AnyElement {
        row()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .flex_none()
                    .w(px(82.))
                    .child(normal(label, 11., t.text_muted)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(value, 11.5, color)),
            )
            .into_any_element()
    };
    card(t)
        .child(card_head(t, Ic::Zap, "运行概览", "MOCK-07"))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .gap(px(8.))
                .child(info_row(
                    "状态",
                    if running {
                        format!("运行中 · {}", app.mock_base_url)
                    } else {
                        "已停止".to_string()
                    },
                    if running { t.ok_text } else { t.text_muted },
                ))
                .child(info_row(
                    "监听地址",
                    "127.0.0.1（仅本机）".to_string(),
                    t.text_2,
                ))
                .child(info_row(
                    "端口",
                    if running {
                        app.mock_server
                            .as_ref()
                            .map(|s| s.local_addr().port().to_string())
                            .unwrap_or_else(|| app.mock.port.to_string())
                    } else {
                        format!(
                            "{}{}",
                            app.mock.port,
                            if app.mock.auto_port {
                                "（占用时自动 +1..+20）"
                            } else {
                                "（占用时报错）"
                            }
                        )
                    },
                    t.text_2,
                ))
                .child(info_row(
                    "路由",
                    format!("{} 条启用 / {} 条规则", enabled_rules, app.mock.rules.len()),
                    t.text_2,
                ))
                .child(info_row("环境", env_label, t.text_2))
                .child(info_row(
                    "传输与 CORS",
                    format!(
                        "{}{}{}",
                        if app.mock.https_enabled {
                            "HTTPS（PKCS#12）"
                        } else {
                            "HTTP"
                        },
                        " · ",
                        if app.mock.cors_enabled {
                            "CORS 开启"
                        } else {
                            "CORS 关闭"
                        }
                    ),
                    t.text_2,
                ))
                .child(info_row(
                    "默认延迟",
                    format!("{} ms", app.mock.default_delay_ms),
                    t.text_2,
                ))
                .child(div().w_full().h(px(1.)).bg(t.line))
                .child(paragraph(
                    "配置与规则仅保存在本机 state.json（Mock HTTPS 密码加密），不随 .apilogue 或 WebDAV 同步。",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn logs_card(
    _app: &ApilogueApp,
    t: &Tokens,
    logs: &[apilogue_mock::MockRequestLog],
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let mut list = col().px(px(12.)).pb(px(10.)).gap(px(6.));
    if logs.is_empty() {
        list = list.child(
            col()
                .gap(px(4.))
                .pt(px(8.))
                .child(paragraph(
                    "暂无请求日志。启动服务后使用返回地址发起请求，日志会实时显示在这里（最多保留 200 条，最新在前）。",
                    10.5,
                    t.text_faint,
                )),
        );
    } else {
        for entry in logs {
            let status_color = if entry.status >= 500 {
                t.danger_text
            } else if entry.status >= 400 {
                t.warn_text
            } else if entry.matched {
                t.ok_text
            } else {
                t.text_muted
            };
            list = list.child(
                col()
                    .gap(px(2.))
                    .p(px(7.))
                    .rounded(px(7.))
                    .bg(t.panel_2)
                    .border_1()
                    .border_color(t.line)
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .child(mono(
                                entry.method.clone(),
                                10.,
                                t.text_2,
                                FontWeight::SEMIBOLD,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .overflow_hidden()
                                    .child(mono(
                                        entry.path.clone(),
                                        10.5,
                                        t.text,
                                        FontWeight::MEDIUM,
                                    ))
                                    .text_ellipsis(),
                            )
                            .child(mono(
                                entry.status.to_string(),
                                10.5,
                                status_color,
                                FontWeight::BOLD,
                            ))
                            .child(mono(
                                format!("{} ms", entry.elapsed_ms),
                                10.,
                                t.text_faint,
                                FontWeight::MEDIUM,
                            )),
                    )
                    .child(
                        row()
                            .gap(px(6.))
                            .child(normal(
                                if entry.route_name.is_empty() {
                                    entry.note.clone()
                                } else {
                                    format!("{} · {}", entry.note, entry.route_name)
                                },
                                9.5,
                                if entry.matched { t.text_muted } else { t.warn_text },
                            )),
                    ),
            );
        }
    }

    card(t)
        .flex_1()
        .min_h(px(0.))
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .gap(px(8.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Clock, t.text_muted, 14.))
                        .child(bold("请求日志", 12.5, t.text)),
                )
                .child(
                    row()
                        .gap(px(4.))
                        .child(
                            row()
                                .id("mock-logs-refresh")
                                .h(px(24.))
                                .px(px(7.))
                                .gap(px(4.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(t.panel_2))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_mock_logs(cx)
                                }))
                                .child(icon(Ic::Refresh, t.text_muted, 11.))
                                .child(normal("刷新", 10., t.text_muted)),
                        )
                        .child(
                            row()
                                .id("mock-logs-clear")
                                .h(px(24.))
                                .px(px(7.))
                                .gap(px(4.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(t.panel_2))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_mock_logs(cx)
                                }))
                                .child(icon(Ic::Trash, t.text_muted, 11.))
                                .child(normal("清空", 10., t.text_muted)),
                        ),
                ),
        )
        .child(
            col()
                .id("mock-logs-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .pt(px(8.))
                .child(list),
        )
        .into_any_element()
}
