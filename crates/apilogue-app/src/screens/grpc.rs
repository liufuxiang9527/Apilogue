//! PRO-06 / PRO-10 · gRPC 调试器（Proto / 服务反射、方法浏览、Metadata、四类调用与状态详情）

use crate::app::{ApilogueApp, MainScreen};
use crate::grpc::{
    grpc_effective_content_type, grpc_kind_label, GrpcCallPhase, GrpcLogDirection,
    GrpcPayloadEncoding,
};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_grpc::GrpcCompression;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::*;
use crate::scale::px;

fn grpc_input(entity: &Entity<InputState>, t: &Tokens, mono_font: bool) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(12.))
        .text_color(t.text);
    let input = if mono_font {
        input.font_family(mono_family())
    } else {
        input
    };
    row()
        .h(px(32.))
        .px(px(10.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(input)
}

fn grpc_textarea(
    entity: &Entity<TextareaState>,
    t: &Tokens,
    height: Option<f32>,
) -> Div {
    let mut area = div()
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .px(px(8.))
        .py(px(6.))
        .child(
            Textarea::new(entity)
                .appearance(false)
                .bordered(false)
                .w_full()
                .h_full()
                .text_size(px(12.))
                .font_family(mono_family())
                .text_color(t.text),
        );
    area = if let Some(height) = height {
        area.w_full().h(px(height))
    } else {
        area.flex_1().w_full().min_h(px(90.))
    };
    area
}

fn field_label(text: &str, t: &Tokens) -> Div {
    normal(text, 10.5, t.text_faint)
}

fn toggle_chip(label: &'static str, active: bool, t: &Tokens) -> Div {
    let base = row()
        .h(px(30.))
        .px(px(10.))
        .gap(px(5.))
        .rounded(px(8.))
        .border_1()
        .cursor_pointer();
    if active {
        base.bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(icon(Ic::Check, t.accent_text, 11.))
            .child(normal(label, 11., t.accent_text))
    } else {
        base.bg(t.input)
            .border_color(t.line)
            .hover(move |s| s.bg(t.panel_2))
            .child(normal(label, 11., t.text_muted))
    }
}

fn log_text_color(direction: GrpcLogDirection, t: &Tokens) -> Rgba {
    match direction {
        GrpcLogDirection::System => t.text_muted,
        GrpcLogDirection::Outgoing => t.accent_text,
        GrpcLogDirection::Incoming => t.ok_text,
    }
}

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let active = app.grpc_phase.is_active();
    let streaming_request = app
        .grpc_call_kind
        .map(|k| k.request_streaming())
        .unwrap_or(false);
    let status_tone = match app.grpc_phase {
        GrpcCallPhase::Idle => Tone::Neutral,
        GrpcCallPhase::Starting | GrpcCallPhase::Open => Tone::Warn,
        GrpcCallPhase::Ok => Tone::Ok,
        GrpcCallPhase::Error => Tone::Danger,
    };

    let header = row()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(bold("gRPC 调试", 19., t.text))
                .child(normal(
                    "加载 .proto 或通过服务反射发现方法，支持 Unary / 服务端流 / 客户端流 / 双向流、Metadata、Deadline 与 TLS/mTLS",
                    11.5,
                    t.text_muted,
                )),
        )
        .child(pill(
            &t,
            status_tone,
            Some(Ic::Layers),
            app.grpc_phase.label(),
        ))
        .child(
            button(
                &t,
                BtnKind::Secondary,
                Some(Ic::History),
                "清空记录",
                30.,
                true,
            )
            .id("grpc-clear-logs")
            .on_click(cx.listener(|this, _, _, cx| this.grpc_clear_logs(cx))),
        );

    let selected = app
        .grpc_selected_method
        .as_deref()
        .and_then(|path| app.grpc_methods.iter().find(|m| m.full_path == path))
        .cloned();

    let mut feedback_bar: Option<AnyElement> = None;
    if let Some((ok, msg)) = &app.grpc_feedback {
        let (ic, fg) = if *ok {
            (Ic::Check, t.ok_text)
        } else {
            (Ic::Alert, t.danger_text)
        };
        feedback_bar = Some(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(ic, fg, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(msg.clone(), 11., fg)),
                )
                .into_any_element(),
        );
    }

    /* ---------------------------- connection card ---------------------------- */

    let mut feature_chips = row()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .id("grpc-tls-toggle")
                .on_click(cx.listener(|this, _, _, cx| this.toggle_grpc_use_tls(cx)))
                .child(toggle_chip(
                    if app.grpc_use_tls { "TLS" } else { "明文 h2c" },
                    app.grpc_use_tls,
                    &t,
                )),
        )
        .child(
            div()
                .id("grpc-verify-toggle")
                .on_click(cx.listener(|this, _, _, cx| this.toggle_grpc_verify_tls(cx)))
                .child(toggle_chip(
                    if app.grpc_verify_tls {
                        "校验证书"
                    } else {
                        "跳过校验"
                    },
                    app.grpc_verify_tls,
                    &t,
                )),
        );
    for compression in GrpcCompression::ALL {
        feature_chips = feature_chips.child(
            div()
                .id(format!("grpc-compression-{}", compression.id()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_grpc_compression(compression, cx)
                }))
                .child(toggle_chip(
                    compression.label(),
                    app.grpc_compression == compression,
                    &t,
                )),
        );
    }
    let mut payload_chips = row().items_center().gap(px(6.));
    for encoding in GrpcPayloadEncoding::ALL {
        payload_chips = payload_chips.child(
            div()
                .id(format!("grpc-payload-{}", encoding.id()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_grpc_payload_encoding(encoding, cx)
                }))
                .child(toggle_chip(
                    encoding.label(),
                    app.grpc_payload_encoding == encoding,
                    &t,
                )),
        );
    }
    let payload_content_type = grpc_effective_content_type(
        app.grpc_payload_encoding,
        app.grpc_content_subtype_input.read(cx).value().trim(),
    );
    let payload_chips = payload_chips.child(normal(
        payload_content_type.clone(),
        10.,
        t.text_faint,
    ));

    let mut conn_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(9.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Layers, t.accent_text, 14.))
                .child(semibold("连接与 Schema", 12.5, t.text))
                .child(div().flex_1())
                .child(if let Some(summary) = &app.grpc_schema_summary {
                    pill(&t, Tone::Ok, Some(Ic::Check), summary.clone())
                } else {
                    pill(&t, Tone::Neutral, None, "尚未加载 Schema")
                }),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("服务器地址", &t))
                .child(div().flex_1().min_w(px(0.)).child(grpc_input(&app.grpc_target_input, &t, true)))
                .child(feature_chips),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("Proto 文件", &t))
                .child(div().flex_1().min_w(px(0.)).child(grpc_input(&app.grpc_proto_input, &t, true)))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Folder), "选择…", 30., true)
                        .id("grpc-pick-proto")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.grpc_pick_proto_file(window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Upload), "加载 Proto", 30., true)
                        .id("grpc-load-proto")
                        .on_click(cx.listener(|this, _, _, cx| this.grpc_load_proto(cx))),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Refresh), "服务反射", 30., true)
                        .id("grpc-reflect")
                        .on_click(cx.listener(|this, _, _, cx| this.grpc_reflect(cx))),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("导入路径", &t))
                .child(div().flex_1().min_w(px(0.)).child(grpc_input(&app.grpc_import_paths_input, &t, true)))
                .child(field_label("Deadline ms", &t))
                .child(div().w(px(130.)).child(grpc_input(&app.grpc_deadline_input, &t, true))),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("负载编码", &t))
                .child(payload_chips),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("Content Subtype", &t))
                .child(
                    div()
                        .w(px(220.))
                        .child(grpc_input(&app.grpc_content_subtype_input, &t, true)),
                )
                .child(normal(payload_content_type, 10., t.text_faint)),
        )
        .child(
            col()
                .gap(px(4.))
                .child(field_label(
                    "Metadata（每行 key: value；-bin 可填 Base64 或原始文本，支持 {{变量}}）",
                    &t,
                ))
                .child(grpc_textarea(&app.grpc_metadata_input, &t, Some(64.))),
        );

    if let Some(bar) = feedback_bar {
        conn_card = conn_card.child(bar);
    }

    if let Some(method) = &selected {
        conn_card = conn_card.child(
            row()
                .items_center()
                .gap(px(7.))
                .rounded(px(8.))
                .bg(t.bg_2)
                .px(px(9.))
                .py(px(6.))
                .child(pill(
                    &t,
                    Tone::Neutral,
                    None,
                    grpc_kind_label(method.kind),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(mono(method.full_path.clone(), 11.5, t.text, FontWeight::NORMAL)),
                )
                .child(normal(
                    format!("{} → {}", method.input_type, method.output_type),
                    10.,
                    t.text_faint,
                )),
        );
    }

    /* ------------------------------- request card ---------------------------- */

    let can_send = active && streaming_request;
    let mut action_buttons = row().items_center().gap(px(6.)).child(
        button(&t, BtnKind::Secondary, Some(Ic::Braces), "填充示例", 30., true)
            .id("grpc-fill-example")
            .on_click(cx.listener(|this, _, window, cx| {
                this.grpc_fill_example(window, cx)
            })),
    );
    if can_send {
        action_buttons = action_buttons
            .child(
                button(&t, BtnKind::Primary, Some(Ic::Send), "发送消息", 30., true)
                    .id("grpc-send-message")
                    .on_click(cx.listener(|this, _, _, cx| this.grpc_send_message(cx))),
            )
            .child(
                button(&t, BtnKind::Secondary, Some(Ic::Check), "结束发送", 30., true)
                    .id("grpc-half-close")
                    .on_click(cx.listener(|this, _, _, cx| this.grpc_half_close(cx))),
            )
            .child(
                button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "取消调用", 30., true)
                    .id("grpc-cancel-call")
                    .on_click(cx.listener(|this, _, _, cx| this.grpc_cancel_call(cx))),
            );
    } else if active {
        action_buttons = action_buttons.child(
            button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "取消调用", 30., true)
                .id("grpc-cancel-call")
                .on_click(cx.listener(|this, _, _, cx| this.grpc_cancel_call(cx))),
        );
    } else {
        action_buttons = action_buttons.child(
            button(&t, BtnKind::Primary, Some(Ic::Send), "开始调用", 30., true)
                .id("grpc-start-call")
                .on_click(cx.listener(|this, _, _, cx| this.grpc_start_call(cx))),
        );
    }

    let request_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(8.))
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(icon(Ic::Braces, t.accent_text, 14.))
                .child(semibold("请求消息（JSON）", 12.5, t.text))
                .child(if can_send {
                    pill(&t, Tone::Warn, None, "流式请求进行中")
                } else {
                    div()
                })
                .child(div().flex_1())
                .child(action_buttons),
        )
        .child(grpc_textarea(&app.grpc_request_input, &t, Some(150.)));

    /* -------------------------------- log card ------------------------------- */

    let mut log_rows = col().gap(px(7.)).px(px(2.)).py(px(2.));
    if app.grpc_logs.is_empty() {
        log_rows = log_rows.child(
            col()
                .items_center()
                .gap(px(5.))
                .py(px(20.))
                .child(icon(Ic::Terminal, t.text_faint, 18.))
                .child(normal("暂无调用日志", 11.5, t.text_muted))
                .child(normal(
                    "加载 proto / 服务反射后选择方法并点击「开始调用」",
                    10.,
                    t.text_faint,
                )),
        );
    } else {
        for (idx, entry) in app.grpc_logs.iter().enumerate() {
            let fg = log_text_color(entry.direction, &t);
            let dir_bg = match entry.direction {
                GrpcLogDirection::System => t.panel_2,
                GrpcLogDirection::Outgoing => t.accent_soft,
                GrpcLogDirection::Incoming => t.ok_soft,
            };
            log_rows = log_rows.child(
                col()
                    .id(SharedString::from(format!("grpc-log-{idx}")))
                    .w_full()
                    .gap(px(3.))
                    .rounded(px(8.))
                    .bg(t.bg_2)
                    .px(px(9.))
                    .py(px(7.))
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .child(mono(entry.time.clone(), 10., t.text_faint, FontWeight::NORMAL))
                            .child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .bg(dir_bg)
                                    .child(mono(entry.label.clone(), 9.5, fg, FontWeight::BOLD)),
                            )
                            .child(mono(
                                entry.direction.label(),
                                9.5,
                                t.text_faint,
                                FontWeight::NORMAL,
                            ))
                            .child(div().flex_1())
                            .child(mono(
                                format!("{} B", entry.bytes),
                                9.5,
                                t.text_faint,
                                FontWeight::NORMAL,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(11.5))
                            .line_height(relative(1.45))
                            .font_family(mono_family())
                            .text_color(if entry.direction == GrpcLogDirection::System {
                                t.text_muted
                            } else {
                                t.text
                            })
                            .child(SharedString::from(entry.text.clone())),
                    ),
            );
        }
    }

    let log_card = card(&t)
        .flex_1()
        .min_h(px(160.))
        .gap(px(6.))
        .child(
            row()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .px(px(14.))
                .pt(px(11.))
                .pb(px(6.))
                .child(icon(Ic::Terminal, t.text_muted, 13.))
                .child(semibold("调用日志", 12.5, t.text))
                .child(normal(format!("{} 条", app.grpc_logs.len()), 10.5, t.text_faint)),
        )
        .child(
            div()
                .id("grpc-logs-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .px(px(10.))
                .pb(px(10.))
                .child(log_rows),
        );

    /* ------------------------------ methods card ----------------------------- */

    let mut method_rows = col().gap(px(6.));
    if app.grpc_methods.is_empty() {
        method_rows = method_rows.child(
            col()
                .items_center()
                .gap(px(5.))
                .py(px(18.))
                .child(icon(Ic::Layers, t.text_faint, 18.))
                .child(normal("尚未发现方法", 11.5, t.text_muted))
                .child(normal(
                    "填写 .proto 文件后点击「加载 Proto」，或点击「服务反射」",
                    10.,
                    t.text_faint,
                )),
        );
    } else {
        for (idx, method) in app.grpc_methods.iter().enumerate() {
            let selected = app.grpc_selected_method.as_deref() == Some(method.full_path.as_str());
            let row_base = col()
                .id(SharedString::from(format!("grpc-method-{idx}")))
                .w_full()
                .gap(px(3.))
                .rounded(px(8.))
                .border_1()
                .px(px(9.))
                .py(px(7.))
                .cursor_pointer();
            let row_el = if selected {
                row_base
                    .bg(t.accent_soft)
                    .border_color(t.accent_line)
            } else {
                row_base
                    .bg(t.bg_2)
                    .border_color(t.line)
                    .hover(move |s| s.bg(t.panel_2))
            };
            let path = method.full_path.clone();
            method_rows = method_rows.child(
                row_el
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.grpc_select_method(path.clone(), cx)
                    }))
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(mono(method.name.clone(), 12., t.text, FontWeight::SEMIBOLD)),
                            )
                            .child(pill(
                                &t,
                                if method.kind.request_streaming() && method.kind.response_streaming() {
                                    Tone::Warn
                                } else if method.kind.request_streaming() || method.kind.response_streaming() {
                                    Tone::Ok
                                } else {
                                    Tone::Neutral
                                },
                                None,
                                method.kind.short_label(),
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .child(mono(method.service.clone(), 10., t.text_faint, FontWeight::NORMAL).truncate()),
                    ),
            );
        }
    }

    let methods_card = card(&t)
        .flex_1()
        .min_h(px(160.))
        .gap(px(6.))
        .child(
            row()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .px(px(14.))
                .pt(px(11.))
                .pb(px(6.))
                .child(icon(Ic::Layers, t.text_muted, 13.))
                .child(semibold("方法浏览", 12.5, t.text))
                .child(normal(format!("{} 个", app.grpc_methods.len()), 10.5, t.text_faint)),
        )
        .child(
            div()
                .id("grpc-methods-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .px(px(10.))
                .pb(px(10.))
                .child(method_rows),
        );

    /* ------------------------------ status card ------------------------------ */

    let mut status_rows = col().gap(px(5.));
    if let Some(status) = &app.grpc_last_status {
        let tone = if status.is_ok() { Tone::Ok } else { Tone::Danger };
        status_rows = status_rows.child(
            row()
                .items_center()
                .gap(px(7.))
                .child(pill(
                    &t,
                    tone,
                    Some(if status.is_ok() { Ic::Check } else { Ic::Alert }),
                    format!("{} {}", status.code, status.name),
                )),
        );
        if !status.message.trim().is_empty() {
            status_rows = status_rows.child(paragraph(status.message.clone(), 11.5, t.text));
        }
        if let Some(details) = &status.details {
            let pretty = serde_json::to_string_pretty(details)
                .unwrap_or_else(|_| details.to_string());
            status_rows = status_rows.child(
                div()
                    .id("grpc-status-details")
                    .w_full()
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .rounded(px(8.))
                    .bg(t.bg_2)
                    .border_1()
                    .border_color(t.line)
                    .px(px(9.))
                    .py(px(7.))
                    .text_size(px(10.5))
                    .font_family(mono_family())
                    .text_color(t.text_muted)
                    .child(SharedString::from(pretty)),
            );
        }
    } else {
        status_rows = status_rows.child(normal("尚未收到 gRPC 状态", 11.5, t.text_muted));
        status_rows = status_rows.child(normal(
            "状态码、错误消息与 grpc-status-details-bin 解码结果会显示在这里",
            10.,
            t.text_faint,
        ));
    }

    let status_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(7.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Shield, t.accent_text, 14.))
                .child(semibold("调用状态与错误详情", 12.5, t.text)),
        )
        .child(status_rows);

    let help_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(6.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Info, t.accent_text, 13.))
                .child(semibold("说明", 12., t.text)),
        )
        .child(paragraph(
            "• 服务反射先调用 grpc.reflection.v1alpha（失败自动回退 v1）读取全部 service 描述符。",
            10.5,
            t.text_faint,
        ))
        .child(paragraph(
            "• Metadata 支持普通键值与 -bin（Base64 或原始文本自动转换）；模板 {{变量}} 会按当前环境解析。",
            10.5,
            t.text_faint,
        ))
        .child(paragraph(
            "• TLS / mTLS 复用「代理与网络」页的自定义 CA 与 PKCS#12 客户端证书；可为每个调用设置 Deadline。",
            10.5,
            t.text_faint,
        ))
        .child(paragraph(
            "• 支持 google.protobuf.Timestamp / Duration / Any / Struct / Value / ListValue / FieldMask / Wrappers 与 google.rpc.* 错误详情。",
            10.5,
            t.text_faint,
        ));

    let left_col = col()
        .flex_1()
        .h_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .gap(px(12.))
        .child(conn_card)
        .child(request_card)
        .child(log_card);
    let right_col = col()
        .flex_none()
        .w(px(360.))
        .h_full()
        .min_h(px(0.))
        .gap(px(12.))
        .child(methods_card)
        .child(status_card)
        .child(help_card);

    let body = row()
        .flex_1()
        .min_h(px(0.))
        .gap(px(14.))
        .child(left_col)
        .child(right_col);

    col()
        .size_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(14.))
        .px(px(20.))
        .pb(px(12.))
        .gap(px(12.))
        .child(header)
        .child(body)
        .into_any_element()
}

#[allow(dead_code)]
fn _screen_marker(_: MainScreen) {}
