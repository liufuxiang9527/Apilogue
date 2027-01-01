//! 04 · 集合运行器与测试（顺序执行集合请求 + 脚本/断言 + 实时结果）

use crate::app::{
    format_runner_run_time, ApilogueApp, MainScreen, RunResult, RunnerLogKind,
    RunnerResultFilter, RunnerStatus, View,
};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::Method as CoreMethod;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(tabstrip(app, &t, cx))
        .child(
            col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .px(px(20.))
                .pt(px(14.))
                .pb(px(14.))
                .gap(px(12.))
                .child(header(app, &t, cx))
                .child(stat_cards(app, &t))
                .child(
                    row()
                        .flex_1()
                        .min_h(px(0.))
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_none()
                                .w(px(372.))
                                .h_full()
                                .gap(px(12.))
                                .child(queue_card(app, &t))
                                .child(recent_runs_card(app, &t, cx)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .h_full()
                                .gap(px(12.))
                                .child(results_card(app, &t, cx))
                                .child(console_card(app, &t, cx)),
                        ),
                ),
        )
        .into_any_element()
}

fn ui_method(core: CoreMethod) -> Method {
    match core {
        CoreMethod::Get => Method::Get,
        CoreMethod::Post => Method::Post,
        CoreMethod::Put => Method::Put,
        CoreMethod::Patch => Method::Patch,
        CoreMethod::Delete | CoreMethod::Head | CoreMethod::Options => Method::Del,
    }
}

/* ----------------------------- tabs ----------------------------- */

fn tabstrip(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let collection_name = app
        .runner_active_collection_id()
        .and_then(|id| app.collections.iter().find(|c| c.id == id))
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "集合运行器".to_string());
    let env_name = app.active_env_name();
    row()
        .flex_none()
        .h(px(40.))
        .w_full()
        .bg(t.panel)
        .border_b_1()
        .border_color(t.line)
        .pl(px(10.))
        .child(
            row()
                .relative()
                .h_full()
                .pl(px(14.))
                .pr(px(10.))
                .gap(px(8.))
                .border_r_1()
                .border_color(t.line)
                .bg(t.bg)
                .child(icon(Ic::Play, t.accent_text, 13.))
                .child(
                    div()
                        .max_w(px(280.))
                        .overflow_hidden()
                        .child(semibold(format!("集合运行器 · {collection_name}"), 12.5, t.text).truncate()),
                )
                .child(icon(Ic::Close, t.text_muted, 10.))
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .bottom(px(0.))
                        .h(px(2.))
                        .bg(t.accent),
                ),
        )
        .child(
            row()
                .id("runner-tab-workspace")
                .h_full()
                .px(px(14.))
                .gap(px(8.))
                .border_r_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Main(MainScreen::Workspace), cx)
                }))
                .child(method_tag(&t, Method::Post, 17., 34., 9.))
                .child(normal("请求工作区", 12.5, t.text_muted))
                .child(icon(Ic::Close, t.text_faint, 10.)),
        )
        .child(div().flex_1())
        .child(
            div().pr(px(12.)).child(
                row()
                    .id("runner-env-select")
                    .h(px(28.))
                    .px(px(9.))
                    .gap(px(7.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go(View::Main(MainScreen::Environment), cx)
                    }))
                    .child(dot(7., t.accent))
                    .child(normal("环境", 12., t.text_muted))
                    .child(semibold(env_name, 12., t.text))
                    .child(icon(Ic::ChevDown, t.text_muted, 10.)),
            ),
        )
        .into_any_element()
}

/* ----------------------------- head ----------------------------- */

fn header(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let running = matches!(
        app.runner_status,
        RunnerStatus::Running | RunnerStatus::Paused
    );
    let paused = app.runner_status == RunnerStatus::Paused;
    let active_id = app.runner_active_collection_id();
    let collection = active_id
        .as_ref()
        .and_then(|id| app.collections.iter().find(|c| &c.id == id));
    let collection_name = collection
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "未选择集合".to_string());
    let req_count = collection.map(|c| c.requests.len()).unwrap_or(0);
    let iterations = app
        .runner_iterations_input
        .read(cx)
        .value()
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| *n >= 1)
        .unwrap_or(1)
        .min(50);
    let env_name = app.active_env_name();
    let data_ok = app
        .runner_data_info
        .as_ref()
        .filter(|info| info.error.is_none());
    let run_mode_text = if app.runner_retry_mode {
        format!("失败重跑 · {} 个失败项", app.runner_total)
    } else {
        match data_ok {
            Some(info) => format!(
                "数据文件 {}（{} 行，每行 1 次迭代）",
                info.file_name, info.rows
            ),
            None => format!("迭代 {iterations} 次"),
        }
    };

    let (tone, status_text) = match app.runner_status {
        RunnerStatus::Idle => (Tone::Neutral, "未运行".to_string()),
        RunnerStatus::Running => (
            Tone::Ok,
            format!("运行中 · {}/{}", app.runner_done, app.runner_total),
        ),
        RunnerStatus::Paused => (
            Tone::Warn,
            format!("已暂停 · {}/{}", app.runner_done, app.runner_total),
        ),
        RunnerStatus::Finished => (Tone::Ok, "已完成".to_string()),
        RunnerStatus::Stopped => (Tone::Warn, "已停止".to_string()),
    };
    let status_icon = match app.runner_status {
        RunnerStatus::Running => Ic::Refresh,
        RunnerStatus::Paused | RunnerStatus::Idle => Ic::Pause,
        RunnerStatus::Finished => Ic::Check,
        RunnerStatus::Stopped => Ic::Stop,
    };

    let iter_input = Input::new(&app.runner_iterations_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);
    let delay_input = Input::new(&app.runner_delay_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);
    let retries_input = Input::new(&app.runner_retries_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);
    let random_delay_input = Input::new(&app.runner_delay_random_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);
    let concurrency_input = Input::new(&app.runner_concurrency_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);
    let max_failures_input = Input::new(&app.runner_max_failures_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);
    let max_duration_input = Input::new(&app.runner_max_duration_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);

    let webhook_input = Input::new(&app.runner_webhook_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .font_family(mono_family())
        .text_color(t.text);

    let top = row()
        .flex_none()
        .items_start()
        .gap(px(12.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(4.))
                .child(bold("集合运行器", 17., t.text))
                .child(normal(
                    format!(
                        "{collection_name} · {req_count} 个请求 · {run_mode_text} · 环境 {env_name} · Pre-request / Tests 真实执行",
                    ),
                    11.5,
                    t.text_muted,
                )),
        )
        .child(
            row()
                .flex_none()
                .gap(px(8.))
                .pt(px(2.))
                .child(
                    row()
                        .h(px(30.))
                        .px(px(9.))
                        .gap(px(6.))
                        .rounded(px(8.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(normal("迭代", 11.5, t.text_muted))
                        .child(div().w(px(38.)).child(iter_input)),
                )
                .child(
                    row()
                        .h(px(30.))
                        .px(px(9.))
                        .gap(px(6.))
                        .rounded(px(8.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(normal("间隔", 11.5, t.text_muted))
                        .child(div().w(px(56.)).child(delay_input))
                        .child(normal("ms", 10.5, t.text_faint)),
                )
                .child(
                    row()
                        .h(px(30.))
                        .px(px(9.))
                        .gap(px(6.))
                        .rounded(px(8.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(normal("重试", 11.5, t.text_muted))
                        .child(div().w(px(36.)).child(retries_input))
                        .child(normal("次", 10.5, t.text_faint)),
                )
                .child(
                    row()
                        .h(px(30.))
                        .px(px(9.))
                        .gap(px(6.))
                        .rounded(px(8.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(normal("并发", 11.5, t.text_muted))
                        .child(div().w(px(36.)).child(concurrency_input))
                        .child(normal("迭代", 10.5, t.text_faint)),
                )
                .child(pill(&t, tone, Some(status_icon), status_text))
                .child(
                    button(
                        &t,
                        BtnKind::Primary,
                        Some(Ic::Play),
                        if paused {
                            "已暂停"
                        } else if running {
                            "运行中…"
                        } else {
                            "开始运行"
                        },
                        30.,
                        true,
                    )
                    .id("runner-start")
                    .on_click(cx.listener(|this, _, window, cx| this.start_runner(window, cx))),
                )
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        if paused { Some(Ic::Play) } else { Some(Ic::Pause) },
                        if paused { "继续" } else { "暂停" },
                        30.,
                        true,
                    )
                    .id("runner-pause")
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.runner_status == RunnerStatus::Paused {
                            this.resume_runner(window, cx)
                        } else {
                            this.pause_runner(cx)
                        }
                    })),
                )
                .child(
                    button(&t, BtnKind::DangerSoft, Some(Ic::Stop), "停止", 30., true)
                        .id("runner-stop")
                        .on_click(cx.listener(|this, _, window, cx| this.stop_runner(window, cx))),
                ),
        );

    let mut chips = row().flex_none().flex_wrap().gap(px(6.)).items_center();
    chips = chips.child(normal("运行集合", 11., t.text_faint));
    if app.collections.is_empty() {
        chips = chips.child(normal("暂无集合", 11.5, t.text_faint));
    }
    for (idx, col) in app.collections.iter().enumerate() {
        let active = active_id.as_deref() == Some(col.id.as_str());
        let cid = col.id.clone();
        let base = row()
            .id(("runner-col", idx))
            .h(px(26.))
            .px(px(9.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer();
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Folder, t.accent_text, 12.))
                .child(raw_semibold(col.name.clone(), 11.5, t.accent_text))
                .child(mono(
                    col.requests.len().to_string(),
                    10.,
                    t.accent_text,
                    FontWeight::SEMIBOLD,
                ))
        } else {
            base.bg(t.panel)
                .border_color(t.line)
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .child(icon(Ic::Folder, t.text_faint, 12.))
                .child(raw_normal(col.name.clone(), 11.5, t.text_muted))
                .child(mono(
                    col.requests.len().to_string(),
                    10.,
                    t.text_faint,
                    FontWeight::MEDIUM,
                ))
        };
        chips = chips.child(el.on_click(cx.listener(move |this, _, _, cx| {
            this.set_runner_collection(cid.clone(), cx)
        })));
    }
    let monitor_count = app
        .runner_monitors
        .iter()
        .filter(|monitor| {
            (monitor.workspace_id.is_empty()
                || monitor.workspace_id == app.active_workspace_id)
                && monitor.enabled
        })
        .count();
    chips = chips.child(
        row()
            .id("runner-monitor-open")
            .h(px(26.))
            .px(px(9.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(if monitor_count > 0 {
                t.accent_line
            } else {
                t.line
            })
            .bg(if monitor_count > 0 {
                t.accent_soft
            } else {
                t.panel
            })
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_runner_monitor_modal(window, cx)
            }))
            .child(icon(
                Ic::Clock,
                if monitor_count > 0 {
                    t.accent_text
                } else {
                    t.text_muted
                },
                12.,
            ))
            .child(normal(
                "定时监控",
                11.5,
                if monitor_count > 0 {
                    t.accent_text
                } else {
                    t.text_muted
                },
            ))
            .child(if monitor_count > 0 {
                tag(&t, t.accent_text, t.accent_soft, format!("{monitor_count} 启用"))
            } else {
                div()
            }),
    );

    let data_input = Input::new(&app.runner_data_path_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.))
        .font_family(mono_family())
        .text_color(t.text_2);
    let info_el: AnyElement = match &app.runner_data_info {
        Some(info) if info.error.is_some() => row()
            .gap(px(5.))
            .child(icon(Ic::Alert, t.danger_text, 12.))
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    normal(
                        info.error.clone().unwrap_or_default(),
                        10.5,
                        t.danger_text,
                    )
                    .truncate(),
                ),
            )
            .into_any_element(),
        Some(info) => row()
            .gap(px(5.))
            .child(icon(Ic::Check, t.ok, 12.))
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    normal(
                        format!(
                            "{} · {} 行{} · 列：{}",
                            info.file_name,
                            info.rows,
                            if info.truncated {
                                "（仅加载前 200 行，流式读取）"
                            } else {
                                ""
                            },
                            info.columns.join(", ")
                        ),
                        10.5,
                        t.text_muted,
                    )
                    .truncate(),
                ),
            )
            .into_any_element(),
        None => div()
            .child(normal(
                "未使用数据文件：按迭代次数运行；每行数据可通过 pm.iterationData 读取，也可在 {{变量}} 中直接引用列名",
                10.5,
                t.text_faint,
            ))
            .into_any_element(),
    };
    let data_row = row()
        .flex_none()
        .gap(px(8.))
        .items_center()
        .child(normal("数据文件", 11., t.text_faint))
        .child(
            row()
                .flex_none()
                .w(px(360.))
                .h(px(28.))
                .px(px(9.))
                .gap(px(6.))
                .rounded(px(7.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .child(icon(Ic::File, t.text_faint, 12.))
                .child(div().flex_1().min_w(px(0.)).child(data_input)),
        )
        .child(
            button(&t, BtnKind::Secondary, Some(Ic::Folder), "选择数据文件…", 28., true)
                .id("runner-data-pick")
                .on_click(cx.listener(|this, _, window, cx| this.pick_runner_data_file(window, cx))),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "加载", 28., true)
                .id("runner-data-load")
                .on_click(cx.listener(|this, _, _, cx| this.preview_runner_data(cx))),
        )
        .child(div().flex_1().min_w(px(0.)).child(info_el));

    let options: [(&'static str, &'static str, bool); 4] = [
        (
            "runner-opt-continue",
            "遇错继续",
            app.runner_continue_on_error,
        ),
        ("runner-opt-save", "保存响应", app.runner_save_responses),
        ("runner-opt-reset", "每轮重置变量", app.runner_reset_variables),
        (
            "runner-opt-keep",
            "保持会话变量",
            app.runner_keep_session_variables,
        ),
    ];
    let mut options_row = row()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .child(normal("运行选项", 11., t.text_faint));
    for (idx, (id, label, checked)) in options.iter().enumerate() {
        let chip = row()
            .id(*id)
            .h(px(26.))
            .px(px(9.))
            .gap(px(5.))
            .items_center()
            .rounded(px(7.))
            .border_1()
            .border_color(if *checked { t.accent_line } else { t.line })
            .bg(if *checked { t.accent_soft } else { t.panel })
            .child(if *checked {
                icon(Ic::Check, t.accent_text, 11.)
            } else {
                icon(Ic::Close, t.text_faint, 11.)
            })
            .child(normal(
                *label,
                11.5,
                if *checked { t.accent_text } else { t.text_muted },
            ));
        let chip = if running {
            chip
        } else {
            chip.hover(move |s| s.bg(t.panel_2)).cursor_pointer().on_click(
                cx.listener(move |this, _, _, cx| match idx {
                    0 => this.toggle_runner_continue_on_error(cx),
                    1 => this.toggle_runner_save_responses(cx),
                    2 => this.toggle_runner_reset_variables(cx),
                    _ => this.toggle_runner_keep_session_variables(cx),
                }),
            )
        };
        options_row = options_row.child(chip);
    }

    // RUN-12: stop conditions (max failures / max duration) and random delay range.
    let limits_row = row()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .child(normal("停止与延迟", 11., t.text_faint))
        .child(
            row()
                .h(px(26.))
                .px(px(9.))
                .gap(px(5.))
                .rounded(px(7.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .child(normal("随机延迟上限", 11.5, t.text_muted))
                .child(div().w(px(48.)).child(random_delay_input))
                .child(normal("ms", 10.5, t.text_faint))
                .child(normal("0 = 固定", 10., t.text_faint)),
        )
        .child(
            row()
                .h(px(26.))
                .px(px(9.))
                .gap(px(5.))
                .rounded(px(7.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .child(normal("最大失败", 11.5, t.text_muted))
                .child(div().w(px(40.)).child(max_failures_input))
                .child(normal("次", 10.5, t.text_faint))
                .child(normal("0 = 不限", 10., t.text_faint)),
        )
        .child(
            row()
                .h(px(26.))
                .px(px(9.))
                .gap(px(5.))
                .rounded(px(7.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .child(normal("最大时长", 11.5, t.text_muted))
                .child(div().w(px(62.)).child(max_duration_input))
                .child(normal("ms", 10.5, t.text_faint))
                .child(normal("0 = 不限", 10., t.text_faint)),
        );

    // AUTO-05: optional completion Webhook (POST JSON summary when a run ends).
    let notify_row = row()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .child(normal("完成通知", 11., t.text_faint))
        .child(
            row()
                .h(px(26.))
                .px(px(9.))
                .gap(px(5.))
                .rounded(px(7.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .child(normal("Webhook", 11.5, t.text_muted))
                .child(div().w(px(420.)).child(webhook_input))
                .child(normal("http/https · 运行结束 POST JSON 汇总", 10., t.text_faint)),
        );

    col()
        .flex_none()
        .gap(px(8.))
        .child(top)
        .child(chips)
        .child(options_row)
        .child(limits_row)
        .child(notify_row)
        .child(data_row)
        .into_any_element()
}

/* ----------------------------- metrics ----------------------------- */

fn metric(
    t: &Tokens,
    ic: Ic,
    label: &'static str,
    value: String,
    small: String,
    color: Rgba,
) -> AnyElement {
    card(t)
        .flex_1()
        .min_w(px(0.))
        .px(px(14.))
        .py(px(11.))
        .gap(px(2.))
        .child(
            row()
                .gap(px(6.))
                .child(icon(ic, t.text_faint, 13.))
                .child(normal(label, 11.5, t.text_muted)),
        )
        .child(
            row()
                .items_end()
                .gap(px(6.))
                .child(mono(value, 20., color, FontWeight::BOLD))
                .child(div().pb(px(3.)).child(normal(small, 11., t.text_faint))),
        )
        .into_any_element()
}

fn stat_cards(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let passed = app.runner_results.iter().filter(|r| r.passed()).count();
    let skipped = app.runner_results.iter().filter(|r| r.skipped).count();
    let failed = app
        .runner_results
        .len()
        .saturating_sub(passed + skipped);
    let tests_total: usize = app.runner_results.iter().map(|r| r.tests.len()).sum();
    let tests_passed: usize = app
        .runner_results
        .iter()
        .map(|r| r.tests.iter().filter(|x| x.passed && !x.skipped).count())
        .sum();
    let elapsed: Vec<u64> = app
        .runner_results
        .iter()
        .filter_map(|r| r.elapsed_ms)
        .collect();
    let avg = if elapsed.is_empty() {
        0
    } else {
        elapsed.iter().sum::<u64>() / elapsed.len() as u64
    };
    let last_failed = app
        .runner_results
        .iter()
        .find(|r| !r.passed() && !r.skipped)
        .map(|r| r.request_name.clone())
        .unwrap_or_else(|| "无".to_string());
    let executed_text = if skipped > 0 {
        format!("已执行 {} · 跳过 {skipped}", app.runner_results.len())
    } else {
        format!("已执行 {}", app.runner_results.len())
    };
    row()
        .flex_none()
        .gap(px(12.))
        .child(metric(
            t,
            Ic::Check,
            "通过请求",
            passed.to_string(),
            executed_text,
            t.ok_text,
        ))
        .child(metric(
            t,
            Ic::Alert,
            "失败请求",
            failed.to_string(),
            last_failed,
            if failed > 0 { t.danger_text } else { t.text_faint },
        ))
        .child(metric(
            t,
            Ic::Shield,
            "断言通过",
            tests_passed.to_string(),
            format!("/ {tests_total}"),
            t.accent_text,
        ))
        .child(metric(t, Ic::Zap, "平均耗时", avg.to_string(), "ms".to_string(), t.text))
        .into_any_element()
}

/* ----------------------------- queue ----------------------------- */

fn st_icon(t: &Tokens, kind: u8) -> Div {
    match kind {
        0 => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.ok_soft)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Check, t.ok, 10.)),
        1 => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.danger_soft)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Close, t.danger, 10.)),
        2 => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Refresh, t.on_accent, 10.)),
        4 => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.panel_2)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::ChevRight, t.text_muted, 10.)),
        _ => div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .border_1()
            .border_dashed()
            .border_color(t.line_3),
    }
}

fn queue_card(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let t = *t;
    let active_id = app.runner_active_collection_id();
    let collection = active_id
        .as_ref()
        .and_then(|id| app.collections.iter().find(|c| &c.id == id));
    let req_count = collection.map(|c| c.requests.len()).unwrap_or(0);
    let running = matches!(
        app.runner_status,
        RunnerStatus::Running | RunnerStatus::Paused
    );
    let paused = app.runner_status == RunnerStatus::Paused;
    let iterations = app.runner_iterations;
    let current_iteration = if req_count == 0 || (app.runner_done == 0 && !running) {
        0
    } else {
        app.runner_iteration.clamp(1, iterations.max(1))
    };

    let mut list = col().px(px(8.)).pt(px(4.)).pb(px(6.)).gap(px(1.));
    match collection {
        None => {
            list = list.child(
                col()
                    .items_center()
                    .pt(px(60.))
                    .gap(px(6.))
                    .child(icon(Ic::Play, t.text_faint, 20.))
                    .child(normal("还没有集合", 11.5, t.text_faint))
                    .child(normal("先在工作区创建集合与请求", 10.5, t.text_faint)),
            );
        }
        Some(coll) if coll.requests.is_empty() => {
            list = list.child(
                col()
                    .items_center()
                    .pt(px(60.))
                    .gap(px(6.))
                    .child(icon(Ic::Play, t.text_faint, 20.))
                    .child(normal("集合中没有请求", 11.5, t.text_faint))
                    .child(normal("在工作区为该集合添加请求后即可运行", 10.5, t.text_faint)),
            );
        }
        Some(coll) => {
            for req in &coll.requests {
                let core = CoreMethod::from_name(&req.method).unwrap_or(CoreMethod::Get);
                let m = ui_method(core);
                let latest = app
                    .runner_results
                    .iter()
                    .find(|r| r.request_id == req.id);
                let is_running = running && app.runner_running_request.as_deref() == Some(req.id.as_str());
                let (kind, sub) = if let Some(result) = latest {
                    let tp = result.tests.iter().filter(|x| x.passed && !x.skipped).count();
                    let tt = result.tests.len();
                    if result.skipped {
                        (
                            4,
                            format!("迭代 {} · 已跳过（skipRequest）", result.iteration),
                        )
                    } else {
                        let attempt_text = if result.attempt > 1 {
                            format!(" · 尝试 {}", result.attempt)
                        } else {
                            String::new()
                        };
                        let sub = if let Some(err) = &result.error {
                            format!(
                                "迭代 {}{attempt_text} · {}",
                                result.iteration,
                                err.lines().next().unwrap_or(err)
                            )
                        } else {
                            format!(
                                "迭代 {}{attempt_text} · HTTP {} · 断言 {}/{} · {} ms",
                                result.iteration,
                                result.status
                                    .map(|c| c.to_string())
                                    .unwrap_or_else(|| "—".into()),
                                tp,
                                tt,
                                result
                                    .elapsed_ms
                                    .map(|ms| ms.to_string())
                                    .unwrap_or_else(|| "—".into())
                            )
                        };
                        (if result.passed() { 0 } else { 1 }, sub)
                    }
                } else if is_running {
                    (2, format!("迭代 {current_iteration} · 运行中…"))
                } else {
                    (3, "等待执行".to_string())
                };
                let mut r = row()
                    .h(px(50.))
                    .px(px(8.))
                    .gap(px(9.))
                    .rounded(px(8.));
                if kind == 2 {
                    r = r.bg(t.accent_soft);
                }
                list = list.child(
                    r.child(method_tag(&t, m, 17., 34., 9.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(2.))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .child(txt(req.name.clone(), 12.5, t.text, FontWeight::MEDIUM).truncate()),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .child(normal(sub, 10.5, t.text_faint).truncate()),
                                ),
                        )
                        .child(st_icon(&t, kind)),
                );
            }
        }
    }

    let progress_width = if app.runner_total == 0 {
        0.0
    } else {
        (150.0 * app.runner_done as f32 / app.runner_total as f32).min(150.0)
    };
    let progress_text = if running && paused {
        format!("已暂停 · 迭代 {current_iteration} / {iterations}")
    } else if running {
        format!("迭代 {current_iteration} / {iterations} 进行中")
    } else if app.runner_status == RunnerStatus::Finished {
        format!("已完成 {iterations} 次迭代")
    } else if app.runner_status == RunnerStatus::Stopped {
        format!("已停止 · 完成 {}/{}", app.runner_done, app.runner_total)
    } else {
        format!("准备运行 · 共 {} 个请求", req_count)
    };

    card(&t)
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(14.))
                .pt(px(12.))
                .pb(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Play, t.accent_text, 14.))
                        .child(bold("执行队列", 12.5, t.text)),
                )
                .child(
                    row()
                        .gap(px(5.))
                        .child(dot(6., if running { t.accent } else { t.text_faint }))
                        .child(normal(if running { "实时" } else { "就绪" }, 11., t.text_faint)),
                ),
        )
        .child(
            col()
                .flex_none()
                .gap(px(6.))
                .px(px(14.))
                .pt(px(10.))
                .pb(px(8.))
                .child(
                    row()
                        .gap(px(8.))
                        .child(normal(progress_text, 11., t.text_muted))
                        .child(div().flex_1())
                        .child(mono(
                            format!("{}/{}", app.runner_done, app.runner_total),
                            10.5,
                            t.text_faint,
                            FontWeight::MEDIUM,
                        )),
                )
                .child(
                    div()
                        .w(px(150.))
                        .h(px(5.))
                        .rounded(px(3.))
                        .bg(t.panel_2)
                        .overflow_hidden()
                        .child(
                            div()
                                .w(px(progress_width))
                                .h_full()
                                .rounded(px(3.))
                                .bg(t.accent),
                        ),
                ),
        )
        .child(
            div()
                .id("runner-queue-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(list),
        )
        .child(
            row()
                .border_t_1()
                .border_color(t.line)
                .px(px(14.))
                .py(px(9.))
                .gap(px(8.))
                .child(icon(
                    if app.runner_data_info.as_ref().is_some_and(|i| i.error.is_none()) {
                        Ic::File
                    } else {
                        Ic::Globe
                    },
                    t.text_faint,
                    13.,
                ))
                .child(
                    div().flex_1().min_w(px(0.)).overflow_hidden().child(
                        normal(
                            queue_footer_text(app, current_iteration, running),
                            11.,
                            t.text_faint,
                        )
                        .truncate(),
                    ),
                )
                .child(normal("脚本 / 断言真实执行", 11., t.text_faint)),
        )
        .into_any_element()
}

fn queue_footer_text(app: &ApilogueApp, current_iteration: usize, running: bool) -> String {
    if let Some(info) = app
        .runner_data_info
        .as_ref()
        .filter(|info| info.error.is_none())
    {
        if running || app.runner_done > 0 {
            let row_no = current_iteration.max(1).min(info.rows.max(1));
            return format!(
                "数据文件 {} · 当前第 {}/{} 行",
                info.file_name, row_no, info.rows
            );
        }
        return format!("数据文件 {} · 共 {} 行", info.file_name, info.rows);
    }
    format!("使用当前环境 · {}", app.active_env_name())
}

/* ----------------------------- recent runs (RUN-14) ----------------------------- */

fn recent_runs_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let records = &app.runner_recent_runs;
    let body: AnyElement = if records.is_empty() {
        col()
            .items_center()
            .py(px(22.))
            .gap(px(4.))
            .child(icon(Ic::History, t.text_faint, 16.))
            .child(normal("尚无历史运行记录", 11., t.text_muted))
            .child(normal("完成或停止一次运行后在此记录并复用配置", 10., t.text_faint))
            .into_any_element()
    } else {
        let mut list = col().px(px(8.)).pt(px(4.)).pb(px(6.)).gap(px(3.)).w_full();
        for (idx, record) in records.iter().enumerate() {
            let stopped = record.status == "stopped";
            let status_color = if stopped {
                t.warn_text
            } else if record.failed > 0 {
                t.danger_text
            } else {
                t.ok_text
            };
            let status_label = if stopped {
                "已停止"
            } else if record.failed > 0 {
                "有失败"
            } else {
                "完成"
            };
            let retry_suffix = if record.retry_failed {
                " · 失败重跑"
            } else {
                ""
            };
            let title = format!("{}{}", record.collection_name, retry_suffix);
            let meta1 = format!(
                "{} · 迭代 {} · {}",
                format_runner_run_time(record.finished_at_ms),
                record.iterations,
                if record.environment.trim().is_empty() {
                    "—"
                } else {
                    record.environment.as_str()
                }
            );
            let meta2 = format!(
                "通过 {} / 失败 {} / 跳过 {} · 断言 {}/{} · {} ms",
                record.passed,
                record.failed,
                record.skipped,
                record.assertions_passed,
                record.assertions_total,
                record.duration_ms
            );
            let item = col()
                .id(("runner-recent", idx))
                .px(px(8.))
                .py(px(6.))
                .gap(px(2.))
                .rounded(px(7.))
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.use_runner_run_record(idx, window, cx)
                }))
                .child(
                    row()
                        .justify_between()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .child(bold(title, 11.5, t.text).truncate()),
                        )
                        .child(
                            row()
                                .flex_none()
                                .gap(px(4.))
                                .child(dot(5., status_color))
                                .child(normal(status_label, 10., status_color)),
                        ),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .child(normal(meta1, 10., t.text_faint).truncate()),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .child(mono(meta2, 9.5, t.text_muted, FontWeight::NORMAL).truncate()),
                );
            list = list.child(item);
        }
        div()
            .id("runner-recent-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(list)
            .into_any_element()
    };

    card(&t)
        .flex_none()
        .w_full()
        .h(px(196.))
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(14.))
                .pt(px(11.))
                .pb(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::History, t.text_muted, 13.))
                        .child(bold("最近运行", 12., t.text)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(mono(
                            format!(
                                "{} / {}",
                                records.len(),
                                apilogue_storage::RUNNER_RECENT_RUNS_MAX
                            ),
                            10.,
                            t.text_faint,
                            FontWeight::MEDIUM,
                        ))
                        .child(normal("点击复用配置", 10., t.text_faint)),
                ),
        )
        .child(body)
        .into_any_element()
}

/* ----------------------------- results ----------------------------- */

fn result_row(t: &Tokens, result: &RunResult) -> AnyElement {
    let skipped = result.skipped;
    let pass = result.passed();
    let tp = result.tests.iter().filter(|x| x.passed && !x.skipped).count();
    let tt = result.tests.len();
    let elapsed_text = result
        .elapsed_ms
        .map(|ms| format!("{ms} ms"))
        .unwrap_or_else(|| "—".to_string());
    let sub = if skipped {
        format!(
            "迭代 {} · 已跳过（pm.execution.skipRequest）",
            result.iteration
        )
    } else {
        let attempt_text = if result.attempt > 1 {
            format!(" · 尝试 {}", result.attempt)
        } else {
            String::new()
        };
        format!(
            "迭代 {}{attempt_text} · HTTP {} · 断言 {}/{} · {}",
            result.iteration,
            result
                .status
                .map(|c| format!("{} {}", c, result.status_text.trim()))
                .unwrap_or_else(|| "未发送".to_string()),
            tp,
            tt,
            elapsed_text
        )
    };
    let mut info = col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(2.))
        .child(
            row()
                .gap(px(7.))
                .child(
                    div()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(txt(
                            result.request_name.clone(),
                            12.,
                            if skipped {
                                t.text_muted
                            } else if pass {
                                t.text
                            } else {
                                t.danger_text
                            },
                            FontWeight::MEDIUM,
                        ).truncate()),
                )
                .child(mono(
                    if result.attempt > 1 {
                        format!("迭代 {} · 尝试 {}", result.iteration, result.attempt)
                    } else {
                        format!("迭代 {}", result.iteration)
                    },
                    10.,
                    t.text_faint,
                    FontWeight::NORMAL,
                )),
        )
        .child(
            div()
                .overflow_hidden()
                .child(normal(sub, 10.5, t.text_faint).truncate()),
        );
    if let Some(err) = &result.error {
        info = info.child(paragraph(err.clone(), 10.5, t.danger_text));
    }
    for failed in result.tests.iter().filter(|x| !x.passed).take(3) {
        let detail = match &failed.error {
            Some(err) => format!("{}：{}", failed.name, err.lines().next().unwrap_or(err)),
            None => failed.name.clone(),
        };
        info = info.child(
            row()
                .items_start()
                .gap(px(4.))
                .child(div().mt(px(3.)).child(dot(5., t.danger)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(detail, 10.5, t.danger_text)),
                ),
        );
    }
    if let Some(resp) = &result.response {
        let preview: String = resp.body.chars().take(240).collect();
        let preview = preview.lines().collect::<Vec<_>>().join(" ⏎ ");
        let more = if resp.body_truncated {
            "（已截断至 8000 字符）"
        } else {
            ""
        };
        info = info
            .child(
                row()
                    .gap(px(5.))
                    .child(icon(Ic::File, t.text_faint, 11.))
                    .child(normal(
                        format!(
                            "已保存响应 · HTTP {} {} · {} 字符{}",
                            resp.status,
                            resp.status_text.trim(),
                            resp.body.chars().count(),
                            more
                        ),
                        10.5,
                        t.text_muted,
                    )),
            )
            .child(
                div()
                    .w_full()
                    .min_w(px(0.))
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(6.))
                    .bg(t.panel_2)
                    .border_1()
                    .border_color(t.line)
                    .overflow_hidden()
                    .child(mono(preview, 10.5, t.text_2, FontWeight::NORMAL).truncate()),
            );
    }
    let mut r = row().items_start().px(px(8.)).py(px(8.)).gap(px(9.)).rounded(px(7.));
    if skipped {
        r = r.bg(t.panel_2);
    } else if !pass {
        r = r.bg(t.danger_soft);
    }
    r.child(st_icon(t, if skipped { 4 } else if pass { 0 } else { 1 }))
        .child(info)
        .child(mono(elapsed_text, 10.5, t.text_faint, FontWeight::MEDIUM))
        .into_any_element()
}

fn results_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let total = app.runner_results.len();
    let passed = app.runner_results.iter().filter(|r| r.passed()).count();
    let skipped = app.runner_results.iter().filter(|r| r.skipped).count();
    let failed = total.saturating_sub(passed + skipped);
    let running = matches!(
        app.runner_status,
        RunnerStatus::Running | RunnerStatus::Paused
    );
    let rerun_action: AnyElement = if failed > 0 && !running {
        row()
            .id("runner-rerun-failed")
            .h(px(24.))
            .px(px(8.))
            .gap(px(4.))
            .rounded(px(6.))
            .bg(t.danger_soft)
            .border_1()
            .border_color(t.danger)
            .cursor_pointer()
            .hover(move |s| s.bg(t.danger_soft))
            .on_click(cx.listener(|this, _, window, cx| {
                this.rerun_failed_runner(window, cx)
            }))
            .child(icon(Ic::Refresh, t.danger_text, 11.))
            .child(normal("重跑失败", 11., t.danger_text))
            .into_any_element()
    } else {
        div().into_any_element()
    };
    let export_actions: AnyElement = if total == 0 {
        row()
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(6.))
            .bg(t.bg_2)
            .border_1()
            .border_color(t.line)
            .child(icon(Ic::Download, t.text_faint, 11.))
            .child(normal("导出报告", 11., t.text_faint))
            .into_any_element()
    } else {
        row()
            .gap(px(4.))
            .child(
                row()
                    .id("runner-export-report")
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(4.))
                    .rounded(px(6.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.export_runner_report(window, cx)),
                    )
                    .child(icon(Ic::Download, t.text_muted, 11.))
                    .child(normal("JSON", 11., t.text_2)),
            )
            .child(
                row()
                    .id("runner-export-html")
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(4.))
                    .rounded(px(6.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.export_runner_html_report(window, cx)
                    }))
                    .child(icon(Ic::File, t.text_muted, 11.))
                    .child(normal("HTML", 11., t.text_2)),
            )
            .child(
                row()
                    .id("runner-export-junit")
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(4.))
                    .rounded(px(6.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.export_runner_junit_report(window, cx)
                    }))
                    .child(icon(Ic::Braces, t.text_muted, 11.))
                    .child(normal("JUnit", 11., t.text_2)),
            )
            .into_any_element()
    };
    let filtered: Vec<&RunResult> = app
        .runner_results
        .iter()
        .filter(|result| app.runner_result_filter.matches(result))
        .collect();
    let body: AnyElement = if total == 0 {
        col()
            .items_center()
            .pt(px(54.))
            .pb(px(40.))
            .gap(px(6.))
            .child(icon(Ic::Shield, t.text_faint, 20.))
            .child(normal("尚无运行结果", 11.5, t.text_muted))
            .child(normal("选择集合并点击「开始运行」执行请求与断言", 10.5, t.text_faint))
            .into_any_element()
    } else if filtered.is_empty() {
        col()
            .items_center()
            .pt(px(54.))
            .pb(px(40.))
            .gap(px(6.))
            .child(icon(Ic::Shield, t.text_faint, 20.))
            .child(normal(
                format!(
                    "当前筛选「{}」没有结果",
                    app.runner_result_filter.label()
                ),
                11.5,
                t.text_muted,
            ))
            .child(normal("切换筛选条件查看其他运行结果", 10.5, t.text_faint))
            .into_any_element()
    } else {
        let mut list = col().px(px(8.)).pt(px(6.)).pb(px(8.)).gap(px(2.)).w_full();
        for result in filtered {
            list = list.child(result_row(&t, result));
        }
        div()
            .id("runner-results-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(list)
            .into_any_element()
    };

    let count_for = |filter: RunnerResultFilter| -> usize {
        app.runner_results
            .iter()
            .filter(|result| filter.matches(result))
            .count()
    };
    let mut filter_row = row().gap(px(4.)).items_center();
    for filter in RunnerResultFilter::ALL {
        let count = count_for(filter);
        if filter == RunnerResultFilter::Skipped && count == 0 {
            continue;
        }
        let active = app.runner_result_filter == filter;
        let dot_color = match filter {
            RunnerResultFilter::All => Some(t.text_faint),
            RunnerResultFilter::Passed => Some(t.ok),
            RunnerResultFilter::Failed => Some(t.danger),
            RunnerResultFilter::Skipped => Some(t.text_muted),
        };
        let mut chip = row()
            .id(filter.id())
            .h(px(24.))
            .px(px(8.))
            .gap(px(5.))
            .rounded(px(6.))
            .border_1()
            .border_color(if active { t.line_3 } else { t.line })
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2));
        if active {
            chip = chip.bg(t.panel_2);
        }
        if let Some(color) = dot_color {
            chip = chip.child(dot(5., color));
        }
        chip = chip
            .child(normal(
                filter.label(),
                11.,
                if active { t.text } else { t.text_muted },
            ))
            .child(mono(
                count.to_string(),
                10.,
                if active { t.text } else { t.text_faint },
                FontWeight::SEMIBOLD,
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.runner_result_filter = filter;
                cx.notify();
            }));
        filter_row = filter_row.child(chip);
    }

    card(&t)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(14.))
                .pt(px(12.))
                .pb(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Shield, t.text_muted, 14.))
                        .child(bold("结果明细", 12.5, t.text)),
                )
                .child(
                    row()
                        .gap(px(4.))
                        .child(rerun_action)
                        .child(export_actions)
                        .child(filter_row),
                ),
        )
        .child(body)
        .into_any_element()
}

/* ----------------------------- console ----------------------------- */

fn console_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let clear: AnyElement = if app.runner_logs.is_empty() {
        div().into_any_element()
    } else {
        row()
            .id("runner-console-clear")
            .gap(px(4.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.clear_runner_logs(cx)))
            .child(icon(Ic::Trash, t.text_faint, 11.))
            .child(normal("清空", 11., t.text_faint))
            .into_any_element()
    };

    let body: AnyElement = if app.runner_logs.is_empty() {
        col()
            .items_center()
            .pt(px(30.))
            .pb(px(24.))
            .gap(px(5.))
            .child(icon(Ic::Terminal, t.text_faint, 18.))
            .child(normal("尚无运行日志", 11.5, t.text_faint))
            .child(normal("开始运行后显示请求、脚本 Console 与断言结果", 10.5, t.text_faint))
            .into_any_element()
    } else {
        let mut lines = col().px(px(14.)).pt(px(8.)).pb(px(10.)).gap(px(1.)).w_full();
        let code_size = app.code_font_size as f32;
        for entry in &app.runner_logs {
            let (glyph, color) = match entry.kind {
                RunnerLogKind::Info => ("·", t.text_muted),
                RunnerLogKind::Request => ("→", t.m_post),
                RunnerLogKind::Ok => ("✓", t.ok_text),
                RunnerLogKind::Fail => ("✗", t.danger_text),
                RunnerLogKind::Script => ("»", t.accent_text),
            };
            lines = lines.child(
                row()
                    .h(px((code_size * 1.6).max(18.)))
                    .gap(px(8.))
                    .child(mono(
                        entry.time.clone(),
                        (code_size - 2.0).max(9.),
                        t.text_faint,
                        FontWeight::NORMAL,
                    ))
                    .child(
                        div()
                            .w(px(10.))
                            .child(mono(glyph, code_size, color, FontWeight::BOLD)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(
                                mono(entry.message.clone(), code_size, color, FontWeight::NORMAL)
                                    .truncate(),
                            ),
                    ),
            );
        }
        div()
            .id("runner-console-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(lines)
            .into_any_element()
    };

    card(&t)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(14.))
                .pt(px(12.))
                .pb(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Terminal, t.text_muted, 14.))
                        .child(bold("Console", 12.5, t.text))
                        .child(mono(
                            app.runner_logs.len().to_string(),
                            10.,
                            t.text_faint,
                            FontWeight::MEDIUM,
                        )),
                )
                .child(clear),
        )
        .child(body)
        .into_any_element()
}
