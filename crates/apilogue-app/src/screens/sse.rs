//! PRO-05 / PRO-12 · SSE（Server-Sent Events）事件流调试页

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::sse::{filter_sse_events, match_ranges};
use crate::theme::Tokens;
use crate::ui::*;
use crate::sse::SseStatus;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::*;
use crate::scale::px;

fn sse_input(entity: &Entity<InputState>, t: &Tokens, mono_font: bool) -> Div {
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

fn sse_textarea(entity: &Entity<TextareaState>, t: &Tokens, height: f32) -> Div {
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

fn sse_tag(
    t: &Tokens,
    fg: Rgba,
    bg: Rgba,
    label: String,
    query: &str,
) -> Div {
    let ranges = match_ranges(&label, query);
    if ranges.is_empty() {
        return tag(t, fg, bg, label);
    }
    let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = ranges
        .into_iter()
        .map(|range| {
            (
                range,
                HighlightStyle {
                    color: Some(t.warn_text.into()),
                    background_color: Some(t.warn_soft.into()),
                    ..Default::default()
                },
            )
        })
        .collect();
    row()
        .flex_none()
        .h(px(20.))
        .px(px(6.))
        .rounded(px(5.))
        .bg(bg)
        .child(
            div()
                .font(ui_text_font())
                .text_size(px(10.))
                .text_color(fg)
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .line_height(relative(1.35))
                .child(StyledText::new(SharedString::from(label)).with_highlights(highlights)),
        )
}

fn sse_data_text(text: String, query: &str, t: &Tokens) -> AnyElement {
    let ranges = match_ranges(&text, query);
    if ranges.is_empty() {
        return paragraph(text, 11.5, t.text)
            .font_family(mono_family())
            .line_height(relative(1.45))
            .into_any_element();
    }
    let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = ranges
        .into_iter()
        .map(|range| {
            (
                range,
                HighlightStyle {
                    color: Some(t.accent_text.into()),
                    background_color: Some(t.accent_soft.into()),
                    ..Default::default()
                },
            )
        })
        .collect();
    div()
        .w_full()
        .text_size(px(11.5))
        .line_height(relative(1.45))
        .font_family(mono_family())
        .text_color(t.text)
        .child(StyledText::new(SharedString::from(text)).with_highlights(highlights))
        .into_any_element()
}

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let active = app.sse_status.is_active();

    let status_tone = match &app.sse_status {
        SseStatus::Connected => Tone::Ok,
        SseStatus::Connecting | SseStatus::Reconnecting { .. } => Tone::Warn,
        SseStatus::Disconnected => Tone::Neutral,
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
                .child(bold("SSE 事件流调试", 19., t.text))
                .child(normal(
                    "订阅 text/event-stream 事件流，增量解析 event / data / id / retry，支持 Last-Event-ID 自动续传与重连",
                    11.5,
                    t.text_muted,
                )),
        )
        .child(pill(&t, status_tone, Some(Ic::Rss), app.sse_status.label()))
        .child(
            button(
                &t,
                if app.sse_paused {
                    BtnKind::Primary
                } else {
                    BtnKind::Secondary
                },
                Some(if app.sse_paused { Ic::Play } else { Ic::Pause }),
                if app.sse_paused { "继续接收" } else { "暂停" },
                30.,
                true,
            )
            .id("sse-pause-toggle")
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sse_pause(cx))),
        )
        .child(
            button(&t, BtnKind::Secondary, Some(Ic::History), "清空事件", 30., true)
                .id("sse-clear-head")
                .on_click(cx.listener(|this, _, _, cx| this.sse_clear_events(cx))),
        );

    /* ----------------------------- connection card ----------------------------- */

    let connect_btn = if active {
        button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "停止监听", 34., false)
    } else {
        button(&t, BtnKind::Primary, Some(Ic::Rss), "开始监听", 34., false)
    };

    let mut conn_card = card(&t)
        .flex_none()
        .px(px(14.))
        .py(px(12.))
        .gap(px(9.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Rss, t.text_muted, 13.))
                .child(semibold("连接", 12.5, t.text))
                .child(div().flex_1())
                .child(normal(
                    if active {
                        "自动重连会携带 Last-Event-ID 并遵循服务器 retry 字段"
                    } else {
                        "支持 {{变量}} 替换（URL 与 Headers）；响应需为 text/event-stream"
                    },
                    10.5,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w(px(0.)).child(sse_input(&app.sse_url_input, &t, true)))
                .child(
                    connect_btn
                        .id("sse-connect")
                        .on_click(cx.listener(|this, _, _, cx| this.sse_toggle_connection(cx))),
                ),
        );
    if let Some((ok, msg)) = &app.sse_feedback {
        let (ic, fg, bg) = if *ok {
            (Ic::Check, t.ok_text, t.ok_soft)
        } else {
            (Ic::Alert, t.danger_text, t.danger_soft)
        };
        conn_card = conn_card.child(
            row()
                .items_start()
                .gap(px(6.))
                .p(px(7.))
                .rounded(px(7.))
                .bg(bg)
                .child(icon(ic, fg, 12.))
                .child(div().flex_1().min_w(px(0.)).child(paragraph(msg.clone(), 11., fg))),
        );
    }
    if let Some(last_id) = &app.sse_last_event_id {
        conn_card = conn_card.child(
            row()
                .gap(px(6.))
                .child(tag(&t, t.accent_text, t.accent_soft, "Last-Event-ID"))
                .child(mono(last_id.clone(), 10.5, t.text_muted, FontWeight::MEDIUM)),
        );
    }

    /* ----------------------------- events card ----------------------------- */

    let filter_text = app.sse_filter_input.read(cx).value().to_string();
    let filtered = filter_sse_events(&app.sse_events, &filter_text);
    let mut rows = col().w_full().gap(px(6.));
    for entry in filtered.iter().take(300) {
        let mut meta = row()
            .items_center()
            .gap(px(6.))
            .child(mono(entry.time.clone(), 10., t.text_faint, FontWeight::NORMAL))
            .child(sse_tag(
                &t,
                t.accent_text,
                t.accent_soft,
                entry.event.clone(),
                &filter_text,
            ));
        if let Some(id) = &entry.id {
            meta = meta.child(sse_tag(
                &t,
                t.text_2,
                t.panel,
                format!("id: {id}"),
                &filter_text,
            ));
        }
        if let Some(retry) = entry.retry_ms {
            meta = meta.child(tag(&t, t.warn_text, t.warn_soft, format!("retry: {retry} ms")));
        }
        meta = meta
            .child(div().flex_1())
            .child(mono(
                format!("{} B", entry.bytes),
                9.5,
                t.text_faint,
                FontWeight::NORMAL,
            ));
        rows = rows.child(
            col()
                .w_full()
                .min_w(px(0.))
                .p(px(8.))
                .gap(px(5.))
                .rounded(px(8.))
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(meta)
                .child(sse_data_text(entry.data.clone(), &filter_text, &t)),
        );
    }
    let events_content: AnyElement = if app.sse_events.is_empty() {
        col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .py(px(36.))
            .child(icon(Ic::Rss, t.text_faint, 22.))
            .child(normal("尚未监听或收到事件", 12., t.text_muted))
            .child(normal(
                "填写上方 SSE 地址并点击「开始监听」，收到的事件会实时显示在此处",
                10.5,
                t.text_faint,
            ))
            .into_any_element()
    } else if filtered.is_empty() {
        col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .py(px(30.))
            .child(normal(format!("没有匹配「{filter_text}」的事件"), 12., t.text_muted))
            .child(normal("筛选按事件类型 / id / data 内容进行大小写不敏感匹配", 10.5, t.text_faint))
            .into_any_element()
    } else {
        rows.into_any_element()
    };

    let events_card = card(&t)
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
                .child(icon(Ic::Layers, t.text_muted, 13.))
                .child(semibold("事件记录", 12.5, t.text))
                .child(
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(9.))
                        .bg(t.panel_2)
                        .child(mono(
                            format!("{} / {}", filtered.len(), app.sse_events.len()),
                            10.,
                            t.text_muted,
                            FontWeight::MEDIUM,
                        )),
                )
                .child(if app.sse_paused {
                    tag(&t, t.warn_text, t.warn_soft, "已暂停")
                } else {
                    div()
                        .child(tag(&t, t.text_muted, t.panel_2, "本地历史"))
                })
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
                            Input::new(&app.sse_filter_input)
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
                        .id("sse-clear-events")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.sse_clear_events(cx)))
                        .child(normal("清空", 11.5, t.text_muted)),
                ),
        )
        .child(
            div()
                .id("sse-events-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&app.sse_scroll_handle)
                .px(px(12.))
                .pb(px(12.))
                .child(events_content),
        );

    /* ----------------------------- right column ----------------------------- */

    let auto_reconnect = app.sse_auto_reconnect;
    let auto_scroll = app.sse_auto_scroll;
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
                .child(normal("PRO-12", 10.5, t.text_faint)),
        )
        .child(
            col()
                .gap(px(5.))
                .child(normal("Headers（每行 Name: Value，支持 {{变量}}）", 10.5, t.text_faint))
                .child(sse_textarea(&app.sse_headers_input, &t, 100.)),
        )
        .child(
            row()
                .items_start()
                .gap(px(8.))
                .child(
                    col()
                        .flex_none()
                        .w(px(144.))
                        .gap(px(5.))
                        .child(normal("重连间隔 (ms，0=自动)", 10.5, t.text_faint))
                        .child(sse_input(&app.sse_retry_input, &t, true)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(5.))
                        .child(normal("单条事件上限 (字节)", 10.5, t.text_faint))
                        .child(sse_input(&app.sse_max_event_input, &t, true)),
                ),
        )
        .child(
            row()
                .id("sse-auto-reconnect-toggle")
                .items_start()
                .gap(px(9.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(if auto_reconnect { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if auto_reconnect { t.accent_line } else { t.line })
                .cursor_pointer()
                .hover(move |s| s.border_color(t.accent_line))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_sse_auto_reconnect(cx)))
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
                            "服务器关闭或网络中断后按重连间隔重试，并自动携带最近一次事件 id 作为 Last-Event-ID；retry: 字段更新间隔。",
                            10.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            row()
                .id("sse-auto-scroll-toggle")
                .items_start()
                .gap(px(9.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(if auto_scroll { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if auto_scroll { t.accent_line } else { t.line })
                .cursor_pointer()
                .hover(move |s| s.border_color(t.accent_line))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_sse_auto_scroll(cx)))
                .child(checkbox_box(auto_scroll, &t))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(semibold(
                            if auto_scroll {
                                "自动滚动（已开启）"
                            } else {
                                "自动滚动（已关闭）"
                            },
                            11.5,
                            if auto_scroll { t.accent_text } else { t.text },
                        ))
                        .child(paragraph(
                            "新事件到达时自动滚动到列表顶部的最新事件；关闭后保持当前滚动位置。",
                            10.,
                            t.text_muted,
                        )),
                ),
        )
        .child(paragraph(
            "支持 http:// 与 https://；复用全局代理 / PAC / TLS 校验、自定义 CA 与客户端证书（mTLS，SEC-02 / SEC-04 / SEC-10）。单条事件超过上限会中断当前连接。",
            10.5,
            t.text_faint,
        ));

    let mut saved_rows = col().w_full().gap(px(6.));
    for saved in &app.sse_saved {
        let load_id = SharedString::from(format!("sse-load-{}", saved.id));
        let del_id = SharedString::from(format!("sse-del-{}", saved.id));
        let saved_load = saved.id.clone();
        let saved_del = saved.id.clone();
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
                                .child(icon(Ic::Rss, t.accent_text, 11.))
                                .child(raw_semibold(saved.name.clone(), 11.5, t.text).truncate()),
                        )
                        .child(
                            div().min_w(px(0.)).overflow_hidden().child(
                                normal(saved.url.clone(), 10., t.text_faint).truncate(),
                            ),
                        ),
                )
                .child(
                    div()
                        .id(load_id)
                        .cursor_pointer()
                        .child(icon_btn(Ic::ArrowRight, t.accent_text, 12., 24., t.panel))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.sse_load_saved(&saved_load, window, cx)
                        })),
                )
                .child(
                    div()
                        .id(del_id)
                        .cursor_pointer()
                        .child(icon_btn(Ic::Trash, t.text_muted, 12., 24., t.panel))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.sse_delete_saved(&saved_del, cx)
                        })),
                ),
        );
    }
    let saved_content: AnyElement = if app.sse_saved.is_empty() {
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
                .child(normal(format!("{} / 50", app.sse_saved.len()), 10.5, t.text_faint))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Plus), "保存当前", 26., true)
                        .id("sse-save-request")
                        .on_click(cx.listener(|this, _, _, cx| this.sse_save_request(cx))),
                ),
        )
        .child(
            div()
                .id("sse-saved-scroll")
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
        .child(events_card);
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
