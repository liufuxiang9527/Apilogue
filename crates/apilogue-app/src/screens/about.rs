//! 设置 · 关于 Apilogue（版本、构建信息、更新通道与第三方开源许可，UX-16）

use crate::app::{
    format_backup_stamp, ApilogueApp, SettingsTab, UpdateChannel, UpdatePolicy, APP_BRANCH,
    APP_BUILD_NUMBER, APP_BUILT_AT_RAW, APP_COMMIT, APP_VERSION,
};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use crate::scale::px;

const LICENSE_ROWS: [(&str, &str); 8] = [
    ("gpui / gpui-kit", "MIT / Apache-2.0"),
    ("reqwest / hyper / tokio", "MIT / Apache-2.0"),
    ("rquickjs / QuickJS", "MIT"),
    ("serde / serde_json / serde_yaml", "MIT / Apache-2.0"),
    ("flate2 / brotli / zstd / snap / aes / blowfish / sha3 / ripemd", "MIT / Apache-2.0 / BSD-3-Clause"),
    ("ring", "ISC"),
    ("time / regex / url / base64", "MIT / Apache-2.0"),
    ("encoding_rs", "Apache-2.0 / MIT"),
];

fn built_time_text() -> String {
    let raw = APP_BUILT_AT_RAW.parse::<i64>().unwrap_or(0);
    if raw <= 0 {
        return "未知".to_string();
    }
    let dt = time::OffsetDateTime::from_unix_timestamp(raw)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let format = time::macros::format_description!(
        "[year]-[month]-[day] [hour]:[minute] UTC"
    );
    dt.format(&format).unwrap_or_else(|_| "未知".to_string())
}

fn info_row(t: &Tokens, label: &'static str, value: String, mono_value: bool) -> AnyElement {
    row()
        .flex_none()
        .h(px(30.))
        .gap(px(10.))
        .items_center()
        .border_t_1()
        .border_color(t.line)
        .child(div().w(px(92.)).flex_none().child(normal(label, 11.5, t.text_muted)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .child(if mono_value {
                    mono(value, 11.5, t.text, FontWeight::MEDIUM).truncate()
                } else {
                    normal(value, 11.5, t.text).truncate()
                }),
        )
        .into_any_element()
}

fn hero_card(t: &Tokens) -> AnyElement {
    let logo = div()
        .flex_none()
        .size(px(52.))
        .rounded(px(14.))
        .bg(t.accent_soft)
        .border_1()
        .border_color(t.accent_line)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(Ic::Terminal, t.accent_text, 24.));

    let heading = row()
        .items_center()
        .gap(px(8.))
        .child(bold("Apilogue", 21., t.text))
        .child(pill(t, Tone::Ok, Some(Ic::Check), format!("v{APP_VERSION}")))
        .child(pill(t, Tone::Neutral, Some(Ic::Shield), "本地优先"));

    card(t)
        .flex_none()
        .px(px(18.))
        .py(px(16.))
        .gap(px(12.))
        .child(
            row()
                .items_start()
                .gap(px(14.))
                .child(logo)
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(heading)
                        .child(normal(
                            "本地优先、离线可用的桌面端 API 调试工具 · Rust + GPUI",
                            12.,
                            t.text_muted,
                        ))
                        .child(normal(
                            "无云端账号、无遥测；请求、环境、集合与 Cookie 仅保存在本机（凭据静态加密）。",
                            11.,
                            t.text_faint,
                        )),
                ),
        )
        .child(
            row()
                .flex_none()
                .flex_wrap()
                .gap(px(6.))
                .child(pill(t, Tone::Neutral, Some(Ic::File), format!("构建 #{}", APP_BUILD_NUMBER)))
                .child(pill(t, Tone::Neutral, Some(Ic::Code), format!("commit {}", APP_COMMIT)))
                .child(pill(t, Tone::Neutral, Some(Ic::Layers), format!("分支 {}", APP_BRANCH)))
                .child(pill(
                    t,
                    Tone::Neutral,
                    Some(Ic::Refresh),
                    format!("构建于 {}", built_time_text()),
                )),
        )
        .into_any_element()
}

fn build_card(t: &Tokens) -> AnyElement {
    let platform = format!(
        "{} / {} · {} 位",
        std::env::consts::OS,
        std::env::consts::ARCH,
        usize::BITS
    );
    let libs = "GPUI · QuickJS (rquickjs) · reqwest · tokio";
    card(t)
        .flex_none()
        .px(px(16.))
        .py(px(14.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Info, t.text_faint, 13.))
                .child(semibold("构建信息", 12.5, t.text)),
        )
        .child(
            col()
                .flex_none()
                .child(info_row(t, "版本号", format!("v{APP_VERSION}"), true))
                .child(info_row(t, "构建号", format!("#{APP_BUILD_NUMBER}"), true))
                .child(info_row(t, "Commit", APP_COMMIT.to_string(), true))
                .child(info_row(t, "分支", APP_BRANCH.to_string(), true))
                .child(info_row(t, "构建时间", built_time_text(), true))
                .child(info_row(t, "运行平台", platform, false))
                .child(info_row(t, "技术栈", libs.to_string(), false)),
        )
        .into_any_element()
}

fn update_input(entity: &Entity<InputState>, t: &Tokens, mono_font: bool) -> Div {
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

fn update_channel_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let mut chips = row().flex_none().flex_wrap().gap(px(8.));
    for channel in UpdateChannel::ALL {
        let selected = app.update_channel == channel;
        let base = row()
            .id(SharedString::from(format!("about-channel-{}", channel.id())))
            .flex_none()
            .h(px(32.))
            .px(px(11.))
            .gap(px(6.))
            .rounded(px(8.))
            .border_1()
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(move |this, _, _, cx| this.set_update_channel(channel, cx)))
            .child(if selected {
                icon(Ic::Check, t.accent_text, 12.)
            } else {
                icon(Ic::Download, t.text_faint, 12.)
            })
            .child(semibold(channel.label(), 12., if selected { t.accent_text } else { t.text_2 }));
        let chip = if selected {
            base.bg(t.accent_soft).border_color(t.accent_line)
        } else {
            base.bg(t.panel).border_color(t.line)
        };
        chips = chips.child(chip);
    }

    let settings = app.update_settings_snapshot(cx);
    let auto = app.update_auto_check;
    let last_check = if app.update_last_check_ms > 0 {
        format!("{} UTC", format_backup_stamp(app.update_last_check_ms))
    } else {
        "尚未检查".to_string()
    };
    let effective_url = app.update_manifest_url(cx);
    let custom_manifest = app.update_manifest_is_custom(cx);

    let mut card_el = card(t)
        .flex_none()
        .px(px(16.))
        .py(px(14.))
        .gap(px(10.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Download, t.text_muted, 13.))
                .child(semibold("更新通道与更新源", 12.5, t.text))
                .child(div().flex_1())
                .child(
                    button(t, BtnKind::Secondary, Some(Ic::Upload), "导入离线更新包", 30., true)
                        .id("about-import-offline-update")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.import_offline_update_package(window, cx);
                        })),
                )
                .child(
                    button(t, BtnKind::Primary, Some(Ic::Refresh), "检查更新", 30., true)
                        .id("about-check-update")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.check_for_update(true, cx);
                        })),
                ),
        )
        .child(
            normal(
                format!(
                    "当前通道：{} — {}",
                    app.update_channel.label(),
                    app.update_channel.description()
                ),
                11.5,
                t.text_muted,
            ),
        )
        .child(chips);

    if let Some((ok, msg)) = &app.update_feedback {
        let (ic, fg, bg) = if *ok {
            (Ic::Check, t.ok_text, t.ok_soft)
        } else {
            (Ic::Alert, t.danger_text, t.danger_soft)
        };
        card_el = card_el.child(
            row()
                .items_start()
                .gap(px(6.))
                .p(px(8.))
                .rounded(px(7.))
                .bg(bg)
                .child(icon(ic, fg, 11.))
                .child(div().flex_1().min_w(px(0.)).child(paragraph(msg.clone(), 10.5, fg))),
        );
    }

    card_el = card_el
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(
            row()
                .id("about-update-auto-toggle")
                .items_start()
                .gap(px(9.))
                .p(px(9.))
                .rounded(px(9.))
                .bg(if auto { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if auto { t.accent_line } else { t.line })
                .cursor_pointer()
                .hover(move |s| s.border_color(t.accent_line))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_update_auto_check(cx)))
                .child(checkbox_box(auto, t))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(3.))
                        .child(semibold(
                            if auto {
                                "自动检查更新（已开启）"
                            } else {
                                "自动检查更新（已关闭）"
                            },
                            11.5,
                            if auto { t.accent_text } else { t.text },
                        ))
                        .child(paragraph(
                            "默认开启：启动后首次检查，并按间隔定时检查；关闭后仍可手动检查，「稍后」仅本次不再提示。",
                            10.,
                            t.text_muted,
                        )),
                )
                .child(
                    mono(
                        format!("{} 分钟", settings.interval_minutes),
                        11.,
                        if auto { t.accent_text } else { t.text_faint },
                        FontWeight::MEDIUM,
                    ),
                ),
        )
        .child({
            let active_policy = app.update_policy;
            let mut chips = row().flex_wrap().gap(px(5.));
            for policy in UpdatePolicy::ALL {
                let selected = active_policy == policy;
                let base = row()
                    .id(SharedString::from(format!("update-policy-{}", policy.id())))
                    .h(px(28.))
                    .px(px(9.))
                    .gap(px(5.))
                    .items_center()
                    .rounded(px(7.))
                    .border_1()
                    .cursor_pointer()
                    .hover(move |s| s.border_color(t.accent_line))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_update_policy(policy, cx)
                    }));
                let chip = if selected {
                    base.bg(t.accent_soft)
                        .border_color(t.accent_line)
                        .child(icon(Ic::Check, t.accent_text, 11.))
                        .child(semibold(policy.label(), 11., t.accent_text))
                } else {
                    base.bg(t.panel_2)
                        .border_color(t.line)
                        .child(normal(policy.label(), 11., t.text_muted))
                };
                chips = chips.child(chip);
            }
            col()
                .w_full()
                .gap(px(5.))
                .child(normal("自动更新策略（UPD-11）", 10.5, t.text_faint))
                .child(chips)
                .child(paragraph(
                    format!(
                        "{}。仅在自动检查发现新版本时按策略执行；自动检查关闭后策略不触发，仍可手动检查并下载。",
                        active_policy.description()
                    ),
                    10.,
                    t.text_faint,
                ))
        })
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(
                    col()
                        .flex_none()
                        .w(px(110.))
                        .gap(px(4.))
                        .child(normal("检查间隔（分钟）", 10.5, t.text_faint))
                        .child(update_input(&app.update_interval_input, t, true)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(normal("自定义清单 URL（UPD-01，留空使用通道默认 GitHub Releases）", 10.5, t.text_faint))
                        .child(update_input(&app.update_manifest_input, t, true)),
                ),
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
                        .child(normal("下载镜像源（可选，替换安装包下载来源的 域名/前缀）", 10.5, t.text_faint))
                        .child(update_input(&app.update_mirror_input, t, true)),
                ),
        )
        .child(
            col()
                .w_full()
                .min_w(px(0.))
                .gap(px(4.))
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon(Ic::Link, t.text_faint, 11.))
                        .child(normal("当前生效清单 URL", 10.5, t.text_faint)),
                )
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.))
                        .p(px(7.))
                        .rounded(px(7.))
                        .bg(t.bg_2)
                        .border_1()
                        .border_color(t.line)
                        .child(
                            paragraph(effective_url, 10.5, t.text_2)
                                .font_family(mono_family())
                                .line_height(relative(1.45)),
                        ),
                ),
        )
        .child(
            row()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .child(tag(t, t.text_muted, t.panel_2, format!("状态：{}", app.update_phase.status_label())))
                .child(tag(t, t.text_muted, t.panel_2, format!("最近检查：{last_check}")))
                .child(tag(
                    t,
                    t.text_muted,
                    t.panel_2,
                    if custom_manifest { "清单：自定义" } else { "清单：通道默认" },
                ))
                .child(tag(
                    t,
                    t.text_muted,
                    t.panel_2,
                    if settings.mirror_url.is_empty() { "镜像：未配置" } else { "镜像：已配置" },
                )),
        );
    if !app.update_skipped_version.is_empty() {
        card_el = card_el.child(
            row()
                .items_center()
                .gap(px(8.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(t.warn_soft)
                .border_1()
                .border_color(t.warn)
                .child(icon(Ic::Info, t.warn_text, 12.))
                .child(
                    div().flex_1().min_w(px(0.)).child(normal(
                        format!(
                            "已跳过版本 v{}：不再自动提醒，后续新版本仍会提示。",
                            app.update_skipped_version
                        ),
                        11.,
                        t.warn_text,
                    )),
                )
                .child(
                    button(t, BtnKind::Secondary, None, "清除跳过", 26., true)
                        .id("about-update-clear-skip")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clear_skipped_update_version(cx)
                        })),
                ),
        );
    }
    card_el
        .child(normal(
            "更新请求遵循全局代理 / PAC / TLS 校验与自定义 CA 设置；仅允许 HTTPS（本机回环地址用于本地 Mock 验证）。下载后强制校验 SHA-256 与 Ed25519 签名，失败会删除临时文件。",
            10.5,
            t.text_faint,
        ))
        .into_any_element()
}

fn update_log_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let backup_section: Option<AnyElement> = app.update_backup_record.as_ref().map(|record| {
        let backup_ready = std::path::Path::new(&record.backup_path).is_file();
        let script_ready = std::path::Path::new(&record.rollback_script_path).is_file();
        let ready = backup_ready && script_ready;
        let sha_short: String = record.backup_sha256.chars().take(16).collect();
        col()
            .w_full()
            .px(px(10.))
            .py(px(8.))
            .gap(px(5.))
            .rounded(px(9.))
            .bg(t.panel_2)
            .border_1()
            .border_color(if ready { t.line } else { t.danger })
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        row()
                            .gap(px(6.))
                            .items_center()
                            .child(icon(Ic::Shield, t.accent_text, 12.))
                            .child(bold(
                                format!("上一版本备份 v{}", record.from_version),
                                11.5,
                                t.text,
                            )),
                    )
                    .child(tag(
                        &t,
                        if ready { t.ok_text } else { t.danger_text },
                        if ready { t.ok_soft } else { t.danger_soft },
                        if ready { "备份可用" } else { "备份缺失" },
                    )),
            )
            .child(
                row()
                    .gap(px(6.))
                    .items_center()
                    .child(mono(
                        format!("{} → {}", record.from_version, record.to_version),
                        10.,
                        t.text_muted,
                        FontWeight::NORMAL,
                    ))
                    .child(mono(
                        format!("SHA-256 {sha_short}…"),
                        10.,
                        t.text_faint,
                        FontWeight::NORMAL,
                    )),
            )
            .child(paragraph(
                format!("备份路径：{}", record.backup_path),
                10.5,
                t.text_faint,
            ))
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div().flex_1().min_w(px(0.)).child(paragraph(
                            "回滚会退出 Apilogue，等待进程结束后用备份覆盖可执行文件并重新启动；未保存草稿会保留。",
                            10.,
                            t.text_faint,
                        )),
                    )
                    .child(
                        button(
                            &t,
                            BtnKind::DangerSoft,
                            Some(Ic::Refresh),
                            "回滚到上一版本",
                            26.,
                            true,
                        )
                        .id("about-rollback-update")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_rollback_update(cx)
                        })),
                    ),
            )
            .into_any_element()
    });
    let mut list = col().gap(px(6.));
    if app.update_log.is_empty() {
        list = list.child(paragraph(
            "暂无更新日志；检查、下载、校验、安装、跳过与回滚清理事件会记录在此（最近 50 条，仅本机保存）。",
            11.,
            t.text_faint,
        ));
    } else {
        for entry in app.update_log.iter().take(12) {
            let (kind_label, kind_color, kind_bg) = match entry.kind.as_str() {
                "check" => ("检查", t.text_2, t.panel_2),
                "download" => ("下载", t.accent_text, t.accent_soft),
                "install" => ("安装", t.ok_text, t.ok_soft),
                "skip" => ("跳过", t.warn_text, t.warn_soft),
                "rollback" => ("回滚", t.warn_text, t.warn_soft),
                _ => ("事件", t.text_2, t.panel_2),
            };
            let (_, time_color) = if entry.level == "error" {
                (entry.level.as_str(), t.danger_text)
            } else if entry.level == "warn" {
                (entry.level.as_str(), t.warn_text)
            } else {
                (entry.level.as_str(), t.text_faint)
            };
            let stamp = format_backup_stamp(entry.timestamp_ms);
            let time_label = if stamp.len() == 15 {
                format!("{}:{}:{}", &stamp[9..11], &stamp[11..13], &stamp[13..15])
            } else {
                stamp
            };
            let mut meta = row().items_center().gap(px(6.)).child(tag(
                &t,
                kind_color,
                kind_bg,
                kind_label,
            ));
            if !entry.version.is_empty() {
                meta = meta.child(mono(
                    format!("v{}", entry.version),
                    10.,
                    t.text_muted,
                    FontWeight::NORMAL,
                ));
            }
            list = list.child(
                row()
                    .items_start()
                    .gap(px(9.))
                    .child(
                        mono(
                            time_label,
                            10.,
                            time_color,
                            FontWeight::NORMAL,
                        ),
                    )
                    .child(meta.flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(paragraph(entry.message.clone(), 11., t.text_2)),
                    ),
            );
        }
    }
    let mut body = col()
        .px(px(16.))
        .pt(px(10.))
        .pb(px(14.))
        .gap(px(8.))
        .child(list);
    if let Some(backup) = backup_section {
        body = body.child(backup);
    }
    body = body.child(paragraph(
        "记录检查（手动 / 自动与结果）、下载开始 / 完成 / 失败、取消或校验失败后的回滚清理、跳过版本、安装前备份与启动安装包；消息写入前经过凭据脱敏，「导出诊断包（JSON）」包含完整更新日志与状态摘要。启动安装包前会备份当前可执行文件，若新版本未成功启动或更新未完成将保留上一版本备份并尝试回滚（UPD-13）。",
        10.5,
        t.text_faint,
    ));
    card(&t)
        .flex_none()
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Refresh, t.text_muted, 14.))
                        .child(bold("更新日志", 12.5, t.text)),
                )
                .child(normal(
                    format!(
                        "最近 {} / {} 条 · 本机保存 · 随诊断包导出",
                        app.update_log.len(),
                        apilogue_storage::UPDATE_LOG_MAX
                    ),
                    11.,
                    t.text_faint,
                )),
        )
        .child(body)
        .into_any_element()
}

fn licenses_card(t: &Tokens) -> AnyElement {
    let mut list = col().flex_none();
    for (name, license) in LICENSE_ROWS {
        list = list.child(
            row()
                .flex_none()
                .h(px(28.))
                .gap(px(10.))
                .items_center()
                .border_t_1()
                .border_color(t.line)
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    mono(name, 11.5, t.text_2, FontWeight::MEDIUM).truncate(),
                ))
                .child(
                    div()
                        .flex_none()
                        .w(px(190.))
                        .child(normal(license, 11., t.text_muted)),
                ),
        );
    }
    card(t)
        .flex_none()
        .px(px(16.))
        .py(px(14.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::File, t.text_muted, 13.))
                .child(semibold("开源许可", 12.5, t.text))
                .child(div().flex_1())
                .child(normal("第三方组件摘要", 10.5, t.text_faint)),
        )
        .child(list)
        .child(normal(
            "Apilogue 使用上述开源组件；各组件以原始许可（MIT / Apache-2.0 / BSD-3-Clause / ISC 等）发布，完整许可文本请查看 Cargo.lock 对应 crate 仓库。项目自身 License 尚未在仓库中声明。",
            10.5,
            t.text_faint,
        ))
        .into_any_element()
}

fn local_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let enabled = app.git_friendly_store;
    let mut content = card(t)
        .flex_none()
        .px(px(16.))
        .py(px(14.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Folder, t.text_muted, 13.))
                .child(semibold("本地数据", 12.5, t.text)),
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
        .child(paragraph(
            "状态 state.json、草稿 draft.json、布局 layout.json 与可选的 git/ 镜像均保存在该目录；可通过 APILOGUE_DATA_DIR 覆盖。",
            10.5,
            t.text_faint,
        ))
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(
            row()
                .id("about-git-store-toggle")
                .items_start()
                .gap(px(9.))
                .p(px(9.))
                .rounded(px(9.))
                .bg(if enabled { t.accent_soft } else { t.panel_2 })
                .border_1()
                .border_color(if enabled { t.accent_line } else { t.line })
                .cursor_pointer()
                .hover(move |s| s.border_color(t.accent_line))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_git_friendly_store(cx)))
                .child(checkbox_box(enabled, t))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(3.))
                        .child(semibold(
                            "Git 友好存储（分文件 JSON 镜像）",
                            11.5,
                            if enabled { t.accent_text } else { t.text },
                        ))
                        .child(paragraph(
                            "开启后每次保存会把集合、环境与全局变量写入 git/ 目录：collections/<id>.json、environments/<id>.json、globals.json 与 manifest.json。输出使用固定 2 空格缩进、字段顺序与结尾换行，便于 git diff；Auth 字面量、Secret 变量、敏感请求头与 URL 查询参数会脱敏，模板保留。",
                            10.,
                            t.text_muted,
                        )),
                ),
        );
    if enabled {
        let git_dir = app.data_dir.join(apilogue_storage::GIT_STORE_DIR);
        content = content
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
                        paragraph(git_dir.display().to_string(), 10.5, t.text_2)
                            .font_family(mono_family())
                            .line_height(relative(1.45)),
                    ),
            );
        if let Some((ok, msg)) = &app.git_store_feedback {
            let (ic, fg, bg) = if *ok {
                (Ic::Check, t.ok_text, t.ok_soft)
            } else {
                (Ic::Alert, t.danger_text, t.danger_soft)
            };
            content = content.child(
                row()
                    .items_start()
                    .gap(px(6.))
                    .p(px(8.))
                    .rounded(px(7.))
                    .bg(bg)
                    .child(icon(ic, fg, 11.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(paragraph(msg.clone(), 10., fg)),
                    ),
            );
        }
        content = content.child(
            row()
                .gap(px(8.))
                .child(
                    button(
                        t,
                        BtnKind::Secondary,
                        Some(Ic::Download),
                        "立即写入镜像",
                        28.,
                        true,
                    )
                    .id("about-git-store-now")
                    .on_click(cx.listener(|this, _, _, cx| this.write_git_store_now(cx))),
                )
                .child(normal("修改集合 / 环境后保存会自动更新", 10., t.text_faint)),
        );
    }
    content.into_any_element()
}

fn diagnostics_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let crash_path = apilogue_storage::crash_log_path(&app.data_dir);
    let crash_len = std::fs::metadata(&crash_path).ok().map(|m| m.len());
    let (status, status_icon, status_color) = match crash_len {
        Some(len) => (
            format!("已记录崩溃日志（{len} 字节）"),
            Ic::Alert,
            t.warn_text,
        ),
        None => ("暂无崩溃日志".to_string(), Ic::Check, t.ok),
    };
    let log_path = crate::diag_log::diag_log_path(&app.data_dir);
    let log_count = crate::diag_log::recent_diag_count();
    card(t)
        .flex_none()
        .px(px(16.))
        .py(px(14.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Shield, t.text_muted, 13.))
                .child(semibold("崩溃与诊断", 12.5, t.text)),
        )
        .child(
            row()
                .gap(px(6.))
                .child(icon(status_icon, status_color, 12.))
                .child(normal(status, 11.5, t.text_2)),
        )
        .child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Layers, t.text_muted, 12.))
                .child(normal(
                    format!("诊断日志 · {log_count} 条（logs/apilogue.log，分级 + 脱敏）"),
                    11.5,
                    t.text_2,
                )),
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
                    paragraph(crash_path.display().to_string(), 10., t.text_2)
                        .font_family(mono_family())
                        .line_height(relative(1.45)),
                ),
        )
        .child(paragraph(
            format!(
                "未捕获异常会写入 crash.log 并在下次启动时弹出提示（自动草稿同时恢复）；诊断日志写入 {}，消息在落盘前脱敏（Authorization / Cookie / URL 凭据 / Query 敏感参数）。诊断报告与诊断包仅包含版本、平台、数据目录、日志、崩溃日志与状态计数，不含令牌 / 密码 / Cookie 值 / 请求体。",
                log_path.display()
            ),
            10.5,
            t.text_faint,
        ))
        .child(
            col()
                .gap(px(6.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Download), "导出诊断报告", 30., true)
                        .id("about-export-diagnostics")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.export_diagnostics_file(window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Package), "导出诊断包（JSON）", 30., true)
                        .id("about-export-diag-package")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.export_diagnostics_package(window, cx)
                        })),
                ),
        )
        .into_any_element()
}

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
            "关于 Apilogue",
            "版本号、构建号、commit、更新通道、检查更新入口与第三方开源许可",
            Some(
                row()
                    .gap(px(8.))
                    .child(
                        button(&t, BtnKind::Secondary, Some(Ic::Info), "欢迎引导", 26., true)
                            .id("about-onboarding-open")
                            .on_click(cx.listener(|this, _, _, cx| this.open_onboarding(cx))),
                    )
                    .child(pill(&t, Tone::Ok, Some(Ic::Shield), "本地优先 · 离线可用"))
                    .into_any_element(),
            ),
        ))
        .child(
            div()
                .id("about-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(
                    row()
                        .items_start()
                        .gap(px(14.))
                        .pb(px(8.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(12.))
                                .child(hero_card(&t))
                                .child(update_channel_card(app, &t, cx))
                                .child(update_log_card(app, &t, cx))
                                .child(licenses_card(&t)),
                        )
                        .child(
                            col()
                                .flex_none()
                                .w(px(330.))
                                .gap(px(12.))
                                .child(build_card(&t))
                                .child(local_card(app, &t, cx))
                                .child(diagnostics_card(app, &t, cx)),
                        ),
                ),
        );
    settings_page(&t, SettingsTab::About, main.into_any_element(), cx)
}
