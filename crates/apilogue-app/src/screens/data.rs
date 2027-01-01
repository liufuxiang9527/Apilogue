//! 数据与备份设置（DATA-12）：存储用量、清理策略、按时间/条数清理与手动清空。

use crate::app::{
    auto_backup_directory, format_backup_stamp, list_backup_files, ApilogueApp, MainScreen,
    MasterPasswordMode, SettingsTab, View,
};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use crate::scale::px;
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
                                .child(data_dir_card(app, &t, cx))
                                .child(instance_lock_card(app, &t, cx))
                                .child(security_card(app, &t, cx))
                                .child(policy_card(app, &t, cx))
                                .child(history_redact_card(app, &t, cx))
                                .child(auto_backup_card(app, &t, cx))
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
                        .child(files_card(app, &t, cx))
                        .child(notes_card(&t)),
                ),
        );

    settings_page(&t, SettingsTab::Data, main.into_any_element(), cx)
}

fn security_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let enabled = app.security.master_password_enabled;
    let status = if enabled {
        format!(
            "已启用 · PBKDF2 {} 次迭代",
            app.security.master_password_iterations
        )
    } else {
        "未启用".to_string()
    };
    let mut body = col()
        .px(px(16.))
        .pt(px(10.))
        .pb(px(14.))
        .gap(px(10.))
        .child(
            row()
                .items_start()
                .gap(px(8.))
                .child(div().mt(px(2.)).child(icon(Ic::Shield, t.text_muted, 13.)))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "启用后启动 Apilogue 需要输入主密码解锁，并可在本卡片随时「立即锁定」。主密码只保存随机盐与 PBKDF2-HMAC-SHA256 校验值（100,000 次迭代），不以明文落盘；凭据本身继续由系统凭据保护加密（Windows DPAPI / 其他平台 AES-256-GCM）。",
                        10.5,
                        t.text_muted,
                    )),
                ),
        );
    if enabled {
        body = body.child(
            row()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Soft, Some(Ic::Lock), "立即锁定", 30., true)
                        .id("security-lock-now")
                        .on_click(cx.listener(|this, _, window, cx| this.lock_app(window, cx))),
                )
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Pencil),
                        "修改主密码…",
                        30.,
                        true,
                    )
                    .id("security-change-password")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_master_password_modal(
                            MasterPasswordMode::Change,
                            window,
                            cx,
                        )
                    })),
                )
                .child(
                    button(
                        &t,
                        BtnKind::DangerSoft,
                        Some(Ic::Trash),
                        "关闭主密码…",
                        30.,
                        true,
                    )
                    .id("security-disable-password")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_master_password_modal(
                            MasterPasswordMode::Disable,
                            window,
                            cx,
                        )
                    })),
                ),
        );
    } else {
        body = body.child(
            row().child(
                button(&t, BtnKind::Primary, Some(Ic::Lock), "设置主密码…", 30., true)
                    .id("security-set-password")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_master_password_modal(
                            MasterPasswordMode::Enable,
                            window,
                            cx,
                        )
                    })),
            ),
        );
    }
    body = body.child(normal(
        "主密码为应用级锁定；配置仅保存在本机 state.json，不随数据包 / WebDAV / Git 镜像同步。",
        10.,
        t.text_faint,
    ));
    card(&t)
        .flex_none()
        .child(card_head(&t, Ic::Lock, "主密码保护", status))
        .child(body)
        .into_any_element()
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
        .font_family(mono_family())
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
                                        .font_family(mono_family())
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

fn data_dir_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let mode = app.data_dir_mode;
    let env_override = std::env::var("APILOGUE_DATA_DIR")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let portable_marker = apilogue_storage::current_exe_dir()
        .map(|dir| apilogue_storage::portable_marker_path(&dir));
    let portable_data = apilogue_storage::current_exe_dir()
        .map(|dir| apilogue_storage::portable_data_dir(&dir));
    let portable_active = mode == apilogue_storage::DataDirMode::Portable;

    let mode_pill = pill(
        t,
        match mode {
            apilogue_storage::DataDirMode::Default => Tone::Neutral,
            apilogue_storage::DataDirMode::EnvOverride => Tone::Warn,
            apilogue_storage::DataDirMode::Portable => Tone::Ok,
            apilogue_storage::DataDirMode::Custom => Tone::Ok,
        },
        Some(Ic::Folder),
        mode.label(),
    );

    let mut body = col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(16.))
        .gap(px(10.))
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(mode_pill)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(mode.description(), 11., t.text_muted)),
                ),
        )
        .child(
            col()
                .gap(px(4.))
                .child(normal("当前生效数据目录", 10.5, t.text_faint))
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
                                .font_family(mono_family())
                                .line_height(relative(1.45)),
                        ),
                ),
        );

    if let Some(env_dir) = &env_override {
        if app.data_dir.display().to_string() != *env_dir {
            body = body.child(
                row()
                    .items_start()
                    .gap(px(7.))
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(t.warn_soft)
                    .child(icon(Ic::Alert, t.warn_text, 12.))
                    .child(
                        div().flex_1().min_w(px(0.)).child(paragraph(
                            format!(
                                "环境变量 APILOGUE_DATA_DIR 当前已设置为 {}，优先级最高：本次运行已临时切换到上方目录，但重启后会重新使用环境变量指定的目录。",
                                env_dir
                            ),
                            10.5,
                            t.warn_text,
                        )),
                    ),
            );
        }
    }

    if let Some(marker) = &portable_marker {
        body = body.child(normal(
            format!(
                "便携模式标记：{} · 数据目录：{}",
                marker.display(),
                portable_data
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default()
            ),
            10.,
            t.text_faint,
        ));
    }

    if let Some((ok, msg)) = &app.data_dir_feedback {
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

    body = body
        .child(
            row()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    button(
                        t,
                        BtnKind::Secondary,
                        Some(Ic::Folder),
                        "更改数据目录…",
                        30.,
                        true,
                    )
                    .id("data-change-dir")
                    .on_click(cx.listener(|this, _, window, cx| this.pick_data_directory(window, cx))),
                )
                .child(
                    button(t, BtnKind::Secondary, Some(Ic::Refresh), "恢复默认目录", 30., true)
                        .id("data-reset-dir")
                        .on_click(cx.listener(|this, _, _, cx| this.reset_data_directory(cx))),
                )
                .child(
                    button(
                        t,
                        if portable_active {
                            BtnKind::Soft
                        } else {
                            BtnKind::Secondary
                        },
                        Some(Ic::Cloud),
                        if portable_active {
                            "退出便携模式"
                        } else {
                            "启用便携模式"
                        },
                        30.,
                        true,
                    )
                    .id("data-portable-toggle")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_portable_mode(cx))),
                ),
        )
        .child(paragraph(
            "支持含空格与中文路径。切换数据目录会把当前目录中的 state.json、layout.json、草稿、backups/ 与 git/ 镜像复制到新目录（原目录保留作为备份）；直接复制整个数据目录到另一台电脑即可完成迁移。便携模式在可执行文件同目录创建 apilogue.portable，数据写入程序旁边的 data/，随程序整体拷贝。",
            10.5,
            t.text_faint,
        ));

    card(t)
        .child(card_head(
            t,
            Ic::Folder,
            "数据目录与便携模式",
            "DATA-10 · 本机设置",
        ))
        .child(body)
        .into_any_element()
}

fn instance_lock_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let writable = app.instance_lock.is_some();
    let lock_path = apilogue_storage::state_path(&app.data_dir)
        .parent()
        .map(|dir| dir.join(apilogue_storage::INSTANCE_LOCK_FILE))
        .unwrap_or_else(|| app.data_dir.join(apilogue_storage::INSTANCE_LOCK_FILE));
    let status_pill = if writable {
        pill(t, Tone::Ok, Some(Ic::Lock), "已持有写锁")
    } else {
        pill(t, Tone::Warn, Some(Ic::Alert), "只读模式（未获得写锁）")
    };
    let detail = if writable {
        let info = app.instance_lock.as_ref().map(|lock| lock.info());
        match info {
            Some(info) => format!(
                "本进程 PID {} · 获取时间 {} UTC · 写锁文件 {}",
                info.pid,
                format_backup_stamp(info.acquired_at_ms),
                lock_path.display()
            ),
            None => format!("本进程 PID {} · 写锁文件 {}", std::process::id(), lock_path.display()),
        }
    } else if let Some(holder) = &app.instance_lock_holder {
        let since = if holder.acquired_at_ms > 0 {
            format!(" · 获取时间 {} UTC", format_backup_stamp(holder.acquired_at_ms))
        } else {
            String::new()
        };
        format!(
            "占用实例 PID {}{since} · 写锁文件 {}",
            holder.pid,
            lock_path.display()
        )
    } else if let Some(err) = &app.instance_lock_error {
        format!("{} · 写锁文件 {}", err, lock_path.display())
    } else {
        format!("写锁文件 {}", lock_path.display())
    };

    let mut body = col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(16.))
        .gap(px(10.))
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(status_pill)
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        if writable {
                            "当前实例持有 <data_dir>/instance.lock 独占写锁，可正常保存 state.json、草稿、布局、备份与 Git 镜像。"
                        } else {
                            "另一个 Apilogue 实例正在使用同一数据目录：当前实例以只读模式运行，不会写入 state.json / 草稿 / 布局 / 备份 / Git 镜像，也不会覆盖对方数据。"
                        },
                        11.,
                        if writable { t.text_muted } else { t.warn_text },
                    )),
                ),
        )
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
                    paragraph(detail, 10.5, t.text_2)
                        .font_family(mono_family())
                        .line_height(relative(1.45)),
                ),
        );

    if let Some((ok, msg)) = &app.lock_feedback {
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

    body = body
        .child(
            row()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    button(
                        t,
                        if writable {
                            BtnKind::Secondary
                        } else {
                            BtnKind::Primary
                        },
                        Some(Ic::Refresh),
                        "重试获取写锁",
                        30.,
                        true,
                    )
                    .id("data-lock-retry")
                    .on_click(cx.listener(|this, _, _, cx| this.retry_instance_lock(cx))),
                )
                .child(normal(
                    if writable {
                        "写锁随进程退出自动释放；同一数据目录同时只允许一个实例写入。"
                    } else {
                        "关闭占用该数据目录的实例后点击「重试获取写锁」，即可恢复写入并保存当前内存中的修改。"
                    },
                    10.5,
                    t.text_faint,
                )),
        )
        .child(paragraph(
            "互斥规则：实例写锁防止多进程同时写同一数据目录；同一实例内的同步写入与本地编辑在 UI 线程串行落盘，WebDAV 下载应用远端前会先把未保存编辑保留为草稿 / 冲突副本，避免覆盖本地修改。",
            10.5,
            t.text_faint,
        ));

    card(t)
        .child(card_head(
            t,
            Ic::Lock,
            "单实例与写锁",
            "DATA-11 · instance.lock",
        ))
        .child(body)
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

fn history_redact_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let enabled = app.history_redact_sensitive;
    let toggle = row()
        .id("data-history-redact-toggle")
        .items_start()
        .gap(px(10.))
        .p(px(11.))
        .rounded(px(9.))
        .bg(if enabled { t.accent_soft } else { t.panel_2 })
        .border_1()
        .border_color(if enabled { t.accent_line } else { t.line })
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_history_redact_sensitive(cx)))
        .child(checkbox_box(enabled, t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(semibold(
                    if enabled {
                        "不记录含敏感头的请求体（已开启）"
                    } else {
                        "不记录含敏感头的请求体（已关闭）"
                    },
                    12.,
                    if enabled { t.accent_text } else { t.text },
                ))
                .child(paragraph(
                    "开启后，当请求包含敏感请求头（Authorization、Proxy-Authorization、Cookie、X-Api-Key，或名称含 token / secret / api-key / password 等）时，写入历史的请求快照不保存 raw 请求体、form-data 字段与 binary 文件路径，避免本地历史泄露请求体；请求头仍按原样保存在快照中（列表展示由 SEC-11 脱敏）。关闭后恢复记录完整请求体。仅影响之后新增的历史记录，已有历史不会被改写。",
                    10.5,
                    t.text_muted,
                )),
        )
        .child(icon(
            if enabled { Ic::Lock } else { Ic::Shield },
            if enabled { t.accent_text } else { t.text_faint },
            14.,
        ));

    card(t)
        .child(card_head(
            t,
            Ic::Shield,
            "历史记录与隐私",
            format!("SEC-08 · 现有历史 {} 条", app.history.len()),
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(16.))
                .gap(px(8.))
                .child(toggle)
                .child(normal(
                    "存储在 state.json 的 history[].request 中；设置随 state.json 保存在本机，不写入 .apilogue 数据包 / WebDAV 快照。",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn auto_backup_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let enabled = app.auto_backup.enabled;
    let backup_dir = auto_backup_directory(&app.data_dir);
    let files = list_backup_files(&backup_dir);

    let enabled_toggle = row()
        .id("data-auto-backup-toggle")
        .items_start()
        .gap(px(10.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(if enabled { t.accent_soft } else { t.panel_2 })
        .border_1()
        .border_color(if enabled { t.accent_line } else { t.line })
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_auto_backup_enabled(cx)))
        .child(checkbox_box(enabled, t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(
                    if enabled {
                        "已启用自动备份（.apilogue 配置快照）"
                    } else {
                        "启用自动备份（.apilogue 配置快照）"
                    },
                    12.,
                    if enabled { t.accent_text } else { t.text },
                ))
                .child(paragraph(
                    format!(
                        "开启后每次调用保存（{}、发送请求、修改环境 / 设置等）都会检查间隔，距上次备份超过间隔时在 <data_dir>/backups/ 生成一份带 UTC 时间戳的 .apilogue 备份，并自动删除超出保留数量的最旧文件。",
                        app.shortcut_display(crate::shortcuts::ShortcutAction::SaveRequest)
                    ),
                    10.5,
                    t.text_muted,
                )),
        )
        .child(icon(
            if enabled { Ic::Cloud } else { Ic::Download },
            if enabled { t.accent_text } else { t.text_faint },
            14.,
        ));

    let include_history = app.auto_backup.include_history;
    let include_credentials = app.auto_backup.include_credentials;
    let history_toggle = row()
        .id("data-auto-backup-history")
        .flex_1()
        .min_w(px(0.))
        .items_start()
        .gap(px(8.))
        .p(px(9.))
        .rounded(px(9.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_auto_backup_history(cx)))
        .child(checkbox_box(include_history, t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold("包含历史记录", 11.5, t.text))
                .child(paragraph(
                    "默认包含最多 50 条请求历史（受清理策略裁剪）；关闭后备份只含集合 / 环境 / 全局变量与设置。",
                    10.,
                    t.text_muted,
                )),
        );
    let credentials_toggle = row()
        .id("data-auto-backup-credentials")
        .flex_1()
        .min_w(px(0.))
        .items_start()
        .gap(px(8.))
        .p(px(9.))
        .rounded(px(9.))
        .bg(if include_credentials {
            t.danger_soft
        } else {
            t.panel_2
        })
        .border_1()
        .border_color(if include_credentials {
            t.danger_text
        } else {
            t.line
        })
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_auto_backup_credentials(cx)))
        .child(checkbox_box(include_credentials, t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(
                    "包含凭据（明文）",
                    11.5,
                    if include_credentials {
                        t.danger_text
                    } else {
                        t.text
                    },
                ))
                .child(paragraph(
                    "默认剔除 Auth Token / 密码 / API Key 字面量与 Secret 变量值（模板保留）；开启后备份文件包含明文凭据，请妥善保管 backups/ 目录。",
                    10.,
                    if include_credentials {
                        t.danger_text
                    } else {
                        t.text_muted
                    },
                )),
        );

    let last_text = if app.auto_backup.last_backup_ms > 0 {
        format!(
            "最近备份：{} UTC",
            format_backup_stamp(app.auto_backup.last_backup_ms)
        )
    } else {
        "最近备份：尚未备份".to_string()
    };
    let mut recent = col().gap(px(3.));
    if files.is_empty() {
        recent = recent.child(normal("backups/ 目录暂无备份文件", 10.5, t.text_faint));
    } else {
        for path in files.iter().rev().take(3) {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
            recent = recent.child(
                row()
                    .justify_between()
                    .gap(px(8.))
                    .child(mono(name, 10., t.text_2, FontWeight::MEDIUM))
                    .child(normal(readable_bytes(size), 10., t.text_faint)),
            );
        }
    }

    let mut body = col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(16.))
        .gap(px(10.))
        .child(enabled_toggle)
        .child(
            row()
                .items_start()
                .gap(px(12.))
                .child(policy_field(
                    t,
                    "备份间隔（分钟，1–1440）",
                    "默认 30 分钟；保存时距上次备份不足间隔则跳过。",
                    &app.auto_backup_interval_input,
                ))
                .child(policy_field(
                    t,
                    "最多保留备份文件（1–100）",
                    "默认 10 个；超出后自动删除最旧的备份。",
                    &app.auto_backup_max_files_input,
                )),
        )
        .child(row().items_start().gap(px(10.)).child(history_toggle).child(credentials_toggle))
        .child(
            col()
                .gap(px(4.))
                .child(normal("备份目录", 10.5, t.text_faint))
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
                            paragraph(backup_dir.display().to_string(), 10.5, t.text_2)
                                .font_family(mono_family())
                                .line_height(relative(1.45)),
                        ),
                )
                .child(
                    row()
                        .justify_between()
                        .gap(px(8.))
                        .child(normal(last_text, 10.5, t.text_muted))
                        .child(normal(
                            format!("当前 {} 个备份文件", files.len()),
                            10.5,
                            t.text_faint,
                        )),
                )
                .child(recent),
        );
    if let Some((ok, msg)) = &app.auto_backup_feedback {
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
                button(t, BtnKind::Secondary, Some(Ic::Download), "立即备份", 30., true)
                    .id("data-backup-now")
                    .on_click(cx.listener(|this, _, _, cx| this.backup_now(cx))),
            )
            .child(normal(
                "「立即备份」不受启用开关与间隔限制；自动备份使用当前勾选内容与保留数量。",
                10.5,
                t.text_faint,
            )),
    );

    card(t)
        .child(card_head(
            t,
            Ic::Cloud,
            "自动备份（配置数据包快照）",
            "DATA-05 · backups/ 本地目录",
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
                .child(paragraph(value, 10.5, t.text_2).font_family(mono_family())),
        )
        .into_any_element()
}

fn files_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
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
    let backup_dir = auto_backup_directory(&app.data_dir);
    let backup_count = list_backup_files(&backup_dir).len();
    let backup_size = readable_bytes(dir_size(&backup_dir));
    card(t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(12.))
                .gap(px(8.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Folder, t.text_muted, 14.))
                        .child(bold("文件与目录", 12.5, t.text)),
                )
                .child(
                    row()
                        .id("data-copy-structure")
                        .h(px(24.))
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(6.))
                        .bg(t.panel_2)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(move |s| s.border_color(t.accent_line))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.copy_data_directory_structure(cx)
                        }))
                        .child(icon(Ic::Copy, t.text_faint, 11.))
                        .child(normal("复制结构说明", 10.5, t.text_muted)),
                ),
        )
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
                .child(files_row(
                    t,
                    "自动备份",
                    if backup_count > 0 {
                        format!("backups/ · {backup_count} 个文件 · {backup_size}")
                    } else {
                        "backups/ · 无备份".to_string()
                    },
                ))
                .child(div().w_full().h(px(1.)).bg(t.line))
                .child(paragraph(
                    "清理策略仅裁剪 state.json 列表与会话日志，其他文件不自动删除；结构与迁移见 docs/DATA_DIRECTORY.md。",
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
