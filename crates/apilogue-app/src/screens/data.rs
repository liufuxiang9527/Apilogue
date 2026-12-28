//! 数据与备份设置（DATA-12）：存储用量、清理策略、按时间/条数清理与手动清空。

use crate::app::{ApilogueApp, MainScreen, SettingsTab, View};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use std::path::Path;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let policy = app.cleanup_policy.normalized();
    let main = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(16.))
        .px(px(24.))
        .pb(px(14.))
        .child(page_head(
            &t,
            "数据与备份",
            "查看本地数据用量，配置历史记录 / 响应快照 / 回收站 / 日志的容量上限与保留天数，并按需清理",
            Some(
                pill(&t, Tone::Ok, Some(Ic::Database), "数据仅存本机")
                    .into_any_element(),
            ),
        ))
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .items_start()
                .gap(px(14.))
                .child(
                    col()
                        .id("data-main-scroll")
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
                                .child(overview_card(app, &t, cx))
                                .child(policy_card(app, &t, cx))
                                .child(manual_card(app, &t, cx)),
                        ),
                )
                .child(
                    col()
                        .flex_none()
                        .w(px(352.))
                        .min_w(px(352.))
                        .max_w(px(352.))
                        .h_full()
                        .gap(px(12.))
                        .child(usage_card(app, &t, &policy))
                        .child(files_card(app, &t))
                        .child(notes_card(&t)),
                ),
        );

    settings_page(&t, SettingsTab::Data, main.into_any_element(), cx)
}

fn card_head(t: &Tokens, ic: Ic, title: &'static str, right: impl Into<SharedString>) -> AnyElement {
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

fn data_input(entity: &Entity<InputState>, t: &Tokens) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(12.))
        .font_family(MONO_FONT)
        .text_color(t.text);
    row()
        .h(px(32.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(div().flex_1().min_w(px(0.)).child(input))
}

fn policy_field(
    t: &Tokens,
    label: &'static str,
    hint: &'static str,
    input: &Entity<InputState>,
) -> AnyElement {
    col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(5.))
        .child(normal(label, 11., t.text_muted))
        .child(data_input(input, t))
        .child(normal(hint, 10., t.text_faint))
        .into_any_element()
}

fn stat_box(t: &Tokens, value: String, label: &'static str) -> AnyElement {
    col()
        .flex_1()
        .min_w(px(0.))
        .h(px(54.))
        .px(px(9.))
        .py(px(6.))
        .rounded(px(8.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(mono(value, 15., t.text, FontWeight::BOLD))
        .child(normal(label, 10.5, t.text_faint))
        .into_any_element()
}

pub(crate) fn readable_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size(&p));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn overview_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let requests: usize = app
        .collections
        .iter()
        .map(|collection| collection.requests.len())
        .sum();
    let state_size = std::fs::metadata(apilogue_storage::state_path(&app.data_dir))
        .map(|meta| meta.len())
        .unwrap_or(0);
    card(t)
        .child(card_head(
            t,
            Ic::Database,
            "存储概览",
            "DATA-12 · 本地 state.json",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(16.))
                .gap(px(10.))
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(stat_box(
                            t,
                            format!("{} / {}", app.collections.len(), requests),
                            "集合 / 请求",
                        ))
                        .child(stat_box(t, app.history.len().to_string(), "请求历史"))
                        .child(stat_box(t, app.snapshots.len().to_string(), "响应快照"))
                        .child(stat_box(t, app.trash.len().to_string(), "回收站"))
                        .child(stat_box(t, app.cookies.len().to_string(), "Cookie"))
                        .child(stat_box(t, readable_bytes(state_size), "状态文件")),
                )
                .child(
                    col()
                        .gap(px(4.))
                        .child(normal("当前数据目录", 10.5, t.text_faint))
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.))
                                .p(px(8.))
                                .rounded(px(7.))
                                .bg(t.bg_2)
                                .border_1()
                                .border_color(t.line)
                                .child(
                                    paragraph(app.data_dir.display().to_string(), 10.5, t.text_2)
                                        .font_family(MONO_FONT)
                                        .line_height(relative(1.45)),
                                ),
                        ),
                )
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(
                            button(
                                t,
                                BtnKind::Secondary,
                                Some(Ic::ArrowRight),
                                "前往导入与迁移（.apilogue 数据包）",
                                30.,
                                true,
                            )
                            .id("data-go-import")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go(View::Main(MainScreen::Import), cx)
                            })),
                        )
                        .child(normal(
                            "数据包导出 / 导入可完成备份、恢复与跨设备迁移；凭据默认剔除。",
                            10.5,
                            t.text_faint,
                        )),
                ),
        )
        .into_any_element()
}

fn policy_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let mut body = col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(16.))
        .gap(px(12.))
        .child(paragraph(
            "修改后点击「应用并立即清理」或让输入框失焦（自动保存策略）。每次保存 state.json 时也会按当前策略裁剪记录；条数按最新在前保留，天数按记录时间清理（0 表示不按时间清理，历史旧数据无时间戳时不会被按天数删除）。",
            11.,
            t.text_muted,
        ))
        .child(
            row()
                .items_start()
                .gap(px(12.))
                .child(policy_field(
                    t,
                    "历史记录最大条数（1–500）",
                    "默认 50，保留最新记录；影响左侧历史列表与 state.json。",
                    &app.cleanup_history_max_input,
                ))
                .child(policy_field(
                    t,
                    "响应快照最大条数（1–100）",
                    "默认 20，保留最新保存的请求/响应快照。",
                    &app.cleanup_snapshot_max_input,
                ))
                .child(policy_field(
                    t,
                    "回收站最大条数（1–100）",
                    "默认 50，超出时丢弃最旧的回收站条目。",
                    &app.cleanup_trash_max_input,
                )),
        )
        .child(
            row()
                .items_start()
                .gap(px(12.))
                .child(policy_field(
                    t,
                    "历史记录保留天数（0 = 不限）",
                    "超过天数的历史记录在清理时删除；默认 0 不按时间清理。",
                    &app.cleanup_history_days_input,
                ))
                .child(policy_field(
                    t,
                    "响应快照保留天数（0 = 不限）",
                    "超过天数的响应快照在清理时删除；默认 0 不按时间清理。",
                    &app.cleanup_snapshot_days_input,
                )),
        )
        .child(
            row()
                .items_start()
                .gap(px(12.))
                .child(policy_field(
                    t,
                    "Runner 日志最大条数（20–2000）",
                    "默认 200，仅影响当前会话 Runner Console，不写入 state.json。",
                    &app.cleanup_runner_log_input,
                ))
                .child(policy_field(
                    t,
                    "同步日志最大条数（10–500）",
                    "默认 50，仅影响当前会话 WebDAV 同步日志。",
                    &app.cleanup_sync_log_input,
                )),
        );
    if let Some((ok, msg)) = &app.cleanup_feedback {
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
    body = body.child(
        row()
            .flex_wrap()
            .gap(px(8.))
            .child(
                button(
                    t,
                    BtnKind::Primary,
                    Some(Ic::Check),
                    "应用并立即清理",
                    30.,
                    true,
                )
                .id("data-cleanup-apply")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.apply_cleanup_policy(window, cx)
                })),
            )
            .child(
                button(t, BtnKind::Secondary, Some(Ic::Refresh), "恢复默认", 30., true)
                    .id("data-cleanup-reset")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reset_cleanup_policy_defaults(window, cx)
                    })),
            )
            .child(normal(
                "修改只影响历史 / 快照 / 回收站 / 会话日志，不会删除集合、请求或环境。",
                10.5,
                t.text_faint,
            )),
    );

    card(t)
        .child(card_head(
            t,
            Ic::Settings,
            "清理策略与容量上限",
            "DATA-12 · 输入失焦自动保存",
        ))
        .child(body)
        .into_any_element()
}

fn manual_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let action_btn = |id: &'static str, label: String, action: fn(&mut ApilogueApp, &mut Context<ApilogueApp>)| {
        let label_static: SharedString = label.into();
        button(t, BtnKind::DangerSoft, Some(Ic::Trash), &label_static, 30., true)
            .id(id)
            .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
    };
    card(t)
        .child(card_head(
            t,
            Ic::Trash,
            "手动清空",
            "操作前弹出确认",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(16.))
                .gap(px(10.))
                .child(paragraph(
                    "手动清空会立即写入 state.json（清空历史 / 快照 / 回收站 / Cookie 全部走统一危险操作确认弹窗）；无法撤销，请先确认数据包备份或 Git 镜像。",
                    11.,
                    t.text_muted,
                ))
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(action_btn(
                            "data-clear-history",
                            format!("清空历史（{}）", app.history.len()),
                            |this, cx| this.clear_history(cx),
                        ))
                        .child(action_btn(
                            "data-clear-snapshots",
                            format!("清空响应快照（{}）", app.snapshots.len()),
                            |this, cx| this.clear_snapshots(cx),
                        ))
                        .child(action_btn(
                            "data-clear-trash",
                            format!("清空回收站（{}）", app.trash.len()),
                            |this, cx| this.empty_trash(cx),
                        ))
                        .child(action_btn(
                            "data-clear-cookies",
                            format!("清空 Cookie Jar（{}）", app.cookies.len()),
                            |this, cx| this.request_clear_cookies(cx),
                        )),
                )
                .child(normal(
                    "响应示例与 Cookie 由各请求 / Cookie 管理器管理；清理策略不会删除请求、环境或全局变量。",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn usage_bar(t: &Tokens, current: usize, max: u32) -> Div {
    let ratio = if max == 0 {
        0.0
    } else {
        (current as f32 / max as f32).clamp(0.0, 1.0)
    };
    let filled = if current == 0 {
        0
    } else {
        ((ratio * 20.0).ceil() as usize).clamp(1, 20)
    };
    let color = if current >= max as usize {
        t.warn_text
    } else {
        t.accent
    };
    let mut bar = row().w_full().h(px(4.)).gap(px(2.));
    for i in 0..20 {
        bar = bar.child(
            div()
                .flex_1()
                .h_full()
                .rounded(px(2.))
                .bg(if i < filled { color } else { t.line }),
        );
    }
    bar
}

fn usage_row(
    t: &Tokens,
    label: &'static str,
    current: usize,
    max: u32,
) -> AnyElement {
    let value = if max == 0 || current >= max as usize {
        format!("{current} / {max}")
    } else {
        format!("{current} / {max}")
    };
    col()
        .gap(px(4.))
        .child(
            row()
                .justify_between()
                .child(normal(label, 11., t.text_muted))
                .child(mono(
                    value,
                    10.5,
                    if current >= max as usize {
                        t.warn_text
                    } else {
                        t.text_2
                    },
                    FontWeight::MEDIUM,
                )),
        )
        .child(usage_bar(t, current, max))
        .into_any_element()
}

fn usage_card(
    app: &ApilogueApp,
    t: &Tokens,
    policy: &apilogue_storage::CleanupPolicyData,
) -> AnyElement {
    card(t)
        .child(card_head(
            t,
            Ic::Database,
            "当前用量与上限",
            "条数按最新在前保留",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .gap(px(10.))
                .child(usage_row(t, "历史记录", app.history.len(), policy.history_max))
                .child(usage_row(
                    t,
                    "响应快照",
                    app.snapshots.len(),
                    policy.snapshot_max,
                ))
                .child(usage_row(t, "回收站", app.trash.len(), policy.trash_max))
                .child(usage_row(
                    t,
                    "Runner 日志（会话）",
                    app.runner_logs.len(),
                    policy.runner_log_max,
                ))
                .child(usage_row(
                    t,
                    "同步日志（会话）",
                    app.sync_logs.len(),
                    policy.sync_log_max,
                ))
                .child(usage_row(
                    t,
                    "Cookie Jar",
                    app.cookies.len(),
                    apilogue_storage::MAX_COOKIES as u32,
                ))
                .child(paragraph(
                    format!(
                        "保留天数：历史 {} 天 · 响应快照 {} 天（0 表示不限）。日志上限只影响当前会话，修改后下一次记录即生效。",
                        policy.history_retention_days, policy.snapshot_retention_days
                    ),
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn files_row(t: &Tokens, label: &'static str, value: String) -> AnyElement {
    row()
        .justify_between()
        .items_start()
        .gap(px(8.))
        .child(div().flex_none().w(px(100.)).child(normal(label, 11., t.text_muted)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(value, 10.5, t.text_2).font_family(MONO_FONT)),
        )
        .into_any_element()
}

fn files_card(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let state_size = std::fs::metadata(apilogue_storage::state_path(&app.data_dir))
        .map(|meta| meta.len())
        .unwrap_or(0);
    let draft_size = std::fs::metadata(app.data_dir.join(apilogue_storage::DRAFT_FILE))
        .map(|meta| meta.len())
        .unwrap_or(0);
    let layout_size = std::fs::metadata(app.data_dir.join(apilogue_storage::LAYOUT_FILE))
        .map(|meta| meta.len())
        .unwrap_or(0);
    let git_dir = app.data_dir.join(apilogue_storage::GIT_STORE_DIR);
    let git_size = if git_dir.is_dir() {
        readable_bytes(dir_size(&git_dir))
    } else {
        "未生成".to_string()
    };
    let crash_size = std::fs::metadata(apilogue_storage::crash_log_path(&app.data_dir))
        .map(|meta| readable_bytes(meta.len()))
        .unwrap_or_else(|_| "无".to_string());
    card(t)
        .child(card_head(
            t,
            Ic::Folder,
            "文件与目录",
            "本机数据",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .gap(px(9.))
                .child(files_row(t, "state.json", readable_bytes(state_size)))
                .child(files_row(
                    t,
                    "draft.json",
                    if draft_size > 0 {
                        format!("{}（存在未保存草稿）", readable_bytes(draft_size))
                    } else {
                        "无".to_string()
                    },
                ))
                .child(files_row(t, "layout.json", readable_bytes(layout_size)))
                .child(files_row(
                    t,
                    "Git 镜像",
                    if app.git_friendly_store {
                        format!("git/ · {git_size}")
                    } else {
                        format!("未启用（git/ {git_size}）")
                    },
                ))
                .child(files_row(t, "崩溃日志", crash_size))
                .child(div().w_full().h(px(1.)).bg(t.line))
                .child(paragraph(
                    "清理策略只裁剪 state.json 中对应列表与当前会话日志；草稿 / 布局 / Git 镜像 / 崩溃日志文件不会自动删除，可在导入页或系统文件管理器中处理。",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn note_row(t: &Tokens, title: &'static str, body: &'static str) -> AnyElement {
    row()
        .items_start()
        .gap(px(8.))
        .child(icon(Ic::Info, t.text_faint, 12.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(title, 11.5, t.text_2))
                .child(paragraph(body, 10.5, t.text_muted)),
        )
        .into_any_element()
}

fn notes_card(t: &Tokens) -> AnyElement {
    card(t)
        .child(card_head(t, Ic::Info, "清理规则", "DATA-12"))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .gap(px(10.))
                .child(note_row(
                    t,
                    "自动裁剪",
                    "每次保存 state.json 时都会按条数上限与保留天数裁剪；历史 / 快照按最新在前保留，删除超期记录。",
                ))
                .child(note_row(
                    t,
                    "旧数据保护",
                    "旧版本遗留的历史 / 快照没有毫秒时间戳（值为 0），不会按天数删除，只受最大条数约束。",
                ))
                .child(note_row(
                    t,
                    "手动清空",
                    "清空历史 / 快照 / 回收站 / Cookie 会先弹出确认弹窗，确认后立即写入磁盘且不可撤销。",
                ))
                .child(note_row(
                    t,
                    "备份建议",
                    "定期导出 .apilogue 配置数据包（可剔除凭据）或开启关于页的 Git 友好存储镜像，便于版本管理与恢复。",
                )),
        )
        .into_any_element()
}
