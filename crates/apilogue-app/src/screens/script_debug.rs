//! SCR-20 · Script debugger modal (breakpoints, stepping, variable viewer).

use crate::app::{ApilogueApp, ScriptDebugStatus};
use crate::icons::{icon, Ic};
use crate::scale::px;
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_script::{DebugCommand, ScriptPhase};
use gpui_kit::component::input::Input;
use gpui_kit::*;

fn status_tone(status: ScriptDebugStatus) -> Tone {
    match status {
        ScriptDebugStatus::Idle | ScriptDebugStatus::Stopped => Tone::Neutral,
        ScriptDebugStatus::Running => Tone::Warn,
        ScriptDebugStatus::Paused => Tone::Ok,
        ScriptDebugStatus::Finished => Tone::Ok,
        ScriptDebugStatus::Error => Tone::Danger,
    }
}

fn scope_label(scope: &str) -> &str {
    match scope {
        "script" => "脚本",
        "local" => "本地",
        "environment" => "环境",
        "collection" => "集合",
        "globals" => "全局",
        "iterationData" => "数据行",
        other => other,
    }
}

fn level_color(level: &str, t: &Tokens) -> Rgba {
    match level {
        "error" => t.danger_text,
        "warn" => t.warn_text,
        _ => t.text_muted,
    }
}

pub fn script_debug_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let active = app.script_debug_status.is_active();
    let paused = app.script_debug_status == ScriptDebugStatus::Paused;
    let running = app.script_debug_status == ScriptDebugStatus::Running;
    let phase_label = match app.script_debug_phase {
        ScriptPhase::PreRequest => "Pre-request Script",
        ScriptPhase::Tests => "Tests · Post-response",
    };
    let line_count = app.script_debug_source.lines().count().max(1);

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(
                    Ic::Terminal,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("脚本调试（SCR-20）", 14., t.text))
                        .child(normal(
                            format!(
                                "{phase_label} · {line_count} 行 · 点击源码行切换断点，选中断点可设置条件；暂停时查看变量并单步执行"
                            ),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("script-debug-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_script_debug(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    /* ------------------------------ source pane ------------------------------ */

    let mut source_rows = col().w_full().py(px(4.));
    for (idx, raw_line) in app.script_debug_source.lines().enumerate() {
        let line_no = (idx + 1) as u32;
        let bp = app.script_debug_breakpoints.contains_key(&line_no);
        let is_paused = app.script_debug_paused_line == Some(line_no);
        let display = raw_line.replace('\t', "    ");
        let base = row()
            .id(SharedString::from(format!("script-debug-line-{line_no}")))
            .w_full()
            .h(px(20.))
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(6.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_script_debug_breakpoint(line_no, window, cx)
            }));
        let row_el = if is_paused {
            base.bg(t.accent_soft)
        } else if bp {
            base.bg(t.danger_soft)
        } else {
            base.hover(move |s| s.bg(t.panel_2))
        };
        let marker: AnyElement = if is_paused {
            icon(Ic::Play, t.accent_text, 9.).into_any_element()
        } else if bp {
            dot(8., t.danger).into_any_element()
        } else {
            div().size(px(8.)).into_any_element()
        };
        let mut line_row = row_el
            .child(div().w(px(10.)).flex().justify_center().child(marker))
            .child(
                div()
                    .w(px(30.))
                    .flex()
                    .justify_end()
                    .child(mono(
                        format!("{line_no}"),
                        10.,
                        if is_paused { t.accent_text } else { t.text_faint },
                        FontWeight::NORMAL,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(mono(display, 11., t.code_fg, FontWeight::NORMAL)),
            );
        if let Some(condition) = app
            .script_debug_breakpoints
            .get(&line_no)
            .filter(|condition| !condition.trim().is_empty())
        {
            line_row = line_row.child(
                div()
                    .flex_none()
                    .max_w(px(160.))
                    .overflow_hidden()
                    .child(normal(format!("? {condition}"), 9.5, t.warn_text)),
            );
        }
        source_rows = source_rows.child(line_row);
    }

    let source_pane = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .gap(px(6.))
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Code, t.text_muted, 12.))
                .child(semibold("脚本源码", 11.5, t.text_2))
                .child(div().flex_1())
                .child(normal(
                    format!("断点 {} 个", app.script_debug_breakpoints.len()),
                    10.,
                    if app.script_debug_breakpoints.is_empty() {
                        t.text_faint
                    } else {
                        t.danger_text
                    },
                )),
        )
        .child(
            div()
                .id("script-debug-source-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .rounded(px(8.))
                .bg(t.code_bg)
                .border_1()
                .border_color(t.line)
                .child(source_rows),
        );

    /* ------------------------------ right column ----------------------------- */

    let mut controls = row().items_center().gap(px(6.)).flex_wrap();
    if !active {
        controls = controls.child(
            button(&t, BtnKind::Primary, Some(Ic::Play), "开始调试", 28., true)
                .id("script-debug-start")
                .on_click(cx.listener(|this, _, _, cx| this.script_debug_start(cx))),
        );
    }
    if paused {
        controls = controls
            .child(
                button(&t, BtnKind::Primary, Some(Ic::Play), "继续", 28., true)
                    .id("script-debug-continue")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.script_debug_send_command(DebugCommand::Continue, cx)
                    })),
            )
            .child(
                button(&t, BtnKind::Secondary, Some(Ic::ArrowRight), "单步", 28., true)
                    .id("script-debug-step")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.script_debug_send_command(DebugCommand::Step, cx)
                    })),
            );
    }
    if running {
        controls = controls.child(
            button(&t, BtnKind::Secondary, Some(Ic::Pause), "暂停", 28., true)
                .id("script-debug-pause")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.script_debug_send_command(DebugCommand::Pause, cx)
                })),
        );
    }
    if active {
        controls = controls.child(
            button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "停止", 28., true)
                .id("script-debug-stop")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.script_debug_send_command(DebugCommand::Stop, cx)
                })),
        );
    }
    controls = controls.child(
        button(&t, BtnKind::Secondary, Some(Ic::Trash), "清空断点", 28., true)
            .id("script-debug-clear-breakpoints")
            .on_click(cx.listener(|this, _, window, cx| this.clear_script_debug_breakpoints(window, cx))),
    );

    let mut status_box = col()
        .w_full()
        .rounded(px(8.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .px(px(10.))
        .py(px(8.))
        .gap(px(6.))
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(pill(
                    &t,
                    status_tone(app.script_debug_status),
                    Some(Ic::Terminal),
                    app.script_debug_status.label(),
                ))
                .child(if let Some(line) = app.script_debug_paused_line {
                    normal(format!("第 {line} 行"), 10.5, t.accent_text)
                } else {
                    div()
                }),
        )
        .child(controls);
    if let Some(summary) = &app.script_debug_summary {
        status_box = status_box.child(paragraph(summary.clone(), 10.5, t.text_muted));
    }
    if let Some(error) = &app.script_debug_error {
        status_box = status_box.child(
            row()
                .items_start()
                .gap(px(5.))
                .child(icon(Ic::Alert, t.danger_text, 11.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(error.clone(), 10.5, t.danger_text)),
                ),
        );
    }

    let controls_card = card(&t)
        .flex_none()
        .px(px(10.))
        .py(px(10.))
        .gap(px(8.))
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Play, t.accent_text, 13.))
                .child(semibold("调试控制", 11.5, t.text)),
        )
        .child(status_box);

    let mut bp_rows = col().gap(px(3.)).w_full();
    if app.script_debug_breakpoints.is_empty() {
        bp_rows = bp_rows.child(normal(
            "点击左侧源码行添加断点；选中断点后可填写条件表达式",
            10.5,
            t.text_faint,
        ));
    } else {
        for (line, condition) in &app.script_debug_breakpoints {
            let line_no = *line;
            let selected = app.script_debug_condition_line == Some(line_no);
            let has_condition = !condition.trim().is_empty();
            let base = row()
                .id(SharedString::from(format!("script-debug-bp-{line_no}")))
                .w_full()
                .items_center()
                .gap(px(5.))
                .px(px(5.))
                .py(px(3.))
                .rounded(px(5.))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_script_debug_breakpoint(line_no, window, cx)
                }));
            let row_el = if selected {
                base.bg(t.accent_soft)
            } else {
                base.hover(move |s| s.bg(t.panel_2))
            };
            let condition_label = if has_condition {
                condition.trim().to_string()
            } else {
                "无条件".to_string()
            };
            bp_rows = bp_rows.child(
                row_el
                    .child(dot(
                        6.,
                        if has_condition { t.warn } else { t.danger },
                    ))
                    .child(
                        div()
                            .flex_none()
                            .child(normal(format!("第 {line} 行"), 10., t.text)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(mono(
                                condition_label,
                                9.5,
                                if has_condition {
                                    t.warn_text
                                } else {
                                    t.text_faint
                                },
                                FontWeight::NORMAL,
                            )),
                    ),
            );
        }
    }
    let condition_editor: AnyElement = if let Some(line) = app.script_debug_condition_line {
        let mut editor = col()
            .gap(px(5.))
            .w_full()
            .child(normal(
                format!("第 {line} 行条件（JS 表达式，可引用局部变量、pm 与 hit / hitCount）"),
                9.5,
                t.text_muted,
            ))
            .child(
                div()
                    .h(px(26.))
                    .w_full()
                    .rounded(px(6.))
                    .bg(t.input)
                    .border_1()
                    .border_color(t.line)
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .child(
                        Input::new(&app.script_debug_condition_input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .w_full()
                            .text_size(px(10.5))
                            .font_family(mono_family())
                            .text_color(t.text),
                    ),
            );
        if !app.script_debug_settings.condition_history.is_empty() {
            let mut history_row = row()
                .items_center()
                .flex_wrap()
                .gap(px(4.))
                .w_full()
                .child(normal("最近条件：", 9., t.text_faint));
            for (idx, condition) in app
                .script_debug_settings
                .condition_history
                .iter()
                .take(8)
                .enumerate()
            {
                let value = condition.clone();
                history_row = history_row.child(
                    div()
                        .id(SharedString::from(format!(
                            "script-debug-condition-history-{idx}"
                        )))
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(t.bg_2)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_script_debug_condition_history(value.clone(), window, cx)
                        }))
                        .child(mono(
                            condition.clone(),
                            9.,
                            t.text_muted,
                            FontWeight::NORMAL,
                        )),
                );
            }
            editor = editor.child(history_row);
        }
        editor
            .child(
                row()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        button(&t, BtnKind::Primary, None, "应用条件", 24., true)
                            .id("script-debug-condition-apply")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_script_debug_breakpoint_condition(cx)
                            })),
                    )
                    .child(
                        button(&t, BtnKind::Secondary, None, "清除条件", 24., true)
                            .id("script-debug-condition-clear")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.clear_script_debug_breakpoint_condition(window, cx)
                            })),
                    ),
            )
            .into_any_element()
    } else {
        normal(
            "选择断点后可编辑条件；留空表示每次命中都暂停，条件求值异常时按命中处理",
            10.,
            t.text_faint,
        )
        .into_any_element()
    };
    let breakpoint_card = card(&t)
        .flex_none()
        .px(px(10.))
        .py(px(10.))
        .gap(px(6.))
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Alert, t.warn_text, 12.))
                .child(semibold("断点条件", 11.5, t.text))
                .child(div().flex_1())
                .child(normal(
                    format!("{} 个", app.script_debug_breakpoints.len()),
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            div()
                .id("script-debug-bp-list")
                .w_full()
                .max_h(px(82.))
                .overflow_y_scroll()
                .child(bp_rows),
        )
        .child(condition_editor);

    let eval_card = card(&t)
        .flex_none()
        .px(px(10.))
        .py(px(10.))
        .gap(px(6.))
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Code, t.accent_text, 12.))
                .child(semibold("表达式求值", 11.5, t.text))
                .child(div().flex_1())
                .child(normal("仅暂停时可用", 10., t.text_faint)),
        )
        .child(
            div()
                .h(px(26.))
                .w_full()
                .rounded(px(6.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .px(px(6.))
                .flex()
                .items_center()
                .child(
                    Input::new(&app.script_debug_eval_input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_size(px(10.5))
                        .font_family(mono_family())
                        .text_color(t.text),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Play), "求值", 24., true)
                        .id("script-debug-eval")
                        .on_click(cx.listener(|this, _, _, cx| this.script_debug_evaluate(cx))),
                )
                .child(if let Some((ok, text)) = &app.script_debug_eval_result {
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(paragraph(
                            format!("= {text}"),
                            10.,
                            if *ok { t.ok_text } else { t.danger_text },
                        ))
                        .into_any_element()
                } else {
                    normal(
                        "暂停后可读取局部变量与 pm 对象",
                        10.,
                        t.text_faint,
                    )
                    .into_any_element()
                }),
        );

    let variables_card = card(&t)
        .flex_none()
        .px(px(10.))
        .py(px(10.))
        .gap(px(6.))
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Layers, t.text_muted, 12.))
                .child(semibold("变量查看", 11.5, t.text))
                .child(div().flex_1())
                .child(normal(
                    format!("{} 项", app.script_debug_variables.len()),
                    10.,
                    t.text_faint,
                )),
        )
        .child({
            let mut rows = col().gap(px(4.)).w_full();
            if app.script_debug_variables.is_empty() {
                rows = rows.child(normal(
                    "暂停时显示脚本局部变量与 pm 作用域变量",
                    10.5,
                    t.text_faint,
                ));
            } else {
                for var in &app.script_debug_variables {
                    rows = rows.child(
                        row()
                            .w_full()
                            .items_start()
                            .gap(px(5.))
                            .child(
                                div()
                                    .flex_none()
                                    .mt(px(1.))
                                    .px(px(4.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .bg(t.panel_2)
                                    .child(normal(scope_label(&var.scope), 9., t.text_faint)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(mono(
                                        format!("{} = {}", var.name, var.value),
                                        10.,
                                        t.text,
                                        FontWeight::NORMAL,
                                    )),
                            ),
                    );
                }
            }
            div()
                .id("script-debug-variables-scroll")
                .w_full()
                .max_h(px(170.))
                .overflow_y_scroll()
                .child(rows)
        });

    let mut output_rows = col().gap(px(4.)).w_full();
    if let Some(summary) = &app.script_debug_summary {
        output_rows = output_rows.child(paragraph(summary.clone(), 10.5, t.text_muted));
    }
    if let Some(error) = &app.script_debug_error {
        output_rows = output_rows.child(paragraph(error.clone(), 10.5, t.danger_text));
    }
    for test in &app.script_debug_tests {
        let ok = test.passed || test.skipped;
        let color = if test.skipped {
            t.text_faint
        } else if ok {
            t.ok_text
        } else {
            t.danger_text
        };
        let suffix = if test.skipped {
            "（跳过）".to_string()
        } else if ok {
            String::new()
        } else {
            format!(
                "：{}",
                test.error.clone().unwrap_or_else(|| "断言失败".to_string())
            )
        };
        output_rows = output_rows.child(
            row()
                .items_start()
                .gap(px(5.))
                .child(icon(
                    if ok { Ic::Check } else { Ic::Alert },
                    color,
                    10.,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(
                            format!("{}{}", test.name, suffix),
                            10.,
                            color,
                        )),
                ),
        );
    }
    for entry in &app.script_debug_logs {
        let color = level_color(&entry.level, &t);
        output_rows = output_rows.child(
            div()
                .w_full()
                .text_size(px(10.))
                .line_height(relative(1.4))
                .font_family(mono_family())
                .text_color(color)
                .child(SharedString::from(format!(
                    "[{}] {}",
                    entry.level, entry.message
                ))),
        );
    }
    if app.script_debug_logs.is_empty()
        && app.script_debug_tests.is_empty()
        && app.script_debug_summary.is_none()
        && app.script_debug_error.is_none()
    {
        output_rows = output_rows.child(normal(
            "运行或调试完成后在此显示断言与 Console 输出",
            10.5,
            t.text_faint,
        ));
    }

    let output_card = card(&t)
        .flex_1()
        .min_h(px(120.))
        .px(px(10.))
        .py(px(10.))
        .gap(px(6.))
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Terminal, t.text_muted, 12.))
                .child(semibold("执行输出", 11.5, t.text))
                .child(div().flex_1())
                .child(normal(
                    format!("{} 条 Console", app.script_debug_logs.len()),
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            div()
                .id("script-debug-output-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .child(output_rows),
        );

    let right_col = col()
        .flex_none()
        .w(px(340.))
        .h_full()
        .min_h(px(0.))
        .gap(px(10.))
        .child(controls_card)
        .child(breakpoint_card)
        .child(eval_card)
        .child(variables_card)
        .child(output_card);

    let body = row()
        .flex_1()
        .min_h(px(0.))
        .gap(px(12.))
        .px(px(16.))
        .child(source_pane)
        .child(right_col);

    let footer = row()
        .items_center()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(14.))
        .child(
            row()
                .flex_1()
                .min_w(px(0.))
                .items_start()
                .gap(px(5.))
                .child(icon(Ic::Info, t.text_faint, 11.))
                .child(paragraph(
                    "调试运行在后台线程执行；暂停时间不计入脚本超时。无断点时会从入口暂停；选中断点可设置 JS 条件表达式，命中且条件为真时才暂停；暂停后可继续 / 单步 / 停止或对局部变量与 pm 表达式求值。",
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "关闭", 30., false)
                .id("script-debug-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_script_debug(cx))),
        );

    div()
        .id("script-debug-backdrop")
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
                .w(px(1040.))
                .h(px(680.))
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
