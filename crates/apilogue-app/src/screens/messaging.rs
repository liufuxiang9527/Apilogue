//! PRO-08 · MQTT / Socket.IO messaging debugger screen.

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::messaging::{
    MessagingLogDirection, MessagingLogEntry, MessagingProtocol, MessagingStatus,
};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::*;
use crate::scale::px;

fn msg_input(entity: &Entity<InputState>, t: &Tokens, mono_font: bool) -> Div {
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

fn msg_textarea(entity: &Entity<TextareaState>, t: &Tokens, height: f32) -> Div {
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
                .w_full()
                .h_full()
                .text_size(px(12.))
                .font_family(mono_family())
                .text_color(t.text),
        )
}

fn field_label(text: &str, t: &Tokens) -> Div {
    normal(text, 10.5, t.text_faint)
}

fn toggle_chip(label: &str, active: bool, t: &Tokens) -> Div {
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
            .child(normal(label.to_string(), 11., t.accent_text))
    } else {
        base.bg(t.input)
            .border_color(t.line)
            .hover(move |s| s.bg(t.panel_2))
            .child(normal(label.to_string(), 11., t.text_muted))
    }
}

fn status_tone(status: MessagingStatus) -> Tone {
    match status {
        MessagingStatus::Disconnected => Tone::Neutral,
        MessagingStatus::Connecting => Tone::Warn,
        MessagingStatus::Connected => Tone::Ok,
        MessagingStatus::Error => Tone::Danger,
    }
}

fn feedback_bar(
    feedback: Option<(bool, String)>,
    t: &Tokens,
) -> Option<AnyElement> {
    let (ok, msg) = feedback?;
    let (ic, fg) = if ok {
        (Ic::Check, t.ok_text)
    } else {
        (Ic::Alert, t.danger_text)
    };
    Some(
        row()
            .items_center()
            .gap(px(6.))
            .child(icon(ic, fg, 12.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(msg, 11., fg)),
            )
            .into_any_element(),
    )
}

fn log_card(
    logs: &[MessagingLogEntry],
    id: &'static str,
    scroll_id: &'static str,
    t: &Tokens,
) -> Div {
    let t = *t;
    let mut log_rows = col().gap(px(7.)).px(px(2.)).py(px(2.));
    if logs.is_empty() {
        log_rows = log_rows.child(
            col()
                .items_center()
                .gap(px(5.))
                .py(px(20.))
                .child(icon(Ic::Terminal, t.text_faint, 18.))
                .child(normal("暂无消息记录", 11.5, t.text_muted))
                .child(normal(
                    "连接后，发布 / 订阅 / 收到的事件和报文会显示在这里",
                    10.,
                    t.text_faint,
                )),
        );
    } else {
        for (idx, entry) in logs.iter().enumerate() {
            let fg = match entry.direction {
                MessagingLogDirection::System => t.text_muted,
                MessagingLogDirection::Outgoing => t.accent_text,
                MessagingLogDirection::Incoming => t.ok_text,
            };
            let dir_bg = match entry.direction {
                MessagingLogDirection::System => t.panel_2,
                MessagingLogDirection::Outgoing => t.accent_soft,
                MessagingLogDirection::Incoming => t.ok_soft,
            };
            log_rows = log_rows.child(
                col()
                    .id(SharedString::from(format!("{id}-{idx}")))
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
                                entry.direction.label().to_string(),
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
                            .text_color(if entry.direction == MessagingLogDirection::System {
                                t.text_muted
                            } else {
                                t.text
                            })
                            .child(SharedString::from(entry.text.clone())),
                    ),
            );
        }
    }
    card(&t)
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
                .child(semibold("消息日志", 12.5, t.text))
                .child(normal(format!("{} 条", logs.len()), 10.5, t.text_faint)),
        )
        .child(
            div()
                .id(scroll_id)
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .px(px(10.))
                .pb(px(10.))
                .child(log_rows),
        )
}

fn session_card(
    protocol_label: &str,
    status: MessagingStatus,
    extra_rows: Vec<AnyElement>,
    t: &Tokens,
) -> Div {
    let t = *t;
    let mut rows = col().gap(px(5.));
    rows = rows.child(
        row()
            .items_center()
            .gap(px(7.))
            .child(pill(
                &t,
                status_tone(status),
                Some(Ic::Zap),
                format!("{protocol_label} · {}", status.label()),
            )),
    );
    for row_el in extra_rows {
        rows = rows.child(row_el);
    }
    card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(7.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Info, t.accent_text, 14.))
                .child(semibold("当前会话", 12.5, t.text)),
        )
        .child(rows)
}

fn help_card(lines: &[&str], t: &Tokens) -> Div {
    let t = *t;
    let mut card_el = card(&t)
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
        );
    for line in lines {
        card_el = card_el.child(paragraph(*line, 10.5, t.text_faint));
    }
    card_el
}

fn protocol_tab(
    protocol: MessagingProtocol,
    active: bool,
    cx: &mut Context<ApilogueApp>,
    t: &Tokens,
) -> AnyElement {
    let t = *t;
    let label = match protocol {
        MessagingProtocol::Mqtt => "MQTT 3.1.1",
        MessagingProtocol::SocketIo => "Socket.IO v4",
    };
    let base = row()
        .id(SharedString::from(format!("msg-tab-{}", protocol.id())))
        .h(px(32.))
        .px(px(12.))
        .gap(px(6.))
        .rounded(px(8.))
        .border_1()
        .cursor_pointer();
    let styled = if active {
        base.bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(icon(Ic::Check, t.accent_text, 12.))
            .child(normal(label, 12., t.accent_text))
    } else {
        base.bg(t.panel_2)
            .border_color(t.line)
            .hover(move |s| s.bg(t.panel_2))
            .child(normal(label, 12., t.text_muted))
    };
    styled
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_messaging_protocol(protocol, cx)
        }))
        .into_any_element()
}

fn protocol_tabs(
    current: MessagingProtocol,
    cx: &mut Context<ApilogueApp>,
    t: &Tokens,
) -> Div {
    let t = *t;
    row()
        .items_center()
        .gap(px(8.))
        .child(protocol_tab(
            MessagingProtocol::Mqtt,
            current == MessagingProtocol::Mqtt,
            cx,
            &t,
        ))
        .child(protocol_tab(
            MessagingProtocol::SocketIo,
            current == MessagingProtocol::SocketIo,
            cx,
            &t,
        ))
}

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let is_mqtt = app.messaging_protocol == MessagingProtocol::Mqtt;
    let status = if is_mqtt {
        app.mqtt_status
    } else {
        app.sio_status
    };
    let protocol_label = app.messaging_protocol.label();

    let header = row()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(bold("消息协议调试", 19., t.text))
                .child(normal(
                    "MQTT 3.1.1（mqtt:// / mqtts:// / ws:// / wss://）与 Socket.IO v4（Engine.IO v4 / WebSocket）实时消息调试",
                    11.5,
                    t.text_muted,
                )),
        )
        .child(pill(
            &t,
            status_tone(status),
            Some(Ic::Zap),
            format!("{protocol_label} · {}", status.label()),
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
            .id("messaging-clear-logs")
            .on_click(cx.listener(|this, _, _, cx| {
                if this.messaging_protocol == MessagingProtocol::Mqtt {
                    this.mqtt_clear_logs(cx);
                } else {
                    this.sio_clear_logs(cx);
                }
            })),
        );

    let tabs = protocol_tabs(app.messaging_protocol, cx, &t);

    let body = if is_mqtt {
        mqtt_body(app, &t, cx)
    } else {
        sio_body(app, &t, cx)
    };

    col()
        .size_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(14.))
        .px(px(20.))
        .pb(px(12.))
        .gap(px(12.))
        .child(header)
        .child(tabs)
        .child(body)
        .into_any_element()
}

fn mqtt_body(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let active = matches!(
        app.mqtt_status,
        MessagingStatus::Connecting | MessagingStatus::Connected
    );

    let mut conn_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(9.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Zap, t.accent_text, 14.))
                .child(semibold("连接配置", 12.5, t.text))
                .child(div().flex_1())
                .child(pill(
                    &t,
                    status_tone(app.mqtt_status),
                    Some(if app.mqtt_status == MessagingStatus::Connected {
                        Ic::Check
                    } else {
                        Ic::Zap
                    }),
                    app.mqtt_status.label(),
                )),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("Broker 地址", &t))
                .child(div().flex_1().min_w(px(0.)).child(msg_input(&app.mqtt_url_input, &t, true)))
                .child(
                    div()
                        .id("mqtt-verify-tls")
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_mqtt_verify_tls(cx)))
                        .child(toggle_chip(
                            if app.mqtt_verify_tls { "校验证书" } else { "跳过校验" },
                            app.mqtt_verify_tls,
                            &t,
                        )),
                )
                .child(if active {
                    button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "断开", 30., true)
                        .id("mqtt-disconnect")
                        .on_click(cx.listener(|this, _, _, cx| this.mqtt_disconnect(cx)))
                        .into_any_element()
                } else {
                    button(&t, BtnKind::Primary, Some(Ic::Zap), "连接", 30., true)
                        .id("mqtt-connect")
                        .on_click(cx.listener(|this, _, _, cx| this.mqtt_connect(cx)))
                        .into_any_element()
                }),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("Client ID", &t))
                .child(div().flex_1().min_w(px(0.)).child(msg_input(&app.mqtt_client_id_input, &t, true)))
                .child(field_label("用户名", &t))
                .child(div().w(px(150.)).child(msg_input(&app.mqtt_username_input, &t, true)))
                .child(field_label("密码", &t))
                .child(div().w(px(150.)).child(msg_input(&app.mqtt_password_input, &t, true)))
                .child(field_label("Keep Alive 秒", &t))
                .child(div().w(px(86.)).child(msg_input(&app.mqtt_keepalive_input, &t, true))),
        );
    if let Some(bar) = feedback_bar(app.mqtt_feedback.clone(), &t) {
        conn_card = conn_card.child(bar);
    }

    let mut sub_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(8.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Upload, t.accent_text, 14.))
                .child(semibold("订阅主题", 12.5, t.text))
                .child(normal(
                    format!("{} 个已订阅", app.mqtt_subscriptions.len()),
                    10.5,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w(px(0.)).child(msg_input(&app.mqtt_sub_topic_input, &t, true)))
                .child(div().flex_none().child(field_label("QoS", &t)))
                .child(
                    row()
                        .items_center()
                        .gap(px(5.))
                        .children((0u8..=2).map(|qos| {
                            div()
                                .id(SharedString::from(format!("mqtt-sub-qos-{qos}")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_mqtt_sub_qos(qos, cx)
                                }))
                                .child(toggle_chip(
                                    &format!("{qos}"),
                                    app.mqtt_sub_qos == qos,
                                    &t,
                                ))
                        })),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Plus), "订阅", 30., true)
                        .id("mqtt-subscribe")
                        .on_click(cx.listener(|this, _, _, cx| this.mqtt_subscribe(cx))),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Stop), "取消订阅", 30., true)
                        .id("mqtt-unsubscribe")
                        .on_click(cx.listener(|this, _, _, cx| this.mqtt_unsubscribe(cx))),
                ),
        );
    if !app.mqtt_subscriptions.is_empty() {
        let chips = app
            .mqtt_subscriptions
            .iter()
            .map(|topic| {
                pill(&t, Tone::Ok, Some(Ic::Check), topic.to_string())
            })
            .collect::<Vec<_>>();
        sub_card = sub_card.child(
            row()
                .items_center()
                .gap(px(6.))
                .flex_wrap()
                .children(chips),
        );
    }

    let pub_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(8.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Send, t.accent_text, 14.))
                .child(semibold("发布消息", 12.5, t.text))
                .child(div().flex_1())
                .child(div().flex_none().child(field_label("QoS", &t)))
                .child(
                    row()
                        .items_center()
                        .gap(px(5.))
                        .children((0u8..=2).map(|qos| {
                            div()
                                .id(SharedString::from(format!("mqtt-pub-qos-{qos}")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_mqtt_pub_qos(qos, cx)
                                }))
                                .child(toggle_chip(
                                    &format!("{qos}"),
                                    app.mqtt_pub_qos == qos,
                                    &t,
                                ))
                        })),
                )
                .child(
                    div()
                        .id("mqtt-pub-retain")
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_mqtt_pub_retain(cx)))
                        .child(toggle_chip("Retain", app.mqtt_pub_retain, &t)),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Send), "发布", 30., true)
                        .id("mqtt-publish")
                        .on_click(cx.listener(|this, _, _, cx| this.mqtt_publish(cx))),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("主题", &t))
                .child(div().flex_1().min_w(px(0.)).child(msg_input(&app.mqtt_pub_topic_input, &t, true))),
        )
        .child(msg_textarea(&app.mqtt_pub_payload_input, &t, 96.));

    let log = log_card(&app.mqtt_logs, "mqtt-log", "mqtt-logs-scroll", &t);

    let mut session_rows: Vec<AnyElement> = Vec::new();
    session_rows.push(
        paragraph(
            format!(
                "已订阅主题：{}",
                if app.mqtt_subscriptions.is_empty() {
                    "（无）".to_string()
                } else {
                    app.mqtt_subscriptions.join("、")
                }
            ),
            11.,
            t.text_muted,
        )
        .into_any_element(),
    );
    session_rows.push(
        paragraph(format!("消息日志：{} 条（最多保留 200 条）", app.mqtt_logs.len()), 11., t.text_muted)
            .into_any_element(),
    );
    let session = session_card("MQTT", app.mqtt_status, session_rows, &t);
    let help = help_card(
        &[
            "• 支持 mqtt://（TCP）、mqtts://（TLS）、ws:// 与 wss://（MQTT over WebSocket，子协议 mqtt）；TLS 与 HTTP CONNECT / SOCKS5 代理复用「代理与网络」中的自定义 CA / 客户端证书 / 代理 / PAC 设置。",
            "• 订阅 / 发布主题与负载支持 {{变量}}，按当前环境解析；发布支持 QoS 0 / 1 / 2 与 Retain（QoS 2 自动完成 PUBREC / PUBREL / PUBCOMP）。",
            "• 收到 QoS 1 / 2 的 PUBLISH 会自动回 PUBACK / PUBREC / PUBCOMP；Keep Alive 到期自动发送 PINGREQ。",
            "• 客户端 ID 留空时自动生成；用户名 / 密码写入 state.json 时加密保存。",
        ],
        &t,
    );

    let left_col = col()
        .flex_1()
        .h_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .gap(px(12.))
        .child(conn_card)
        .child(sub_card)
        .child(pub_card)
        .child(log);
    let right_col = col()
        .flex_none()
        .w(px(320.))
        .h_full()
        .min_h(px(0.))
        .gap(px(12.))
        .child(session)
        .child(help);

    row()
        .flex_1()
        .min_h(px(0.))
        .gap(px(14.))
        .child(left_col)
        .child(right_col)
        .into_any_element()
}

fn sio_body(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let active = matches!(
        app.sio_status,
        MessagingStatus::Connecting | MessagingStatus::Connected
    );

    let mut conn_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(9.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Zap, t.accent_text, 14.))
                .child(semibold("连接配置", 12.5, t.text))
                .child(div().flex_1())
                .child(pill(
                    &t,
                    status_tone(app.sio_status),
                    Some(if app.sio_status == MessagingStatus::Connected {
                        Ic::Check
                    } else {
                        Ic::Zap
                    }),
                    app.sio_status.label(),
                )),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("服务器地址", &t))
                .child(div().flex_1().min_w(px(0.)).child(msg_input(&app.sio_url_input, &t, true)))
                .child(field_label("命名空间", &t))
                .child(div().w(px(130.)).child(msg_input(&app.sio_namespace_input, &t, true)))
                .child(if active {
                    button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "断开", 30., true)
                        .id("sio-disconnect")
                        .on_click(cx.listener(|this, _, _, cx| this.sio_disconnect(cx)))
                        .into_any_element()
                } else {
                    button(&t, BtnKind::Primary, Some(Ic::Zap), "连接", 30., true)
                        .id("sio-connect")
                        .on_click(cx.listener(|this, _, _, cx| this.sio_connect(cx)))
                        .into_any_element()
                }),
        )
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(field_label("Auth JSON（可选，连接时发送）", &t))
                        .child(msg_textarea(&app.sio_auth_input, &t, 62.)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(field_label("握手请求头（每行 Name: Value，支持 {{变量}}）", &t))
                        .child(msg_textarea(&app.sio_headers_input, &t, 62.)),
                ),
        );
    if let Some(bar) = feedback_bar(app.sio_feedback.clone(), &t) {
        conn_card = conn_card.child(bar);
    }

    let emit_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(8.))
        .child(
            row()
                .items_center()
                .gap(px(7.))
                .child(icon(Ic::Send, t.accent_text, 14.))
                .child(semibold("发送事件", 12.5, t.text))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Send), "发送", 30., true)
                        .id("sio-emit")
                        .on_click(cx.listener(|this, _, _, cx| this.sio_emit(cx))),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(field_label("事件名称", &t))
                .child(div().flex_1().min_w(px(0.)).child(msg_input(&app.sio_event_input, &t, true))),
        )
        .child(
            col()
                .gap(px(4.))
                .child(field_label("事件参数（JSON，例如 [\"hello\", {\"id\": 1}]；二进制用 {\"type\":\"Buffer\",\"data\":[1,2,3]}，支持 {{变量}}）", &t))
                .child(msg_textarea(&app.sio_args_input, &t, 96.)),
        );

    let ack_card: Option<AnyElement> = app.sio_pending_ack.map(|id| {
        card(&t)
            .flex_none()
            .px(px(14.))
            .py(px(12.))
            .gap(px(8.))
            .child(
                row()
                    .items_center()
                    .gap(px(7.))
                    .child(icon(Ic::Send, t.accent_text, 14.))
                    .child(semibold(format!("待回执 ACK #{id}"), 12.5, t.text))
                    .child(div().flex_1())
                    .child(
                        button(&t, BtnKind::Primary, Some(Ic::Send), "发送 ACK", 30., true)
                            .id("sio-ack-send")
                            .on_click(cx.listener(|this, _, _, cx| this.sio_send_ack(cx))),
                    )
                    .child(
                        button(&t, BtnKind::Secondary, None, "忽略", 30., true)
                            .id("sio-ack-ignore")
                            .on_click(cx.listener(|this, _, _, cx| this.sio_ignore_ack(cx))),
                    ),
            )
            .child(
                col()
                    .gap(px(4.))
                    .child(field_label("ACK 参数（JSON 数组，支持 {{变量}}；二进制用 Buffer JSON）", &t))
                    .child(msg_textarea(&app.sio_ack_args_input, &t, 72.)),
            )
            .into_any_element()
    });

    let log = log_card(&app.sio_logs, "sio-log", "sio-logs-scroll", &t);

    let session = session_card(
        "Socket.IO",
        app.sio_status,
        vec![
            paragraph(
                format!("消息日志：{} 条（最多保留 200 条）", app.sio_logs.len()),
                11.,
                t.text_muted,
            )
            .into_any_element(),
            paragraph(
                "连接状态与事件回执、ACK 均会写入左侧日志。".to_string(),
                11.,
                t.text_muted,
            )
            .into_any_element(),
        ],
        &t,
    );
    let help = help_card(
        &[
            "• 支持 http(s):// 与 ws(s):// 地址，自动转换为 Engine.IO v4 WebSocket（EIO=4&transport=websocket）。",
            "• 支持默认命名空间与自定义命名空间、CONNECT auth JSON、握手自定义 Header / 变量模板。",
            "• 支持事件 emit / 接收、入站事件 ACK 回执（43 / 二进制 46）、二进制事件（45）与二进制 ACK、Connect Error（44）与 Engine.IO ping / pong。",
            "• 二进制值使用 Node Buffer JSON（{\"type\":\"Buffer\",\"data\":[1,2,3]}）表示并自动转为附件帧；TLS 与代理复用「代理与网络」中的自定义 CA、客户端证书、校验设置、代理 / PAC 设置。",
        ],
        &t,
    );

    let mut left_col = col()
        .flex_1()
        .h_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .gap(px(12.))
        .child(conn_card)
        .child(emit_card);
    if let Some(ack) = ack_card {
        left_col = left_col.child(ack);
    }
    let left_col = left_col.child(log);
    let right_col = col()
        .flex_none()
        .w(px(320.))
        .h_full()
        .min_h(px(0.))
        .gap(px(12.))
        .child(session)
        .child(help);

    row()
        .flex_1()
        .min_h(px(0.))
        .gap(px(14.))
        .child(left_col)
        .child(right_col)
        .into_any_element()
}
