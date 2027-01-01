//! RUN-10 scheduled runner monitors modal.

use crate::app::{format_runner_run_time, ApilogueApp};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

fn field_box(t: &Tokens, input: AnyElement) -> AnyElement {
    row()
        .w_full()
        .h(px(32.))
        .px(px(9.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .items_center()
                .child(input),
        )
        .into_any_element()
}

pub fn runner_monitor_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let active_ws = app.active_workspace_id.as_str();
    let monitors: Vec<(usize, &apilogue_storage::RunnerMonitorData)> = app
        .runner_monitors
        .iter()
        .enumerate()
        .filter(|(_, monitor)| {
            monitor.workspace_id.is_empty() || monitor.workspace_id == active_ws
        })
        .collect();

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(
                    Ic::Clock,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("定时监控", 14., t.text))
                        .child(normal(
                            format!(
                                "当前工作区 {} · 按间隔自动运行集合并通知 · 最多 {} 个",
                                app.active_workspace_name(),
                                apilogue_storage::RUNNER_MONITORS_MAX
                            ),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("runner-monitor-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_runner_monitor_modal(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let feedback: Option<AnyElement> = app.monitor_feedback.as_ref().map(|(ok, message)| {
        let (fg, bg, border, ic) = if *ok {
            (t.ok_text, t.ok_soft, t.accent_line, Ic::Check)
        } else {
            (t.danger_text, t.danger_soft, t.danger, Ic::Alert)
        };
        row()
            .w_full()
            .px(px(9.))
            .py(px(6.))
            .gap(px(6.))
            .items_center()
            .rounded(px(7.))
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(icon(ic, fg, 11.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(normal(message.clone(), 10.5, fg)),
            )
            .into_any_element()
    });

    let name_input = Input::new(&app.monitor_name_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(24.))
        .w_full()
        .text_size(px(12.))
        .text_color(t.text);
    let iterations_input = Input::new(&app.monitor_iterations_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(24.))
        .w_full()
        .text_size(px(12.))
        .font_family(mono_family())
        .text_color(t.text);
    let interval_input = Input::new(&app.monitor_interval_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(24.))
        .w_full()
        .text_size(px(12.))
        .font_family(mono_family())
        .text_color(t.text);

    let name_row = row()
        .items_center()
        .gap(px(8.))
        .child(
            row()
                .flex_1()
                .min_w(px(0.))
                .child(field_box(&t, name_input.into_any_element())),
        )
        .child(
            row()
                .h(px(32.))
                .px(px(8.))
                .gap(px(5.))
                .rounded(px(8.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .child(normal("迭代", 11., t.text_muted))
                .child(div().w(px(40.)).child(iterations_input))
                .child(normal("次", 10.5, t.text_faint)),
        )
        .child(
            row()
                .h(px(32.))
                .px(px(8.))
                .gap(px(5.))
                .rounded(px(8.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .child(normal("间隔", 11., t.text_muted))
                .child(div().w(px(48.)).child(interval_input))
                .child(normal("分钟", 10.5, t.text_faint)),
        );

    let mut collection_chips = row().flex_wrap().gap(px(6.)).items_center();
    collection_chips = collection_chips.child(normal("监控集合", 11., t.text_faint));
    if app.collections.is_empty() {
        collection_chips = collection_chips.child(normal("当前工作区暂无集合", 11.5, t.text_faint));
    }
    for (idx, collection) in app.collections.iter().enumerate() {
        let selected = app.monitor_collection_id.as_deref() == Some(collection.id.as_str());
        let cid = collection.id.clone();
        let mut chip = row()
            .id(SharedString::from(format!("monitor-collection-{idx}")))
            .h(px(26.))
            .px(px(9.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer();
        chip = if selected {
            chip.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 11.))
                .child(raw_semibold(collection.name.clone(), 11., t.accent_text))
        } else {
            chip.bg(t.panel)
                .border_color(t.line)
                .hover(move |s| s.bg(t.panel_2))
                .child(raw_normal(collection.name.clone(), 11., t.text_muted))
        };
        collection_chips = collection_chips.child(
            chip.on_click(cx.listener(move |this, _, _, cx| {
                this.set_monitor_collection(cid.clone(), cx)
            })),
        );
    }

    let submit_row = row()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .child(
            row()
                .flex_1()
                .min_w(px(0.))
                .items_start()
                .gap(px(6.))
                .child(div().mt(px(2.)).child(icon(Ic::Info, t.text_faint, 11.)))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "启用后在应用运行期间按间隔自动运行；首启用立即触发一次，运行中跳过；触发时会切换 Runner 到该集合 / 迭代数并忽略数据文件；完成后弹出 Toast 并复用完成通知 Webhook。",
                        10.5,
                        t.text_faint,
                    )),
                ),
        )
        .child(
            button(&t, BtnKind::Primary, Some(Ic::Plus), "添加监控", 32., false)
                .id("monitor-add")
                .on_click(cx.listener(|this, _, window, cx| this.submit_runner_monitor(window, cx))),
        );

    let form = col()
        .w_full()
        .p(px(12.))
        .gap(px(9.))
        .rounded(px(10.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(name_row)
        .child(collection_chips)
        .child(submit_row);

    let body_list: AnyElement = if monitors.is_empty() {
        col()
            .items_center()
            .py(px(26.))
            .gap(px(5.))
            .child(icon(Ic::Clock, t.text_faint, 18.))
            .child(normal("尚无定时监控", 11.5, t.text_muted))
            .child(normal(
                "选择集合并填写间隔后点击「添加监控」，即可定时运行集合并接收通知",
                10.5,
                t.text_faint,
            ))
            .into_any_element()
    } else {
        let mut list = col().gap(px(6.)).w_full();
        for (index, monitor) in monitors {
            let collection_name = app
                .collections
                .iter()
                .find(|collection| collection.id == monitor.collection_id)
                .map(|collection| collection.name.clone())
                .unwrap_or_else(|| format!("（缺失集合 {}）", monitor.collection_id));
            let (status_fg, status_label) = match monitor.last_status.as_str() {
                "success" => (t.ok_text, "通过"),
                "failed" => (t.danger_text, "有失败"),
                "stopped" => (t.warn_text, "已停止"),
                "error" => (t.danger_text, "错误"),
                _ => (t.text_faint, "等待运行"),
            };
            let last_line = if monitor.last_run_ms == 0 {
                if monitor.last_status == "error" && !monitor.last_summary.is_empty() {
                    format!("{} · {}", status_label, monitor.last_summary)
                } else {
                    "尚未运行（启用后将在下一个调度周期立即触发）".to_string()
                }
            } else {
                format!(
                    "{} · {} · {}",
                    format_runner_run_time(monitor.last_run_ms),
                    status_label,
                    monitor.last_summary
                )
            };
            let row_el = col()
                .id(SharedString::from(format!("runner-monitor-row-{index}")))
                .w_full()
                .px(px(10.))
                .py(px(8.))
                .gap(px(5.))
                .rounded(px(9.))
                .bg(t.panel_2)
                .border_1()
                .border_color(if monitor.enabled {
                    t.line
                } else {
                    t.line_2
                })
                .child(
                    row()
                        .items_center()
                        .gap(px(8.))
                        .child(icon_box(
                            Ic::Clock,
                            if monitor.enabled { t.accent_text } else { t.text_faint },
                            13.,
                            28.,
                            8.,
                            if monitor.enabled { t.accent_soft } else { t.panel },
                        ))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(2.))
                                .child(
                                    row()
                                        .gap(px(6.))
                                        .items_center()
                                        .child(
                                            div().min_w(px(0.)).overflow_hidden().child(
                                                semibold(
                                                    monitor.name.clone(),
                                                    12.,
                                                    if monitor.enabled {
                                                        t.text
                                                    } else {
                                                        t.text_muted
                                                    },
                                                )
                                                .truncate(),
                                            ),
                                        )
                                        .child(if monitor.enabled {
                                            tag(&t, t.ok_text, t.ok_soft, "启用中")
                                        } else {
                                            tag(&t, t.text_faint, t.input, "已停用")
                                        }),
                                )
                                .child(
                                    div().overflow_hidden().child(
                                        normal(
                                            format!(
                                                "集合：{} · 每 {} 分钟 · {} 次迭代",
                                                collection_name,
                                                monitor.interval_minutes.clamp(1, 1440),
                                                monitor.iterations.clamp(1, 50)
                                            ),
                                            10.5,
                                            t.text_muted,
                                        )
                                        .truncate(),
                                    ),
                                )
                                .child(
                                    div().overflow_hidden().child(
                                        normal(last_line, 10., status_fg)
                                        .truncate(),
                                    ),
                                ),
                        )
                        .child(
                            row()
                                .flex_none()
                                .gap(px(5.))
                                .items_center()
                                .child(
                                    button(&t, BtnKind::Soft, Some(Ic::Play), "立即运行", 26., true)
                                        .id(SharedString::from(format!("monitor-run-{index}")))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.run_runner_monitor_now(index, window, cx)
                                        })),
                                )
                                .child(
                                    button(
                                        &t,
                                        BtnKind::Secondary,
                                        Some(if monitor.enabled { Ic::Pause } else { Ic::Play }),
                                        if monitor.enabled { "停用" } else { "启用" },
                                        26.,
                                        true,
                                    )
                                    .id(SharedString::from(format!("monitor-toggle-{index}")))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_runner_monitor(index, cx)
                                    })),
                                )
                                .child(
                                    button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "删除", 26., true)
                                        .id(SharedString::from(format!("monitor-delete-{index}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.delete_runner_monitor(index, cx)
                                        })),
                                ),
                        ),
                );
            list = list.child(row_el);
        }
        div()
            .id("runner-monitor-scroll")
            .w_full()
            .max_h(px(280.))
            .overflow_y_scroll()
            .child(list)
            .into_any_element()
    };

    let mut body = col()
        .px(px(16.))
        .gap(px(10.))
        .child(form);
    if let Some(feedback) = feedback {
        body = body.child(feedback);
    }
    body = body
        .child(
            row()
                .justify_between()
                .items_center()
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon(Ic::Clock, t.text_muted, 12.))
                        .child(bold("监控列表", 12., t.text)),
                )
                .child(normal(
                    format!(
                        "当前工作区 {} 个 · 运行中跳过自动触发 · 本机保存",
                        app.runner_monitors
                            .iter()
                            .filter(|monitor| monitor.workspace_id.is_empty()
                                || monitor.workspace_id == active_ws)
                            .count()
                    ),
                    10.5,
                    t.text_faint,
                )),
        )
        .child(body_list);

    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(normal(
                "按 Esc 关闭 · 定时监控仅随当前工作区生效 · 应用退出后不后台运行",
                10.5,
                t.text_faint,
            )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                .id("runner-monitor-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_runner_monitor_modal(cx))),
        );

    div()
        .id("runner-monitor-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, _| {}))
        .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
        .child(
            col()
                .w(px(780.))
                .max_h(px(780.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(body)
                .child(footer),
        )
        .into_any_element()
}
