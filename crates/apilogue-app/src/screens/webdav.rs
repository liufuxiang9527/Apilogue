//! 03 · WebDAV 同步设置（真实连接测试 / 上传 / 下载 / 双向同步）

use crate::app::{
    format_backup_stamp, ApilogueApp, MergeWizardChoice, SettingsTab, SyncDirection,
    SyncLogLevel, SyncScopeItem, SyncStatus,
};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_sync::ConflictPolicy;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let main = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(16.))
        .px(px(24.))
        .pb(px(14.))
        .child(page_head(
            &t,
            "WebDAV 同步",
            "按勾选范围将集合、环境、全局变量等同步到自托管 WebDAV 服务器（默认强制 HTTPS，可导入自签 CA）",
            Some(status_pill(&t, app)),
        ))
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .items_start()
                .gap(px(14.))
                .child(
                    col()
                        .id("webdav-main-scroll")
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
                                .child(connection_card(app, &t, cx))
                                .child(e2e_card(app, &t, cx))
                                .child(scope_card(app, &t, cx))
                                .child(auto_sync_card(app, &t, cx))
                                .child(layout_card(&t))
                                .child(same_format_tip(&t))
                                .child(remote_snapshots_card(app, &t, cx))
                                .child(audit_card(app, &t, cx)),
                        ),
                )
                .child(
                    col()
                        .flex_none()
                        .w(px(382.))
                        .min_w(px(382.))
                        .max_w(px(382.))
                        .h_full()
                        .gap(px(12.))
                        .child(status_card(app, &t, cx))
                        .child(caps_card(app, &t))
                        .child(log_card(app, &t, cx)),
                ),
        );

    settings_page(&t, SettingsTab::WebDav, main.into_any_element(), cx)
}

fn status_pill(t: &Tokens, app: &ApilogueApp) -> AnyElement {
    let (tone, ic, text) = match &app.sync_status {
        SyncStatus::Idle => (Tone::Neutral, Ic::Cloud, "尚未同步".to_string()),
        SyncStatus::Busy(msg) => (Tone::Neutral, Ic::Refresh, msg.clone()),
        SyncStatus::Ok(msg) => (Tone::Ok, Ic::Check, msg.clone()),
        SyncStatus::Error(_) => (Tone::Danger, Ic::Alert, "同步失败".to_string()),
    };
    pill(t, tone, Some(ic), text).into_any_element()
}

fn card_head(t: &Tokens, ic: Ic, title: &'static str, right: impl Into<SharedString>) -> AnyElement {
    row()
        .justify_between()
        .px(px(16.))
        .pt(px(13.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(ic, t.text_muted, 14.))
                .child(bold(title, 12.5, t.text)),
        )
        .child(normal(right, 11., t.text_faint))
        .into_any_element()
}

fn wd_input(
    entity: &Entity<gpui_kit::component::input::InputState>,
    t: &Tokens,
    mono_font: bool,
) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(32.))
        .w_full()
        .text_size(px(11.5))
        .text_color(t.text);
    let input = if mono_font {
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

fn connection_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let status_row = {
        let (bg, border, fg, icon_ic, text) = match &app.sync_status {
            SyncStatus::Idle => (
                t.bg_2,
                t.line,
                t.text_muted,
                Ic::Info,
                "填写服务器与凭据后点击「测试连接」".to_string(),
            ),
            SyncStatus::Busy(msg) => (t.bg_2, t.line, t.text_2, Ic::Refresh, msg.clone()),
            SyncStatus::Ok(msg) => (t.ok_soft, t.accent_line, t.ok_text, Ic::Check, msg.clone()),
            SyncStatus::Error(msg) => (
                t.danger_soft,
                alpha_hex(0xf87171, 0.28),
                t.danger_text,
                Ic::Alert,
                msg.clone(),
            ),
        };
        row()
            .mt(px(2.))
            .px(px(10.))
            .py(px(9.))
            .gap(px(8.))
            .rounded(px(9.))
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(icon(icon_ic, fg, 15.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(text, 11.5, fg)),
            )
            .child(
                button(t, BtnKind::Secondary, Some(Ic::Refresh), "测试连接", 26., true)
                    .id("webdav-test")
                    .on_click(cx.listener(|this, _, window, cx| this.webdav_test(window, cx))),
            )
    };

    let allowed = app.webdav_allow_insecure;
    let insecure_toggle = row()
        .id("webdav-allow-insecure")
        .h(px(34.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(if allowed { t.danger_soft } else { t.input })
        .border_1()
        .border_color(if allowed { t.danger_text } else { t.line })
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_webdav_allow_insecure(cx)))
        .child(checkbox_box(allowed, t))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(normal(
                    if allowed {
                        "已允许非 HTTPS（不推荐）"
                    } else {
                        "强制 HTTPS · 证书校验开启"
                    },
                    11.,
                    if allowed { t.danger_text } else { t.text_2 },
                )),
        )
        .child(icon(
            if allowed { Ic::Alert } else { Ic::Shield },
            if allowed { t.danger_text } else { t.accent_text },
            13.,
        ));

    card(t)
        .child(card_head(
            t,
            Ic::Cloud,
            "连接配置",
            "配置仅保存在本地 state.json",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(10.))
                .gap(px(10.))
                .child(
                    row()
                        .gap(px(12.))
                        .child(field(
                            t,
                            "服务器地址",
                            wd_input(&app.webdav_url_input, t, true),
                        ))
                        .child(field(
                            t,
                            "远程目录",
                            wd_input(&app.webdav_dir_input, t, true),
                        )),
                )
                .child(
                    row()
                        .gap(px(12.))
                        .child(field(
                            t,
                            "用户名",
                            wd_input(&app.webdav_user_input, t, false),
                        ))
                        .child(field(
                            t,
                            "密码 / 应用专用密码",
                            wd_input(&app.webdav_pass_input, t, false),
                        )),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(field(
                            t,
                            "自签 CA 证书（PEM，可选）",
                            row()
                                .gap(px(6.))
                                .child(
                                    col()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(wd_input(&app.webdav_ca_input, t, true)),
                                )
                                .child(
                                    button(
                                        t,
                                        BtnKind::Secondary,
                                        Some(Ic::Folder),
                                        "选择文件…",
                                        34.,
                                        true,
                                    )
                                    .id("webdav-ca-pick")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_webdav_ca_file(window, cx)
                                    })),
                                ),
                        ))
                        .child(field(t, "HTTPS 安全传输", div().child(insecure_toggle))),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(6.))
                        .child(icon(Ic::Lock, t.text_faint, 11.))
                        .child(normal(
                            "密码与请求/环境凭据在保存时使用系统凭据保护加密写入本地，不以明文落盘（导出配置时自动剔除）。",
                            10.5,
                            t.text_faint,
                        )),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(6.))
                        .child(icon(Ic::Shield, t.text_faint, 11.))
                        .child(
                            div().flex_1().min_w(px(0.)).child(paragraph(
                                "默认强制 HTTPS 并校验服务器证书；自签或内网证书可通过上方 PEM 根证书导入。仅当服务器不支持 HTTPS 时才勾选「允许非 HTTPS」，此时密码与同步数据会明文传输。",
                                10.5,
                                t.text_faint,
                            )),
                        ),
                )
                .child(status_row),
        )
        .into_any_element()
}

/// DAV-17: opt-in end-to-end encryption for WebDAV sync payloads.
fn e2e_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let enabled = app.webdav_e2e_enabled;
    let toggle = row()
        .id("webdav-e2e-toggle")
        .h(px(38.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(if enabled { t.accent_soft } else { t.input })
        .border_1()
        .border_color(if enabled { t.accent_line } else { t.line })
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_webdav_e2e(cx)))
        .child(checkbox_box(enabled, &t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(1.))
                .child(normal(
                    if enabled {
                        "已启用端到端加密"
                    } else {
                        "启用端到端加密（推荐跨设备同步时开启）"
                    },
                    11.,
                    if enabled { t.accent_text } else { t.text_2 },
                ))
                .child(normal(
                    "同步前使用同步口令派生密钥（PBKDF2-HMAC-SHA256）并以 AES-256-GCM 加密整份快照，远端只保存密文文件与最小清单；多设备需填写相同口令。",
                    10.5,
                    t.text_faint,
                )),
        )
        .child(icon(
            Ic::Lock,
            if enabled { t.accent_text } else { t.text_faint },
            14.,
        ));

    card(&t)
        .child(card_head(&t, Ic::Lock, "端到端加密", "DAV-17 · 可选 · 口令不落远端"))
        .child(
            col()
                .px(px(16.))
                .pt(px(10.))
                .gap(px(10.))
                .child(toggle)
                .child(field(
                    &t,
                    "同步口令（端到端加密）",
                    wd_input(&app.webdav_e2e_password_input, &t, false),
                ))
                .child(
                    row()
                        .items_start()
                        .gap(px(6.))
                        .child(icon(Ic::Info, t.text_faint, 11.))
                        .child(
                            div().flex_1().min_w(px(0.)).child(paragraph(
                                "口令仅在本机 state.json 中以系统凭据加密保存，不会上传到远端；启用前若远端已有明文数据，请先清空远端目录（应用不会自动删除旧明文文件）。端到端加密模式下不提供明文远端版本快照。",
                                10.5,
                                t.text_faint,
                            )),
                        ),
                ),
        )
        .into_any_element()
}

fn check_on(t: &Tokens) -> Div {
    div()
        .flex_none()
        .size(px(15.))
        .rounded(px(4.))
        .bg(t.accent)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(Ic::Check, t.on_accent, 10.))
}

fn check_off(t: &Tokens) -> Div {
    div()
        .flex_none()
        .size(px(15.))
        .rounded(px(4.))
        .bg(t.input)
        .border_1()
        .border_color(t.line_3)
}

fn dir_chip(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    current: SyncDirection,
    dir: SyncDirection,
    id: &'static str,
    label: &'static str,
    with_icon: bool,
) -> AnyElement {
    let active = current == dir;
    let base = row()
        .flex_1()
        .h_full()
        .justify_center()
        .gap(px(5.))
        .rounded(px(6.))
        .cursor_pointer();
    let el = if active {
        let el = base.bg(t.panel_3);
        let el = if with_icon {
            el.child(icon(Ic::Refresh, t.text, 11.))
        } else {
            el
        };
        el.child(semibold(label, 11.5, t.text))
    } else {
        base.child(normal(label, 11.5, t.text_muted))
    };
    el.id(id)
        .on_click(cx.listener(move |this, _, _, cx| this.set_sync_direction(dir, cx)))
        .into_any_element()
}

fn scope_chip(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    item: SyncScopeItem,
    id: &'static str,
    label: &'static str,
    count: String,
    active: bool,
    hint: Option<&'static str>,
) -> AnyElement {
    let base = row()
        .flex_none()
        .h(px(30.))
        .px(px(10.))
        .gap(px(7.))
        .rounded(px(8.))
        .cursor_pointer();
    let el = if active {
        base.bg(t.accent_soft)
            .border_1()
            .border_color(t.accent_line)
            .child(check_on(t))
            .child(normal(label, 12., t.text))
            .child(mono(count, 10., t.accent_text, FontWeight::MEDIUM))
    } else {
        let mut el = base
            .bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(check_off(t))
            .child(normal(label, 12., t.text_muted));
        if !count.is_empty() {
            el = el.child(txt(count, 10., t.text_faint, FontWeight::MEDIUM));
        }
        if let Some(hint) = hint {
            el = el.child(txt(hint, 10., t.text_faint, FontWeight::MEDIUM));
        }
        el
    };
    el.id(id)
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_sync_scope_item(item, cx)))
        .into_any_element()
}

fn policy_chip(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    current: ConflictPolicy,
    policy: ConflictPolicy,
) -> AnyElement {
    let active = current == policy;
    let base = row()
        .flex_none()
        .h(px(26.))
        .px(px(8.))
        .rounded(px(6.))
        .cursor_pointer();
    let el = if active {
        base.bg(t.accent_soft)
            .border_1()
            .border_color(t.accent_line)
            .child(semibold(policy.label(), 10.5, t.text))
    } else {
        base.bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(normal(policy.label(), 10.5, t.text_muted))
    };
    el.id(SharedString::from(format!("conflict-policy-{}", policy.id())))
        .on_click(cx.listener(move |this, _, _, cx| this.set_conflict_policy(policy, cx)))
        .into_any_element()
}

fn scope_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let globals_enabled = if app.viewing_global {
        app.env_rows.iter().filter(|r| r.enabled).count()
    } else {
        app.globals.iter().filter(|g| g.enabled).count()
    };
    let direction = app.sync_direction;
    let scope = app.current_sync_scope();
    card(t)
        .child(card_head(
            t,
            Ic::Layers,
            "同步范围与策略",
            format!("当前范围：{}", scope.label()),
        ))
        .child(
            row()
                .flex_wrap()
                .gap(px(8.))
                .px(px(16.))
                .pt(px(10.))
                .child(scope_chip(
                    t,
                    cx,
                    SyncScopeItem::Collections,
                    "sync-scope-collections",
                    "集合",
                    app.collections.len().to_string(),
                    app.sync_scope_collections,
                    None,
                ))
                .child(scope_chip(
                    t,
                    cx,
                    SyncScopeItem::Environments,
                    "sync-scope-environments",
                    "环境",
                    app.environments.len().to_string(),
                    app.sync_scope_environments,
                    None,
                ))
                .child(scope_chip(
                    t,
                    cx,
                    SyncScopeItem::Globals,
                    "sync-scope-globals",
                    "全局变量",
                    globals_enabled.to_string(),
                    app.sync_scope_globals,
                    None,
                ))
                .child(scope_chip(
                    t,
                    cx,
                    SyncScopeItem::Settings,
                    "sync-scope-settings",
                    "工作区设置",
                    if app.sync_scope_settings {
                        "已开启".to_string()
                    } else {
                        String::new()
                    },
                    app.sync_scope_settings,
                    Some("默认不同步"),
                ))
                .child(scope_chip(
                    t,
                    cx,
                    SyncScopeItem::History,
                    "sync-scope-history",
                    "历史记录",
                    if app.sync_scope_history {
                        format!("{} 条", app.history.len())
                    } else {
                        String::new()
                    },
                    app.sync_scope_history,
                    Some("默认不同步"),
                )),
        )
        .child(
            row()
                .items_start()
                .gap(px(12.))
                .px(px(16.))
                .pt(px(10.))
                .child(
                    col()
                        .flex_1()
                        .gap(px(5.))
                        .child(normal("同步方向", 11., t.text_muted))
                        .child(
                            row()
                                .h(px(34.))
                                .p(px(3.))
                                .gap(px(2.))
                                .rounded(px(8.))
                                .bg(t.input)
                                .border_1()
                                .border_color(t.line)
                                .child(dir_chip(
                                    t,
                                    cx,
                                    direction,
                                    SyncDirection::Both,
                                    "sync-dir-both",
                                    "双向同步",
                                    true,
                                ))
                                .child(dir_chip(
                                    t,
                                    cx,
                                    direction,
                                    SyncDirection::Upload,
                                    "sync-dir-upload",
                                    "仅上传",
                                    false,
                                ))
                                .child(dir_chip(
                                    t,
                                    cx,
                                    direction,
                                    SyncDirection::Download,
                                    "sync-dir-download",
                                    "仅下载",
                                    false,
                                )),
                        ),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(5.))
                        .child(normal("冲突时（双向同步内容不同）", 11., t.text_muted))
                        .child(
                            row()
                                .flex_wrap()
                                .gap(px(5.))
                                .child(policy_chip(
                                    t,
                                    cx,
                                    app.conflict_policy,
                                    ConflictPolicy::KeepNewer,
                                ))
                                .child(policy_chip(
                                    t,
                                    cx,
                                    app.conflict_policy,
                                    ConflictPolicy::LocalPriority,
                                ))
                                .child(policy_chip(
                                    t,
                                    cx,
                                    app.conflict_policy,
                                    ConflictPolicy::RemotePriority,
                                ))
                                .child(policy_chip(
                                    t,
                                    cx,
                                    app.conflict_policy,
                                    ConflictPolicy::KeepBoth,
                                )),
                        )
                        .child(paragraph(
                            app.conflict_policy.description(),
                            10.,
                            t.text_faint,
                        )),
                ),
        )
        .child(
            row()
                .items_start()
                .gap(px(7.))
                .mx(px(16.))
                .mt(px(10.))
                .px(px(10.))
                .py(px(9.))
                .rounded(px(8.))
                .bg(t.bg_2)
                .border_1()
                .border_color(t.line)
                .child(icon(Ic::Shield, t.text_faint, 13.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "只同步勾选的模块（默认：集合 / 环境 / 全局变量；工作区设置与历史记录默认不同步）。上传时未勾选模块保留远端原值；下载时未勾选模块保留本地内容，远端缺失的模块不会清空本地；至少需勾选一项。双向同步先比较 SHA-256 内容哈希：一致则跳过；内容不同时按「冲突时」策略处理——保留较新版本按 state.json 修改时间与远端 updated_at 比较；本地优先始终上传；远端优先始终下载；保留双方副本不改动本地也不上传，把远端快照另存到数据目录 sync-conflict-*.json。首次双向同步遇到本地与远端均有数据且存在差异时会弹出合并策略向导。WebDAV 配置、主题与缓存始终不同步。",
                        11.,
                        t.text_muted,
                    )),
                ),
        )
        .child(
            row().justify_end().px(px(16.)).pt(px(8.)).child(
                button(
                    t,
                    BtnKind::Ghost,
                    Some(Ic::Refresh),
                    "重新运行首次同步向导",
                    26.,
                    true,
                )
                .id("sync-wizard-reset")
                .on_click(cx.listener(|this, _, _, cx| this.reset_initial_sync_wizard(cx))),
            ),
        )
        .into_any_element()
}

/// DAV-10 自动同步：开关、启动时同步、定时间隔、暂停与当前调度状态。
fn auto_sync_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let enabled = app.webdav_auto_sync_enabled;
    let paused = app.webdav_auto_sync_paused;
    let on_startup = app.webdav_auto_sync_on_startup;
    let interval = app.webdav_auto_sync_interval_setting(cx);
    let in_flight = app.webdav_auto_sync_trigger.is_some();
    let dirty = app.webdav_auto_sync_dirty_since.is_some();
    let retry_pending = app.webdav_auto_sync_retry_pending();

    let head_right = if enabled {
        if paused {
            "已暂停".to_string()
        } else if let Some(trigger) = app.webdav_auto_sync_trigger {
            format!("运行中 · {trigger}")
        } else if retry_pending {
            format!("已开启 · 等待重试（第 {} 次）", app.webdav_auto_sync_retry_attempt)
        } else {
            format!("已开启 · 每 {interval} 分钟")
        }
    } else {
        "未开启".to_string()
    };

    let toggle = row()
        .id("webdav-auto-sync-toggle")
        .items_start()
        .gap(px(10.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(if enabled { t.accent_soft } else { t.panel_2 })
        .border_1()
        .border_color(if enabled { t.accent_line } else { t.line })
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_webdav_auto_sync(cx)))
        .child(checkbox_box(enabled, t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(
                    if enabled {
                        "自动同步已开启"
                    } else {
                        "启用自动同步"
                    },
                    12.,
                    if enabled { t.accent_text } else { t.text },
                ))
                .child(paragraph(
                    "启动时同步、本地变更后防抖同步与定时双向同步；执行与「立即同步」相同的范围、冲突策略与首次同步向导。"
                        .to_string(),
                    10.5,
                    t.text_muted,
                )),
        )
        .child(icon(
            Ic::Refresh,
            if enabled { t.accent_text } else { t.text_faint },
            14.,
        ));

    let startup_toggle = row()
        .id("webdav-auto-sync-startup")
        .h(px(34.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(if on_startup && enabled {
            t.accent_soft
        } else {
            t.input
        })
        .border_1()
        .border_color(if on_startup && enabled {
            t.accent_line
        } else {
            t.line
        })
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_webdav_auto_sync_on_startup(cx)))
        .child(checkbox_box(on_startup, t))
        .child(normal(
            if on_startup {
                "启动时同步（已开启）"
            } else {
                "启动时同步（已关闭）"
            },
            11.,
            if on_startup { t.text } else { t.text_muted },
        ));

    let pause_btn = button(
        t,
        if paused {
            BtnKind::Soft
        } else {
            BtnKind::Secondary
        },
        Some(if paused { Ic::Play } else { Ic::Pause }),
        if paused {
            "继续自动同步"
        } else {
            "暂停自动同步"
        },
        26.,
        true,
    )
    .id("webdav-auto-sync-pause")
    .on_click(cx.listener(|this, _, _, cx| this.toggle_webdav_auto_sync_pause(cx)));

    let retry_btn = if retry_pending && enabled && !paused {
        button(
            t,
            BtnKind::Soft,
            Some(Ic::Refresh),
            "立即重试",
            26.,
            true,
        )
        .id("webdav-auto-sync-retry-now")
        .on_click(cx.listener(|this, _, window, cx| {
            this.retry_auto_sync_now(window, cx)
        }))
        .into_any_element()
    } else {
        div().into_any_element()
    };

    let (status_bg, status_border, status_fg, status_ic) = if !enabled {
        (t.bg_2, t.line, t.text_muted, Ic::Info)
    } else if paused {
        (
            t.warn_soft,
            alpha_hex(0xfbbf24, 0.26),
            t.warn_text,
            Ic::Pause,
        )
    } else if in_flight {
        (t.accent_soft, t.accent_line, t.accent_text, Ic::Refresh)
    } else if retry_pending {
        (t.warn_soft, alpha_hex(0xfbbf24, 0.26), t.warn_text, Ic::Clock)
    } else if dirty {
        (t.accent_soft, t.accent_line, t.accent_text, Ic::Clock)
    } else {
        (t.bg_2, t.line, t.text_2, Ic::Check)
    };
    let status_text = app.webdav_auto_sync_status_text(cx);

    card(t)
        .child(card_head(
            t,
            Ic::Refresh,
            "自动同步",
            format!("DAV-10 · {head_right}"),
        ))
        .child(
            col()
                .gap(px(10.))
                .px(px(16.))
                .pt(px(10.))
                .pb(px(14.))
                .child(toggle)
                .child(
                    row()
                        .items_center()
                        .flex_wrap()
                        .gap(px(10.))
                        .child(
                            row()
                                .gap(px(6.))
                                .items_center()
                                .child(normal("定时同步间隔", 11., t.text_muted))
                                .child(div().w(px(74.)).child(wd_input(
                                    &app.webdav_auto_sync_interval_input,
                                    t,
                                    false,
                                )))
                                .child(normal("分钟（1–1440）", 10.5, t.text_faint)),
                        )
                        .child(startup_toggle)
                        .child(pause_btn)
                        .child(retry_btn),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(7.))
                        .px(px(10.))
                        .py(px(9.))
                        .rounded(px(8.))
                        .bg(status_bg)
                        .border_1()
                        .border_color(status_border)
                        .child(icon(status_ic, status_fg, 13.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(paragraph(status_text, 11., status_fg)),
                        ),
                )
                .child(paragraph(
                    "自动同步由后台调度执行：本地保存后约 2 秒防抖触发；定时同步从上一次同步完成起算；暂停仅停止自动触发，不影响手动「立即同步」与进行中的任务。自动同步同样写入右侧同步日志与「同步审计与诊断」。"
                        .to_string(),
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn tree_line(parts: Vec<(String, Rgba, bool)>) -> AnyElement {
    let mut r = row().h(px(21.));
    for (text, color, bold_flag) in parts {
        r = r.child(mono(
            text,
            11.5,
            color,
            if bold_flag { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
        ));
    }
    r.into_any_element()
}

fn layout_card(t: &Tokens) -> AnyElement {
    let faint = t.text_faint;
    let box_row = col()
        .mx(px(16.))
        .mt(px(10.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(9.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .child(tree_line(vec![("Apilogue/".into(), faint, false)]))
        .child(tree_line(vec![
            ("├─ ".into(), faint, false),
            ("manifest.json".into(), t.accent_text, true),
            ("      # schema · 更新时间 · 设备 · SHA-256".into(), faint, false),
        ]))
        .child(tree_line(vec![
            ("└─ ".into(), faint, false),
            ("workspace.json".into(), t.accent_text, true),
            ("     # 按勾选范围：集合 · 环境 · 全局变量 · 设置 · 历史".into(), faint, false),
        ]));

    card(t)
        .child(card_head(t, Ic::Folder, "远端目录布局", "自动创建目录"))
        .child(box_row)
        .into_any_element()
}

fn same_format_tip(t: &Tokens) -> AnyElement {
    row()
        .items_start()
        .gap(px(9.))
        .px(px(13.))
        .py(px(11.))
        .rounded(px(12.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Info, t.accent_text, 15.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold("上传 / 下载 / 双向同步", 12., t.text))
                .child(paragraph(
                    "上传先写 workspace.json 再写 manifest.json（仅包含勾选的同步范围）；下载按 manifest 的 SHA-256 校验数据完整性；429 / 503 限流按 Retry-After 退避并最多重试 2 次；中文与特殊字符目录 / 文件名自动百分号编码，固定小写文件名适配大小写敏感服务器；WebDAV 配置、主题与缓存始终不同步；历史记录可能包含请求快照，请在确认文件安全后开启。",
                    11.,
                    t.text_muted,
                )),
        )
        .into_any_element()
}

fn status_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let remote_dir = app
        .webdav_dir_input
        .read(cx)
        .value()
        .trim()
        .to_string();
    let remote_label = if remote_dir.is_empty() {
        "Apilogue".to_string()
    } else {
        remote_dir
    };

    let (ring_bg, ring_border, ring_ic, ring_fg, big, small) = match &app.sync_status {
        SyncStatus::Idle => (
            t.bg_2,
            t.line,
            Ic::Cloud,
            t.text_faint,
            "尚未同步".to_string(),
            "填写连接配置后点击「立即同步」".to_string(),
        ),
        SyncStatus::Busy(msg) => (
            t.panel_2,
            t.line,
            Ic::Refresh,
            t.text,
            "同步中…".to_string(),
            msg.clone(),
        ),
        SyncStatus::Ok(msg) => (
            t.accent_soft,
            t.accent_line,
            Ic::Check,
            t.accent_text,
            "已同步".to_string(),
            msg.clone(),
        ),
        SyncStatus::Error(msg) => (
            t.danger_soft,
            alpha_hex(0xf87171, 0.28),
            Ic::Alert,
            t.danger_text,
            "同步失败".to_string(),
            msg.clone(),
        ),
    };
    let last_log = app
        .sync_logs
        .first()
        .map(|entry| format!("{} · {}", entry.time, entry.message))
        .unwrap_or(small);
    let globals_enabled = if app.viewing_global {
        app.env_rows.iter().filter(|r| r.enabled).count()
    } else {
        app.globals.iter().filter(|g| g.enabled).count()
    };

    card(t)
        .child(card_head(t, Ic::Cloud, "同步状态", &remote_label))
        .child(
            col().px(px(16.)).pt(px(4.)).pb(px(14.))
                .child(
                    row()
                        .pb(px(12.))
                        .gap(px(13.))
                        .child(
                            div()
                                .flex_none()
                                .size(px(56.))
                                .rounded(px(28.))
                                .bg(ring_bg)
                                .border_1()
                                .border_color(ring_border)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(ring_ic, ring_fg, 24.)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(3.))
                                .child(bold(big, 16., t.text))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .child(normal(last_log, 11.5, t.text_muted).truncate()),
                                ),
                        ),
                )
                .child(
                    row()
                        .h(px(54.))
                        .rounded(px(9.))
                        .bg(t.bg_2)
                        .border_1()
                        .border_color(t.line)
                        .overflow_hidden()
                        .child(
                            col()
                                .flex_1()
                                .items_center()
                                .py(px(8.))
                                .child(mono(app.environments.len().to_string(), 16., t.text, FontWeight::BOLD))
                                .child(div().mt(px(1.)).child(normal("环境", 10.5, t.text_faint))),
                        )
                        .child(
                            col()
                                .flex_1()
                                .items_center()
                                .py(px(8.))
                                .border_l_1()
                                .border_color(t.line)
                                .child(mono(globals_enabled.to_string(), 16., t.text, FontWeight::BOLD))
                                .child(div().mt(px(1.)).child(normal("全局变量", 10.5, t.text_faint))),
                        )
                        .child(
                            col()
                                .flex_1()
                                .items_center()
                                .py(px(8.))
                                .border_l_1()
                                .border_color(t.line)
                                .child(mono(app.collections.len().to_string(), 16., t.text, FontWeight::BOLD))
                                .child(div().mt(px(1.)).child(normal("集合", 10.5, t.text_faint))),
                        ),
                )
                .child(
                    row()
                        .mt(px(12.))
                        .gap(px(8.))
                        .child(
                            button(t, BtnKind::Primary, Some(Ic::Refresh), "立即同步", 34., false)
                                .id("webdav-sync")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.sync_action(window, cx);
                                }))
                                .flex_1(),
                        )
                        .child(
                            button(t, BtnKind::Secondary, None, "保存配置", 34., false)
                                .id("webdav-save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.persist(cx);
                                    this.push_sync_log(SyncLogLevel::Info, "配置已保存到本地");
                                    cx.notify();
                                }))
                                .flex_1(),
                        ),
                ),
        )
        .child(if let Some(summary) = app.sync_summary {
            summary_strip(t, summary)
        } else {
            div().into_any_element()
        })
        .into_any_element()
}

fn summary_chip(t: &Tokens, label: &'static str, value: usize, fg: Rgba, bg: Rgba) -> Div {
    row()
        .flex_1()
        .justify_center()
        .h(px(30.))
        .gap(px(4.))
        .rounded(px(7.))
        .bg(bg)
        .child(normal(label, 10.5, t.text_faint))
        .child(mono(value.to_string(), 12., fg, FontWeight::BOLD))
}

/// Result summary of the latest sync (DAV-05): added / updated / removed /
/// conflicts, shown under the status card buttons.
fn summary_strip(t: &Tokens, summary: apilogue_sync::SyncChangeSummary) -> AnyElement {
    row()
        .px(px(16.))
        .pb(px(12.))
        .gap(px(6.))
        .child(summary_chip(
            t,
            "新增",
            summary.added,
            t.accent_text,
            t.accent_soft,
        ))
        .child(summary_chip(t, "更新", summary.updated, t.text, t.panel_2))
        .child(summary_chip(
            t,
            "删除",
            summary.removed,
            t.text_muted,
            t.panel_2,
        ))
        .child(summary_chip(
            t,
            "冲突",
            summary.conflicts,
            if summary.conflicts > 0 {
                t.danger_text
            } else {
                t.text_faint
            },
            if summary.conflicts > 0 {
                t.danger_soft
            } else {
                t.bg_2
            },
        ))
        .into_any_element()
}

fn caps_card(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let cap = |label: &'static str| -> Div {
        row()
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .gap(px(4.))
            .rounded(px(6.))
            .bg(t.ok_soft)
            .child(icon(Ic::Check, t.ok_text, 10.))
            .child(mono(label, 10.5, t.ok_text, FontWeight::MEDIUM))
    };

    let detected: AnyElement = match &app.sync_connection_info {
        Some(info) => row()
            .items_start()
            .gap(px(6.))
            .mx(px(16.))
            .pb(px(12.))
            .child(icon(Ic::Cloud, t.accent_text, 11.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    format!("最近检测（HTTP {}）：{}", info.status, info.summary()),
                    10.,
                    t.text_muted,
                )),
            )
            .into_any_element(),
        None => row()
            .items_start()
            .gap(px(6.))
            .mx(px(16.))
            .pb(px(12.))
            .child(icon(Ic::Info, t.text_faint, 11.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "尚未检测服务器能力：点击「测试连接」获取服务器类型、DAV 类、允许方法、锁定与 ETag 支持。",
                    10.,
                    t.text_faint,
                )),
            )
            .into_any_element(),
    };

    card(t)
        .child(card_head(t, Ic::Shield, "同步客户端能力", "Basic Auth · HTTPS 校验"))
        .child(
            row()
                .flex_wrap()
                .gap(px(6.))
                .px(px(16.))
                .pt(px(9.))
                .pb(px(10.))
                .child(cap("PROPFIND"))
                .child(cap("MKCOL"))
                .child(cap("PUT"))
                .child(cap("GET"))
                .child(cap("SHA-256"))
                .child(cap("429 重试")),
        )
        .child(detected)
        .into_any_element()
}

fn log_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let mut body: AnyElement = if app.sync_logs.is_empty() {
        col()
            .items_center()
            .pt(px(42.))
            .pb(px(36.))
            .gap(px(6.))
            .child(icon(Ic::Terminal, t.text_faint, 20.))
            .child(normal("暂无同步日志", 11.5, t.text_faint))
            .child(normal("点击「测试连接」或「立即同步」后显示", 10.5, t.text_faint))
            .into_any_element()
    } else {
        let mut list = col().px(px(12.)).py(px(8.)).gap(px(4.));
        for entry in &app.sync_logs {
            let (glyph, color) = match entry.level {
                SyncLogLevel::Ok => ("✓", t.ok),
                SyncLogLevel::Up => ("↑", t.m_put),
                SyncLogLevel::Down => ("↓", t.m_patch),
                SyncLogLevel::Info => ("·", t.text_faint),
                SyncLogLevel::Warn => ("!", t.warn_text),
                SyncLogLevel::Error => ("✗", t.danger),
            };
            list = list.child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_none()
                            .child(mono(entry.time.clone(), 11., t.text_faint, FontWeight::NORMAL)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(12.))
                            .child(mono(glyph, 11., color, FontWeight::BOLD)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(paragraph(entry.message.clone(), 11., t.text_2)),
                    ),
            );
        }
        div()
            .id("sync-log-scroll")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(list)
            .into_any_element()
    };
    if app.sync_logs.is_empty() {
        body = col().child(body).into_any_element();
    }

    let clear: AnyElement = if app.sync_logs.is_empty() {
        div().into_any_element()
    } else {
        div()
            .id("sync-log-clear")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.sync_logs.clear();
                cx.notify();
            }))
            .child(normal("清空", 11., t.text_faint))
            .into_any_element()
    };

    card(t)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .pb(px(4.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Terminal, t.text_muted, 14.))
                        .child(bold("同步日志", 12.5, t.text)),
                )
                .child(clear),
        )
        .child(body)
        .into_any_element()
}

/// DAV-18: named remote version snapshots with manual capture and rollback.
fn remote_snapshots_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let head = row()
        .justify_between()
        .items_center()
        .child(
            row()
                .gap(px(7.))
                .items_center()
                .child(icon(Ic::History, t.accent_text, 13.))
                .child(bold("远端版本快照", 12.5, t.text))
                .child(normal(
                    format!(
                        "DAV-18 · {} 个 · 每 {} 个自动裁剪 · 同步前自动记录",
                        app.webdav_snapshots.len(),
                        apilogue_sync::VERSION_SNAPSHOT_MAX
                    ),
                    10.5,
                    t.text_faint,
                )),
        )
        .child(if app.webdav_e2e_enabled {
            tag(&t, t.accent_text, t.accent_soft, "端到端加密 · 密文模式").into_any_element()
        } else {
            row()
                .gap(px(6.))
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Save),
                        "创建快照",
                        28.,
                        true,
                    )
                    .id("webdav-snapshot-create")
                    .on_click(cx.listener(|this, _, _, cx| this.create_webdav_snapshot(cx))),
                )
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Refresh),
                        if app.webdav_snapshots_loading { "读取中…" } else { "刷新" },
                        28.,
                        true,
                    )
                    .id("webdav-snapshot-refresh")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_webdav_snapshots(cx))),
                )
                .into_any_element()
        });

    let mut body = col()
        .px(px(16.))
        .pt(px(4.))
        .pb(px(8.))
        .gap(px(8.));
    if let Some((ok, message)) = &app.webdav_snapshot_feedback {
        let (fg, bg, ic) = if *ok {
            (t.ok_text, t.ok_soft, Ic::Check)
        } else {
            (t.danger_text, t.danger_soft, Ic::Alert)
        };
        body = body.child(
            row()
                .w_full()
                .px(px(9.))
                .py(px(6.))
                .gap(px(6.))
                .items_center()
                .rounded(px(7.))
                .bg(bg)
                .child(icon(ic, fg, 11.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(message.clone(), 10.5, fg)),
                ),
        );
    }
    if app.webdav_e2e_enabled {
        body = body.child(
            col()
                .items_center()
                .py(px(18.))
                .gap(px(5.))
                .child(icon(Ic::Lock, t.text_faint, 18.))
                .child(normal("端到端加密模式下远端仅保存密文", 11.5, t.text_faint))
                .child(normal(
                    "同步清单与数据文件整体加密，不生成明文远端版本快照；关闭端到端加密后可恢复快照历史管理。",
                    10.5,
                    t.text_faint,
                )),
        );
    } else if app.webdav_snapshots.is_empty() {
        body = body.child(
            col()
                .items_center()
                .py(px(18.))
                .gap(px(5.))
                .child(icon(Ic::History, t.text_faint, 18.))
                .child(normal(
                    if app.webdav_snapshots_loading {
                        "正在读取远端版本快照…"
                    } else {
                        "尚无远端版本快照"
                    },
                    11.5,
                    t.text_faint,
                ))
                .child(normal(
                    "同步前 / 上传后会自动记录当前远端版本，也可点击「创建快照」手动保留；每 20 个自动裁剪，旧分片内容寻址备份仍可用于回滚。",
                    10.5,
                    t.text_faint,
                )),
        );
    } else {
        let mut list = col()
            .id("webdav-snapshots-scroll")
            .w_full()
            .max_h(px(220.))
            .overflow_y_scroll()
            .gap(px(6.));
        for (idx, entry) in app.webdav_snapshots.iter().enumerate() {
            let snapshot_id = entry.id.clone();
            let label = if entry.label.trim().is_empty() {
                "未命名快照".to_string()
            } else {
                entry.label.clone()
            };
            let sha: String = entry.manifest_sha256.chars().take(10).collect();
            let device = if entry.device.trim().is_empty() {
                "未知设备".to_string()
            } else {
                entry.device.trim().to_string()
            };
            list = list.child(
                row()
                    .id(("webdav-snapshot-row", idx))
                    .w_full()
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(t.bg_2)
                    .border_1()
                    .border_color(t.line)
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(3.))
                            .child(
                                row()
                                    .items_center()
                                    .gap(px(6.))
                                    .flex_wrap()
                                    .child(semibold(label, 11., t.text))
                                    .child(tag(
                                        &t,
                                        t.accent_text,
                                        t.accent_soft,
                                        format!("{sha}…"),
                                    ))
                                    .child(tag(
                                        &t,
                                        t.text_muted,
                                        t.panel_2,
                                        format!("{} 个分片", entry.part_count),
                                    )),
                            )
                            .child(normal(
                                format!(
                                    "{} · 设备 {} · {} B",
                                    format_remote_time(entry.created_at_ms),
                                    device,
                                    entry.size
                                ),
                                9.8,
                                t.text_faint,
                            )),
                    )
                    .child(
                        button(
                            &t,
                            BtnKind::Secondary,
                            Some(Ic::History),
                            "回滚",
                            26.,
                            true,
                        )
                        .id(("webdav-snapshot-rollback", idx))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.rollback_webdav_snapshot(&snapshot_id, window, cx);
                        })),
                    ),
            );
        }
        body = body.child(list);
    }

    card(&t)
        .gap(px(8.))
        .child(head)
        .child(body)
        .child(normal(
            "快照清单保存在远端 snapshots/versions/index.json；历史中尚无当前远端版本时，回滚前会先保存为「回滚前自动快照」，再恢复选定版本并按当前同步范围应用到本地；旧分片从 parts/<sha256>.json 校验读取。",
            10.,
            t.text_faint,
        ))
        .into_any_element()
}

/// Format Unix milliseconds as `YYYY-MM-DD HH:MM UTC` for the sync wizard.
fn audit_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let head = row()
        .justify_between()
        .items_center()
        .child(
            row()
                .gap(px(7.))
                .items_center()
                .child(icon(Ic::Terminal, t.accent_text, 13.))
                .child(bold("同步审计与诊断", 12.5, t.text))
                .child(normal(
                    format!(
                        "DAV-20 · 最近 {} / {} 条 · 本机记录",
                        app.sync_audit.len(),
                        apilogue_storage::SYNC_AUDIT_MAX
                    ),
                    10.5,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .gap(px(6.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Copy), "复制", 28., true)
                        .id("webdav-copy-audit")
                        .on_click(cx.listener(|this, _, _, cx| this.copy_sync_audit(cx))),
                )
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Download),
                        "导出审计日志",
                        28.,
                        true,
                    )
                    .id("webdav-export-audit")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.export_sync_audit(window, cx)
                    })),
                )
                .child(
                    button(&t, BtnKind::Ghost, None, "清空", 28., false)
                        .id("webdav-clear-audit")
                        .on_click(cx.listener(|this, _, _, cx| this.clear_sync_audit(cx))),
                ),
        );

    let body: AnyElement = if app.sync_audit.is_empty() {
        col()
            .items_center()
            .py(px(22.))
            .gap(px(5.))
            .child(icon(Ic::Terminal, t.text_faint, 18.))
            .child(normal("尚无同步审计记录", 11.5, t.text_faint))
            .child(normal(
                "连接测试 / 上传 / 下载 / 双向同步后记录设备、耗时与文件级操作，可导出脱敏日志用于排障",
                10.5,
                t.text_faint,
            ))
            .into_any_element()
    } else {
        let mut list = col()
            .id("sync-audit-scroll")
            .w_full()
            .flex_1()
            .min_h(px(0.))
            .max_h(px(260.))
            .overflow_y_scroll()
            .gap(px(6.));
        for (idx, entry) in app.sync_audit.iter().take(20).enumerate() {
            let op = match entry.operation.as_str() {
                "test" => "连接测试",
                "upload" => "上传",
                "download" => "下载",
                "sync" => "双向同步",
                "wizard" => "首次同步向导",
                other => other,
            };
            let (status_label, fg, bg, border) = match entry.status.as_str() {
                "ok" => ("成功", t.ok_text, t.ok_soft, alpha_hex(0x34d399, 0.28)),
                "conflict" => ("冲突", t.warn_text, t.warn_soft, alpha_hex(0xfbbf24, 0.30)),
                "wizard" => ("等待选择", t.accent_text, t.accent_soft, t.accent_line),
                _ => ("失败", t.danger_text, t.danger_soft, alpha_hex(0xf87171, 0.28)),
            };
            let mut files_row = row().flex_wrap().gap(px(4.));
            for file in entry.files.iter().take(10) {
                let bytes = if file.bytes > 0 {
                    format!(" · {} B", file.bytes)
                } else {
                    String::new()
                };
                files_row = files_row.child(
                    row()
                        .h(px(20.))
                        .px(px(6.))
                        .gap(px(4.))
                        .rounded(px(5.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(mono(
                            format!("{} {}{bytes}", file.action, file.path),
                            9.5,
                            t.text_muted,
                            FontWeight::NORMAL,
                        )),
                );
            }
            let dir = entry.remote_dir.trim().trim_matches('/');
            let device = if entry.device.trim().is_empty() {
                "未知"
            } else {
                entry.device.trim()
            };
            list = list.child(
                col()
                    .id(("sync-audit-entry", idx))
                    .w_full()
                    .gap(px(4.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(t.bg_2)
                    .border_1()
                    .border_color(t.line)
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .flex_wrap()
                            .child(mono(
                                format_backup_stamp(entry.timestamp_ms),
                                10.,
                                t.text_faint,
                                FontWeight::NORMAL,
                            ))
                            .child(normal(op, 11., t.text))
                            .child(
                                row()
                                    .h(px(18.))
                                    .px(px(6.))
                                    .rounded(px(5.))
                                    .bg(bg)
                                    .border_1()
                                    .border_color(border)
                                    .child(normal(status_label, 9.5, fg)),
                            )
                            .child(mono(
                                format!("{} ms", entry.duration_ms),
                                9.5,
                                t.text_faint,
                                FontWeight::NORMAL,
                            ))
                            .child(div().flex_1())
                            .child(normal(format!("设备 {device}"), 10., t.text_faint)),
                    )
                    .child(paragraph(entry.summary.clone(), 10.5, t.text_2))
                    .child(files_row)
                    .child(normal(
                        format!(
                            "服务器 {} · 目录 /{}",
                            entry.remote_url, dir
                        ),
                        9.5,
                        t.text_faint,
                    )),
            );
        }
        list.into_any_element()
    };

    card(&t)
        .gap(px(8.))
        .child(head)
        .child(body)
        .child(normal(
            "审计日志仅保存在本机 state.json（最多 50 条），导出内容已脱敏：不包含 WebDAV 密码 / Token / Cookie，URL 中凭据与敏感 Query 替换为 ***。",
            10.,
            t.text_faint,
        ))
        .into_any_element()
}

fn format_remote_time(ms: u64) -> String {
    let format =
        time::macros::format_description!("[year]-[month]-[day] [hour]:[minute] UTC");
    time::OffsetDateTime::from_unix_timestamp((ms / 1000) as i64)
        .ok()
        .and_then(|dt| dt.format(format).ok())
        .unwrap_or_else(|| ms.to_string())
}

fn snapshot_counts(snapshot: &apilogue_sync::SyncSnapshot) -> (usize, usize, usize, usize) {
    let requests: usize = snapshot
        .collections
        .iter()
        .map(|c| c.requests.len())
        .sum();
    (
        snapshot.collections.len(),
        requests,
        snapshot.environments.len(),
        snapshot.globals.len(),
    )
}

#[allow(clippy::too_many_arguments)]
fn wizard_option(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    ic: Ic,
    title: &'static str,
    desc: &'static str,
    choice: MergeWizardChoice,
    recommended: bool,
) -> AnyElement {
    let t = *t;
    let mut title_row = row().gap(px(6.)).child(semibold(title, 12., t.text));
    if recommended {
        title_row = title_row.child(pill(&t, Tone::Ok, Some(Ic::Check), "推荐"));
    }
    row()
        .id(id)
        .gap(px(10.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line).bg(t.panel_3))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.resolve_merge_wizard(choice, window, cx)
        }))
        .child(icon_box(ic, t.accent_text, 14., 30., 8., t.accent_soft))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(title_row)
                .child(paragraph(desc, 10.5, t.text_muted)),
        )
        .child(icon(Ic::ArrowRight, t.text_faint, 13.))
        .into_any_element()
}

/// DAV-06: first-sync wizard asking how to merge when local and remote both
/// already hold different data.
pub fn merge_wizard_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(bundle) = &app.pending_remote_sync else {
        return div().into_any_element();
    };
    let local_requests: usize = app.collections.iter().map(|c| c.requests.len()).sum();
    let local_globals = app
        .globals
        .iter()
        .filter(|v| v.enabled && !v.key.trim().is_empty())
        .count();
    let (remote_collections, remote_requests, remote_environments, remote_globals) =
        snapshot_counts(&bundle.snapshot);
    let local_text = format!(
        "{} 集合 · {} 请求 · {} 环境 · {} 全局变量",
        app.collections.len(),
        local_requests,
        app.environments.len(),
        local_globals
    );
    let remote_text = format!(
        "{} 集合 · {} 请求 · {} 环境 · {} 全局变量 · 设备 {} · 更新于 {} · {} B",
        remote_collections,
        remote_requests,
        remote_environments,
        remote_globals,
        bundle.manifest.device,
        format_remote_time(bundle.manifest.updated_at),
        bundle.manifest.size
    );

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(
                    Ic::Cloud,
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("首次同步 · 选择合并策略", 14., t.text))
                        .child(normal(
                            "本地与远端均有数据且存在差异，请选择本次同步的处理方式",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("merge-wizard-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.cancel_merge_wizard(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let info_row = |label: &'static str, ic: Ic, fg: Rgba, bg: Rgba, text: String| -> AnyElement {
        row()
            .gap(px(8.))
            .child(icon_box(ic, fg, 13., 28., 8., bg))
            .child(
                col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(2.))
                    .child(normal(label, 10.5, t.text_faint))
                    .child(paragraph(text, 11.5, t.text_2)),
            )
            .into_any_element()
    };

    let summary_card = col()
        .mx(px(16.))
        .gap(px(8.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(info_row(
            "本地（当前工作区）",
            Ic::Terminal,
            t.accent_text,
            t.accent_soft,
            local_text,
        ))
        .child(info_row(
            "远端（服务器）",
            Ic::Cloud,
            t.text_2,
            t.panel_2,
            remote_text,
        ))
        .child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Info, t.text_faint, 11.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        format!(
                            "当前同步范围：{}；仅上传 / 仅下载操作不受此向导影响。",
                            app.current_sync_scope().label()
                        ),
                        10.5,
                        t.text_faint,
                    )),
                ),
        );

    let diff_section = {
        let diff_count = app.merge_wizard_diff.len();
        let mut diff_list = col()
            .id("merge-wizard-diff-scroll")
            .w_full()
            .max_h(px(156.))
            .overflow_y_scroll()
            .gap(px(6.));
        if app.merge_wizard_diff.is_empty() {
            diff_list = diff_list.child(normal(
                "本地与远端在已勾选同步范围内没有字段级差异。",
                11.,
                t.text_faint,
            ));
        } else {
            for entry in app.merge_wizard_diff.iter().take(80) {
                let (kind_color, kind_bg) = match entry.kind {
                    "本地独有" => (t.accent_text, t.accent_soft),
                    "远端独有" => (t.warn_text, t.warn_soft),
                    _ => (t.text_2, t.panel_2),
                };
                diff_list = diff_list.child(
                    col()
                        .gap(px(2.))
                        .child(
                            row()
                                .gap(px(6.))
                                .items_center()
                                .child(tag(&t, kind_color, kind_bg, entry.kind))
                                .child(mono(
                                    format!("[{}] {}", entry.category, entry.path),
                                    10.,
                                    t.text_muted,
                                    FontWeight::NORMAL,
                                )),
                        )
                        .child(
                            row()
                                .items_start()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(paragraph(format!("本地：{}", entry.local), 10.5, t.text_2)),
                                )
                                .child(icon(Ic::Swap, t.text_faint, 11.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(paragraph(format!("远端：{}", entry.remote), 10.5, t.text_2)),
                                ),
                        ),
                );
            }
            if diff_count > 80 {
                diff_list = diff_list.child(normal(
                    format!("仅展示前 80 处，共 {diff_count} 处字段级差异…"),
                    10.,
                    t.text_faint,
                ));
            }
        }
        col()
            .mx(px(16.))
            .mt(px(10.))
            .gap(px(6.))
            .p(px(10.))
            .rounded(px(9.))
            .bg(t.bg_2)
            .border_1()
            .border_color(t.line)
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        row()
                            .gap(px(6.))
                            .items_center()
                            .child(icon(Ic::Swap, t.accent_text, 12.))
                            .child(semibold(
                                format!("字段级差异预览（{diff_count} 处）"),
                                11.,
                                t.text,
                            )),
                    )
                    .child(normal(
                        format!("范围：{} · 凭据 / 敏感值已隐藏", app.current_sync_scope().label()),
                        10.,
                        t.text_faint,
                    )),
            )
            .child(diff_list)
    };

    let options = col()
        .mx(px(16.))
        .mt(px(12.))
        .gap(px(6.))
        .child(wizard_option(
            &t,
            cx,
            "merge-choice-newer",
            Ic::Refresh,
            "按冲突策略自动同步（推荐）",
            "默认保留较新版本（比较修改时间）；如已选择本地优先 / 远端优先 / 保留双方则按所选策略处理。",
            MergeWizardChoice::Newer,
            true,
        ))
        .child(wizard_option(
            &t,
            cx,
            "merge-choice-local",
            Ic::Upload,
            "以本地为准（上传覆盖远端）",
            "按当前同步范围上传本地快照；远端未勾选的模块保留原值。",
            MergeWizardChoice::LocalFirst,
            false,
        ))
        .child(wizard_option(
            &t,
            cx,
            "merge-choice-remote",
            Ic::Download,
            "以远端为准（下载覆盖本地）",
            "下载远端快照并按当前勾选范围应用到本地（未勾选的本地模块保持不变）。",
            MergeWizardChoice::RemoteFirst,
            false,
        ))
        .child(wizard_option(
            &t,
            cx,
            "merge-choice-both",
            Ic::Layers,
            "保留双方副本",
            "不改动本地也不上传，把远端快照保存为数据目录 sync-conflict-*.json；稍后可分别执行仅上传 / 仅下载。",
            MergeWizardChoice::KeepBoth,
            false,
        ));

    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .child(
            div().flex_1().min_w(px(0.)).child(normal(
                "选择后立即开始同步；取消不会改动本地或远端数据。",
                10.5,
                t.text_faint,
            )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("merge-wizard-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.cancel_merge_wizard(cx))),
        );

    div()
        .id("merge-wizard-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.cancel_merge_wizard(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.cancel_merge_wizard(cx)),
        )
        .child(
            col()
                .id("merge-wizard-panel")
        .role(Role::Dialog)
        .aria_label(crate::i18n::tr("首次同步合并策略"))
                .w(px(680.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .child(header)
                .child(summary_card)
                .child(diff_section)
                .child(options)
                .child(footer),
        )
        .into_any_element()
}
