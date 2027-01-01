//! PRO-04 / PRO-09 · WebSocket 调试器（连接、消息收发、Ping/Pong、自动重连与保存的请求）

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use crate::ws::{filter_ws_logs, WsDirection, WsSendFormat, WsStatus};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::*;
use crate::scale::px;

fn ws_input(entity: &Entity<InputState>, t: &Tokens, mono_font: bool) -> Div {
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

fn ws_textarea(entity: &Entity<TextareaState>, t: &Tokens, height: f32) -> Div {
    div()
        .w_full()
        .h(px(height))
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
                .h_full()
                .w_full()
                .text_size(px(12.))
                .font_family(mono_family())
                .text_color(t.text),
        )
}

fn field_label(text: &str, t: &Tokens) -> Div {
    normal(text, 10.5, t.text_faint)
}

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let active = app.ws_status.is_active();
    let connected = app.ws_status.is_connected();
    let status_tone = match &app.ws_status {
        WsStatus::Connected { .. } => Tone::Ok,
        WsStatus::Connecting | WsStatus::Reconnecting { .. } => Tone::Warn,
        WsStatus::Disconnected => Tone::Neutral,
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
                .child(bold("WebSocket 调试", 19., t.text))
                .child(normal(
                    "建立 ws:// / wss:// 长连接，发送文本 / JSON / 二进制消息，记录收发消息并支持 Ping / Pong 与自动重连",
                    11.5,
                    t.text_muted,
                )),
        )
        .child(pill(
            &t,
            status_tone,
            Some(Ic::Plug),
            app.ws_status.label(),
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
            .id("ws-clear-logs-head")
            .on_click(cx.listener(|this, _, _, cx| this.ws_clear_logs(cx))),
        );

    /* ----------------------------- connection card ----------------------------- */

    let connect_btn = if active {
        button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "断开连接", 34., false)
    } else {
        button(&t, BtnKind::Primary, Some(Ic::Plug), "连接", 34., false)
    };

    let mut conn_feedback: Option<AnyElement> = None;
    if let Some((ok, msg)) = &app.ws_feedback {
        let (ic, fg) = if *ok {
            (Ic::Check, t.ok_text)
        } else {
            (Ic::Alert, t.danger_text)
        };
        conn_feedback = Some(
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

    let mut conn_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(9.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Plug, t.text_muted, 13.))
                .child(semibold("连接", 12.5, t.text))
                .child(div().flex_1())
                .child(normal(
                    if connected {
                        "消息将实时显示在下方记录中；服务器 Ping 会自动回复 Pong"
                    } else if active {
                        "正在建立连接 / 重连…"
                    } else {
                        "支持 {{变量}} 替换（URL 与 Headers）"
                    },
                    10.5,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w(px(0.)).child(ws_input(&app.ws_url_input, &t, true)))
                .child(
                    connect_btn
                        .id("ws-connect")
                        .on_click(cx.listener(|this, _, _, cx| this.ws_toggle_connection(cx))),
                ),
        );
    if let Some(feedback) = conn_feedback {
        conn_card = conn_card.child(
            div()
                .w_full()
                .p(px(7.))
                .rounded(px(7.))
                .bg(if app.ws_feedback.as_ref().is_some_and(|(ok, _)| *ok) {
                    t.ok_soft
                } else {
                    t.danger_soft
                })
                .child(feedback),
        );
    }

    /* ----------------------------- message log card ----------------------------- */

    let filter_text = app.ws_filter_input.read(cx).value().to_string();
    let filtered = filter_ws_logs(&app.ws_logs, &filter_text);
    let mut rows = col().w_full().gap(px(6.));
    for entry in filtered.iter().take(300) {
        let (dir_fg, dir_bg) = match entry.direction {
            WsDirection::Outgoing => (t.accent_text, t.accent_soft),
            WsDirection::Incoming => (t.ok_text, t.ok_soft),
            WsDirection::System => (t.text_muted, t.panel_2),
        };
        let kind_fg = match entry.kind.as_str() {
            "ERROR" => t.danger_text,
            "WARN" => t.warn_text,
            "PING" | "PONG" => t.warn_text,
            "CLOSE" | "CLOSED" | "DISCONNECTED" => t.text_muted,
            _ => t.text_2,
        };
        rows = rows.child(
            col()
                .w_full()
                .min_w(px(0.))
                .p(px(8.))
                .gap(px(4.))
                .rounded(px(8.))
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line)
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
                                .child(mono(entry.direction.label(), 9.5, dir_fg, FontWeight::BOLD)),
                        )
                        .child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .bg(t.panel)
                                .child(mono(entry.kind.clone(), 9.5, kind_fg, FontWeight::SEMIBOLD)),
                        )
                        .child(div().flex_1())
                        .child(mono(
                            format!("{} B", entry.bytes),
                            9.5,
                            t.text_faint,
                            FontWeight::NORMAL,
                        )),
                )
                .child(
                    paragraph(entry.text.clone(), 11.5, t.text)
                        .font_family(mono_family())
                        .line_height(relative(1.45)),
                ),
        );
    }
    let log_content: AnyElement = if app.ws_logs.is_empty() {
        col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .py(px(34.))
            .child(icon(Ic::Plug, t.text_faint, 22.))
            .child(normal("尚未连接或收发消息", 12., t.text_muted))
            .child(normal(
                "填写上方 WebSocket 地址并点击「连接」，随后在下方发送消息",
                10.5,
                t.text_faint,
            ))
            .into_any_element()
    } else if filtered.is_empty() {
        col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .py(px(28.))
            .child(normal(format!("没有匹配「{filter_text}」的消息"), 12., t.text_muted))
            .child(normal("筛选按方向 / 消息类型 / 内容进行大小写不敏感匹配", 10.5, t.text_faint))
            .into_any_element()
    } else {
        rows.into_any_element()
    };

    let log_card = card(&t)
        .flex_1()
        .min_h(px(0.))
        .child(
            row()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .px(px(14.))
                .pt(px(11.))
                .pb(px(8.))
                .child(icon(Ic::Terminal, t.text_muted, 13.))
                .child(semibold("消息记录", 12.5, t.text))
                .child(
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(9.))
                        .bg(t.panel_2)
                        .child(mono(
                            format!("{} / {}", filtered.len(), app.ws_logs.len()),
                            10.,
                            t.text_muted,
                            FontWeight::MEDIUM,
                        )),
                )
                .child(div().flex_1())
                .child(
                    row()
                        .w(px(170.))
                        .h(px(28.))
                        .px(px(8.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Search, t.text_faint, 11.))
                        .child(
                            Input::new(&app.ws_filter_input)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .h(px(26.))
                                .w_full()
                                .text_size(px(11.))
                                .text_color(t.text),
                        ),
                )
                .child(
                    div()
                        .id("ws-clear-logs")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.ws_clear_logs(cx)))
                        .child(normal("清空", 11.5, t.text_muted)),
                ),
        )
        .child(
            div()
                .id("ws-log-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .px(px(12.))
                .pb(px(12.))
                .child(log_content),
        );


    /* ----------------------------- composer card ----------------------------- */

    let mut format_chips = row().gap(px(4.));
    for format in WsSendFormat::ALL {
        let selected = app.ws_send_format == format;
        let base = row()
            .id(SharedString::from(format!("ws-format-{}", format.id())))
            .h(px(24.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_ws_send_format(format, cx)))
            .child(mono(format.label(), 10.5, if selected { t.accent_text } else { t.text_muted }, FontWeight::MEDIUM));
        let chip = if selected {
            base.bg(t.accent_soft).border_color(t.accent_line)
        } else {
            base.bg(t.panel).border_color(t.line)
        };
        format_chips = format_chips.child(chip);
    }

    let hint = match app.ws_send_format {
        WsSendFormat::Text => "发送 UTF-8 文本，支持 {{变量}}（发送前按当前作用域解析）",
        WsSendFormat::Json => "发送前校验 JSON 合法性，再以 UTF-8 文本帧发送",
        WsSendFormat::BinaryHex => "输入十六进制字节（空格可省略），例如 48 65 6c 6c 6f",
    };

    let mut composer = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(11.))
        .gap(px(8.))
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(icon(Ic::Send, t.text_muted, 13.))
                .child(semibold("发送消息", 12.5, t.text))
                .child(format_chips)
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Zap), "Ping", 28., true)
                        .id("ws-ping")
                        .on_click(cx.listener(|this, _, _, cx| this.ws_send_ping(cx))),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Send), "发送", 28., true)
                        .id("ws-send")
                        .on_click(cx.listener(|this, _, window, cx| this.ws_send_message(window, cx))),
                ),
        )
        .child(ws_textarea(&app.ws_message_input, &t, 86.))
        .child(normal(hint, 10.5, t.text_faint));
    if !connected {
        composer = composer.child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Info, t.text_faint, 11.))
                .child(normal("当前未连接：连接成功后才能发送消息或 Ping", 10.5, t.text_faint)),
        );
    }

    /* ----------------------------- right column ----------------------------- */

    let auto_reconnect = app.ws_auto_reconnect;
    let permessage_deflate = app.ws_permessage_deflate;
    let settings_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(10.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Settings, t.text_muted, 13.))
                .child(semibold("连接设置", 12.5, t.text))
                .child(div().flex_1())
                .child(normal("PRO-09", 10.5, t.text_faint)),
        )
        .child(
            col()
                .gap(px(5.))
                .child(field_label("Headers（每行 Name: Value，支持 {{变量}}）", &t))
                .child(ws_textarea(&app.ws_headers_input, &t, 92.)),
        )
        .child(
            col()
                .gap(px(5.))
                .child(field_label("子协议（Sec-WebSocket-Protocol，逗号分隔）", &t))
                .child(ws_input(&app.ws_subprotocol_input, &t, true)),
        )
        .child(
            row()
                .items_start()
                .gap(px(8.))
                .child(
                    col()
                        .flex_none()
                        .w(px(118.))
                        .gap(px(5.))
                        .child(field_label("Ping 间隔 (ms)", &t))
                        .child(ws_input(&app.ws_ping_input, &t, true)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(5.))
                        .child(field_label("单条消息上限 (字节)", &t))
                        .child(ws_input(&app.ws_max_message_input, &t, true)),
                ),
        )
        .child(
            row()
                .id("ws-auto-reconnect-toggle")
                .items_start()
                .gap(px(9.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(if auto_reconnect { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if auto_reconnect { t.accent_line } else { t.line })
                .cursor_pointer()
                .hover(move |s| s.border_color(t.accent_line))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_ws_auto_reconnect(cx)))
                .child(checkbox_box(auto_reconnect, &t))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(semibold(
                            if auto_reconnect {
                                "自动重连（已开启）"
                            } else {
                                "自动重连（已关闭）"
                            },
                            11.5,
                            if auto_reconnect { t.accent_text } else { t.text },
                        ))
                        .child(paragraph(
                            "异常断开或服务器关闭后按 1s → 2s → 4s → 8s 退避重试；连接成功重置次数。",
                            10.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            row()
                .id("ws-permessage-deflate-toggle")
                .items_start()
                .gap(px(9.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(if permessage_deflate { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if permessage_deflate { t.accent_line } else { t.line })
                .cursor_pointer()
                .hover(move |s| s.border_color(t.accent_line))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_ws_permessage_deflate(cx)))
                .child(checkbox_box(permessage_deflate, &t))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(semibold(
                            if permessage_deflate {
                                "permessage-deflate 压缩（已开启）"
                            } else {
                                "permessage-deflate 压缩（已关闭）"
                            },
                            11.5,
                            if permessage_deflate { t.accent_text } else { t.text },
                        ))
                        .child(paragraph(
                            "连接时通过 Sec-WebSocket-Extensions 协商压缩数据帧（RFC 7692）；服务器不支持时自动回退为未压缩。",
                            10.,
                            t.text_muted,
                        )),
                ),
        )
        .child(paragraph(
            "支持 ws:// 与 wss://；wss 复用全局代理 / PAC / TLS 校验、自定义 CA 与客户端证书（mTLS，SEC-02 / SEC-04 / SEC-10）。Ping 间隔填 0 可关闭周期 Ping。",
            10.5,
            t.text_faint,
        ));

    let mut saved_rows = col().w_full().gap(px(6.));
    for saved in &app.ws_saved {
        let load_id = SharedString::from(format!("ws-load-{}", saved.id));
        let del_id = SharedString::from(format!("ws-del-{}", saved.id));
        let saved_id_load = saved.id.clone();
        let saved_id_del = saved.id.clone();
        let sub = if saved.subprotocol.is_empty() {
            String::new()
        } else {
            format!(" · 子协议 {}", saved.subprotocol)
        };
        saved_rows = saved_rows.child(
            row()
                .items_center()
                .gap(px(6.))
                .p(px(7.))
                .rounded(px(8.))
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            row()
                                .gap(px(4.))
                                .child(icon(Ic::Plug, t.accent_text, 11.))
                                .child(raw_semibold(saved.name.clone(), 11.5, t.text).truncate()),
                        )
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .child(
                                    normal(
                                        format!("{}{}", saved.url, sub),
                                        10.,
                                        t.text_faint,
                                    )
                                    .truncate(),
                                ),
                        ),
                )
                .child(
                    div()
                        .id(load_id)
                        .cursor_pointer()
                        .child(
                            icon_btn(Ic::ArrowRight, t.accent_text, 12., 24., t.panel),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ws_load_saved(&saved_id_load, window, cx)
                        })),
                )
                .child(
                    div()
                        .id(del_id)
                        .cursor_pointer()
                        .child(icon_btn(Ic::Trash, t.text_muted, 12., 24., t.panel))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ws_delete_saved(&saved_id_del, cx)
                        })),
                ),
        );
    }
    let saved_content: AnyElement = if app.ws_saved.is_empty() {
        col()
            .items_center()
            .gap(px(5.))
            .py(px(18.))
            .child(icon(Ic::Save, t.text_faint, 18.))
            .child(normal("暂无保存的请求", 11.5, t.text_muted))
            .child(normal(
                "填写 URL 与 Headers 后点击「保存当前」，可随时载入复用",
                10.,
                t.text_faint,
            ))
            .into_any_element()
    } else {
        saved_rows.into_any_element()
    };

    let saved_card = card(&t)
        .flex_1()
        .min_h(px(0.))
        .child(
            row()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .px(px(14.))
                .pt(px(11.))
                .pb(px(8.))
                .child(icon(Ic::Save, t.text_muted, 13.))
                .child(semibold("已保存的请求", 12.5, t.text))
                .child(normal(format!("{} / 50", app.ws_saved.len()), 10.5, t.text_faint))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Plus), "保存当前", 26., true)
                        .id("ws-save-request")
                        .on_click(cx.listener(|this, _, _, cx| this.ws_save_request(cx))),
                ),
        )
        .child(
            div()
                .id("ws-saved-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .px(px(12.))
                .pb(px(10.))
                .child(saved_content),
        );

    let left_col = col()
        .flex_1()
        .h_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .gap(px(12.))
        .child(conn_card)
        .child(log_card)
        .child(composer);
    let right_col = col()
        .flex_none()
        .w(px(328.))
        .h_full()
        .min_h(px(0.))
        .gap(px(12.))
        .child(settings_card)
        .child(saved_card);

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
