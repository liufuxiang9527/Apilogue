//! 06 · 在线更新弹窗（M16：真实检查 / 下载 / 校验状态）
//!
//! Covers UPD-02 ~ UPD-10: version check result, Markdown release notes,
//! security badge, streaming download progress, SHA-256 + Ed25519 verification,
//! skip version, retry and launching / revealing the verified installer.

use crate::app::{ApilogueApp, UpdatePhase, APP_VERSION};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::parse_markdown;
use gpui_kit::*;
use crate::scale::px;

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn short_hash(sha: &str) -> String {
    if sha.len() >= 16 {
        format!("{}…{}", &sha[..8], &sha[sha.len() - 4..])
    } else {
        sha.to_string()
    }
}

fn info_box(_t: &Tokens, icon_v: Ic, fg: Rgba, bg: Rgba, border: Rgba, text: String) -> AnyElement {
    row()
        .items_start()
        .w_full()
        .gap(px(8.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(icon(icon_v, fg, 14.))
        .child(div().flex_1().min_w(px(0.)).child(paragraph(text, 11.5, fg)))
        .into_any_element()
}

fn meta_chip(t: &Tokens, label: String, mono_value: bool) -> AnyElement {
    row()
        .flex_none()
        .px(px(7.))
        .py(px(3.))
        .rounded(px(6.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(if mono_value {
            mono(label, 10.5, t.text_muted, FontWeight::MEDIUM).into_any_element()
        } else {
            normal(label, 10.5, t.text_muted).into_any_element()
        })
        .into_any_element()
}

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let phase = app.update_phase.clone();
    let busy = phase.is_busy();

    let close = |this: &mut ApilogueApp, _: &ClickEvent, _: &mut Window, cx: &mut Context<ApilogueApp>| {
        this.show_update = false;
        cx.notify();
    };

    let (ico_ic, ico_fg, ico_bg, ico_border, kicker, title) = match &phase {
        UpdatePhase::Idle => (
            Ic::Download,
            t.accent_text,
            t.accent_soft,
            t.accent_line,
            "在线更新",
            "检查更新".to_string(),
        ),
        UpdatePhase::Checking => (
            Ic::Refresh,
            t.accent_text,
            t.accent_soft,
            t.accent_line,
            "在线更新 · 正在请求清单",
            "正在检查更新…".to_string(),
        ),
        UpdatePhase::Available { manifest, skipped } => (
            Ic::Download,
            t.accent_text,
            t.accent_soft,
            t.accent_line,
            if manifest.security {
                "在线更新 · 安全更新"
            } else {
                "在线更新 · 发现新版本"
            },
            if *skipped {
                format!("已跳过的版本 v{}", manifest.version)
            } else {
                format!("发现新版本 v{}", manifest.version)
            },
        ),
        UpdatePhase::Skipped { manifest } => (
            Ic::Info,
            t.text_muted,
            t.panel_2,
            t.line,
            "在线更新 · 已跳过",
            format!("已跳过 v{}", manifest.version),
        ),
        UpdatePhase::UpToDate { .. } => (
            Ic::Check,
            t.ok_text,
            t.ok_soft,
            t.accent_line,
            "在线更新",
            "当前已是最新版本".to_string(),
        ),
        UpdatePhase::Downloading { manifest, .. } => (
            Ic::Download,
            t.accent_text,
            t.accent_soft,
            t.accent_line,
            "在线更新 · 下载中",
            format!("正在下载 v{}…", manifest.version),
        ),
        UpdatePhase::Downloaded { manifest, .. } => (
            Ic::Check,
            t.ok_text,
            t.ok_soft,
            t.line,
            "在线更新 · 校验通过",
            format!("v{} 已下载并通过校验", manifest.version),
        ),
        UpdatePhase::Error { .. } => (
            Ic::Alert,
            t.danger_text,
            t.danger_soft,
            t.danger,
            "在线更新 · 失败",
            "检查 / 下载更新失败".to_string(),
        ),
        UpdatePhase::Rollout { manifest, .. } => (
            Ic::Clock,
            t.accent_text,
            t.accent_soft,
            t.accent_line,
            "在线更新 · 灰度发布",
            format!("v{} 正在灰度发布", manifest.version),
        ),
    };

    let ico = div()
        .flex_none()
        .size(px(48.))
        .rounded(px(13.))
        .bg(ico_bg)
        .border_1()
        .border_color(ico_border)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(ico_ic, ico_fg, 22.));

    let mut meta_parts = vec![format!("当前版本 v{APP_VERSION}"), format!("通道 {}", app.update_channel.label())];
    if let Some(manifest) = phase.manifest() {
        let mut latest = format!("最新 v{}", manifest.version);
        if !manifest.release_date.trim().is_empty() {
            latest.push_str(&format!(" · 发布于 {}", manifest.release_date.trim()));
        }
        if manifest.size > 0 {
            latest.push_str(&format!(" · {}", format_bytes(manifest.size)));
        }
        meta_parts.push(latest);
    } else if let UpdatePhase::UpToDate { latest, .. } = &phase {
        meta_parts.push(format!("清单版本 v{latest}"));
    }

    let top = row()
        .items_start()
        .px(px(24.))
        .pt(px(22.))
        .gap(px(14.))
        .child(ico)
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .child(txt(kicker, 10.5, ico_fg, FontWeight::BOLD))
                .child(div().mt(px(4.)).child(bold(title, 20., t.text)))
                .child(
                    div().mt(px(5.)).child(paragraph(
                        meta_parts.join(" · "),
                        11.5,
                        t.text_muted,
                    )),
                ),
        )
        .child(
            button(&t, BtnKind::Secondary, Some(Ic::Upload), "导入离线更新包", 28., false)
                .id("update-import-offline")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.import_offline_update_package(window, cx);
                })),
        )
        .child(
            icon_btn(Ic::Close, t.text_muted, 13., 28., t.panel_2)
                .id("update-close")
                .on_click(cx.listener(close)),
        );

    /* ----------------------------- dynamic body ----------------------------- */

    let mut body = col().px(px(24.)).pt(px(16.)).gap(px(10.));

    match &phase {
        UpdatePhase::Idle => {
            body = body
                .child(info_box(
                    &t,
                    Ic::Info,
                    t.text_muted,
                    t.panel_2,
                    t.line,
                    format!(
                        "将读取 {} 通道的 latest.json 清单并比较 SemVer；更新请求会遵循全局代理 / PAC / TLS 设置。",
                        app.update_channel.label()
                    ),
                ))
                .child(normal(
                    "提示：更新源、镜像源、自动检查间隔与已跳过版本可在「关于 Apilogue」配置。",
                    11.,
                    t.text_faint,
                ));
        }
        UpdatePhase::Checking => {
            body = body
                .child(info_box(
                    &t,
                    Ic::Refresh,
                    t.accent_text,
                    t.accent_soft,
                    t.accent_line,
                    format!(
                        "正在获取 {} 通道的 latest.json 并校验版本与通道一致性…",
                        app.update_channel.label()
                    ),
                ))
                .child(normal(
                    "请求超时 15 秒；失败时不会修改本地数据。",
                    11.,
                    t.text_faint,
                ));
        }
        UpdatePhase::Available { manifest, skipped } => {
            if *skipped {
                body = body.child(info_box(
                    &t,
                    Ic::Info,
                    t.warn_text,
                    t.warn_soft,
                    t.warn,
                    format!(
                        "v{} 此前已被跳过；你仍可手动下载，或在关于页清除跳过记录。",
                        manifest.version
                    ),
                ));
            }
            if manifest.security {
                body = body.child(info_box(
                    &t,
                    Ic::Alert,
                    t.danger_text,
                    t.danger_soft,
                    t.danger,
                    "这是一次安全更新，建议尽快安装以修复已披露的问题。".to_string(),
                ));
            }

            let facts = row()
                .flex_wrap()
                .gap(px(6.))
                .child(meta_chip(&t, format!("版本 v{}", manifest.version), true))
                .child(meta_chip(
                    &t,
                    if manifest.release_date.trim().is_empty() {
                        "发布日期未提供".to_string()
                    } else {
                        format!("发布日期 {}", manifest.release_date.trim())
                    },
                    false,
                ))
                .child(meta_chip(
                    &t,
                    if manifest.size > 0 {
                        format!("安装包 {}", format_bytes(manifest.size))
                    } else {
                        "安装包大小未提供".to_string()
                    },
                    false,
                ))
                .child(meta_chip(
                    &t,
                    format!("SHA-256 {}", short_hash(&manifest.sha256)),
                    true,
                ));
            body = body.child(facts);

            // I18N-14: prefer English release notes when present for en-US.
            let notes_text = if crate::i18n::current_language() == crate::i18n::Language::EnUs
                && !manifest.notes_en.trim().is_empty()
            {
                manifest.notes_en.trim()
            } else {
                manifest.notes.trim()
            };
            let notes_blocks = parse_markdown(notes_text);
            let notes_content: AnyElement = if notes_text.is_empty() {
                normal("此次发布未提供更新说明。", 12., t.text_faint).into_any_element()
            } else {
                crate::screens::workspace::markdown_preview(&t, &notes_blocks)
            };
            body = body.child(
                col()
                    .w_full()
                    .rounded(px(11.))
                    .bg(t.bg)
                    .border_1()
                    .border_color(t.line)
                    .overflow_hidden()
                    .child(
                        row()
                            .justify_between()
                            .px(px(14.))
                            .pt(px(11.))
                            .pb(px(6.))
                            .child(normal("本次更新 · 发布说明", 11., t.text_muted))
                            .child(normal(
                                format!("Markdown · {} 字", notes_text.chars().count()),
                                10.5,
                                t.text_faint,
                            )),
                    )
                    .child(
                        div()
                            .id("update-notes-scroll")
                            .max_h(px(250.))
                            .overflow_y_scroll()
                            .px(px(14.))
                            .pb(px(12.))
                            .child(notes_content),
                    ),
            );
            body = body.child(
                row()
                    .items_center()
                    .gap(px(7.))
                    .px(px(2.))
                    .child(icon(Ic::Shield, t.ok, 13.))
                    .child(normal(
                        "下载完成后强制校验 SHA-256 与 Ed25519 签名，失败自动删除临时文件",
                        11.5,
                        t.text_muted,
                    )),
            );
        }
        UpdatePhase::Skipped { manifest } => {
            body = body.child(info_box(
                &t,
                Ic::Info,
                t.text_muted,
                t.panel_2,
                t.line,
                format!(
                    "v{} 已加入跳过列表：自动检查不再弹出提醒，后续新版本仍会正常提示。",
                    manifest.version
                ),
            ));
        }
        UpdatePhase::UpToDate { current, latest } => {
            body = body
                .child(info_box(
                    &t,
                    Ic::Check,
                    t.ok_text,
                    t.ok_soft,
                    t.accent_line,
                    format!("当前版本 v{current} 已是最新（清单版本 v{latest}）。"),
                ))
                .child(normal(
                    format!(
                        "最近检查时间：{} UTC · 通道：{}",
                        if app.update_last_check_ms > 0 {
                            format!("{}", crate::app::format_backup_stamp(app.update_last_check_ms))
                        } else {
                            "尚未检查".to_string()
                        },
                        app.update_channel.label()
                    ),
                    11.,
                    t.text_faint,
                ));
        }
        UpdatePhase::Downloading {
            manifest,
            downloaded,
            total,
            speed_bps,
            dest,
            ..
        } => {
            let pct = match total {
                Some(total) if *total > 0 => {
                    (*downloaded).saturating_mul(100) / (*total).max(1)
                }
                _ => 0,
            }
            .min(100);
            let width = 592.0 * (pct as f32 / 100.0);
            let dl_line = row()
                .justify_between()
                .child(normal(format!("正在下载 v{}…", manifest.version), 12., t.text_2))
                .child(
                    row()
                        .gap(px(8.))
                        .child(mono(format!("{pct}%"), 12., t.accent_text, FontWeight::BOLD))
                        .child(mono(
                            match total {
                                Some(total) if *total > 0 => format!(
                                    "{} / {} · {}/s",
                                    format_bytes(*downloaded),
                                    format_bytes(*total),
                                    format_bytes(*speed_bps)
                                ),
                                _ => format!("{} · {}/s", format_bytes(*downloaded), format_bytes(*speed_bps)),
                            },
                            11.,
                            t.text_muted,
                            FontWeight::NORMAL,
                        )),
                );
            let dl_bar = div()
                .mt(px(7.))
                .h(px(8.))
                .w_full()
                .rounded(px(4.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(
                    div()
                        .w(px(width.max(if *downloaded > 0 { 4.0 } else { 0.0 })))
                        .h_full()
                        .rounded(px(4.))
                        .bg(t.accent),
                );
            let remaining = match (total, *speed_bps) {
                (Some(total), speed) if *total > *downloaded && speed > 0 => {
                    format!(
                        "预计剩余约 {} 秒",
                        ((total - downloaded) / speed).max(1)
                    )
                }
                _ => "正在估算剩余时间".to_string(),
            };
            body = body
                .child(
                    col()
                        .w_full()
                        .rounded(px(11.))
                        .bg(t.bg)
                        .border_1()
                        .border_color(t.line)
                        .p(px(14.))
                        .child(dl_line)
                        .child(dl_bar),
                )
                .child(
                    row()
                        .justify_between()
                        .child(
                            row()
                                .gap(px(5.))
                                .child(icon(Ic::Info, t.text_faint, 12.))
                                .child(normal(remaining, 11., t.text_faint)),
                        )
                        .child(paragraph(
                            dest.parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default(),
                            10.5,
                            t.text_faint,
                        )),
                )
                .child(normal(
                    "下载在后台线程进行，可随时取消；点击「关闭」不会中断下载，状态栏会继续显示进度。",
                    11.,
                    t.text_faint,
                ));
        }
        UpdatePhase::Rollout {
            manifest,
            percentage,
            bucket,
        } => {
            let install_short: String = app.install_id.chars().take(12).collect();
            body = body
                .child(info_box(
                    &t,
                    Ic::Info,
                    t.accent_text,
                    t.accent_soft,
                    t.accent_line,
                    format!(
                        "v{} 正在按比例灰度推送：当前阶段 {}%，本机分桶 {}/100 未命中，因此暂不提示下载。灰度比例提升后可点击「重新检查」；显式导入离线更新包不受灰度限制。",
                        manifest.version, percentage, bucket
                    ),
                ))
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(6.))
                        .child(meta_chip(&t, format!("版本 v{}", manifest.version), true))
                        .child(meta_chip(
                            &t,
                            format!("灰度比例 {percentage}%"),
                            false,
                        ))
                        .child(meta_chip(
                            &t,
                            format!("本机分桶 {bucket}/100"),
                            false,
                        ))
                        .child(meta_chip(
                            &t,
                            format!("通道 {}", app.update_channel.label()),
                            false,
                        ))
                        .child(meta_chip(
                            &t,
                            format!("安装实例 {install_short}…"),
                            false,
                        )),
                )
                .child(paragraph(
                    "灰度发布按安装实例稳定分桶：同一设备在相同版本与 salt 下结果固定；调整清单 rollout.percentage 或 salt 可推进后续批次。当前设备未命中时不会自动下载或提示安装。",
                    10.5,
                    t.text_faint,
                ));
        }
        UpdatePhase::Downloaded {
            manifest,
            path,
            bytes,
            sha256,
        } => {
            body = body
                .child(info_box(
                    &t,
                    Ic::Check,
                    t.ok_text,
                    t.ok_soft,
                    t.accent_line,
                    format!(
                        "v{} 更新包已通过 SHA-256 与 Ed25519 签名校验，可运行安装包并按提示完成更新。",
                        manifest.version
                    ),
                ))
                .child(
                    col()
                        .w_full()
                        .gap(px(5.))
                        .p(px(10.))
                        .rounded(px(9.))
                        .bg(t.bg_2)
                        .border_1()
                        .border_color(t.line)
                        .child(paragraph(path.display().to_string(), 11., t.text_2).font_family(mono_family()))
                        .child(
                            row()
                                .flex_wrap()
                                .gap(px(6.))
                                .child(meta_chip(&t, format!("大小 {}", format_bytes(*bytes)), false))
                                .child(meta_chip(&t, format!("SHA-256 {}", short_hash(sha256)), true))
                                .child(meta_chip(&t, "签名 Ed25519 · 已通过".into(), false)),
                        ),
                )
                .child(info_box(
                    &t,
                    Ic::Info,
                    t.text_muted,
                    t.panel_2,
                    t.line,
                    if cfg!(target_os = "macos") {
                        "macOS 更新包未做 Apple 代码签名与公证：打开 ZIP 后如遇 Gatekeeper 提示需手动放行。安装完成后重启 Apilogue，标签页与未保存草稿会自动恢复。".to_string()
                    } else if cfg!(windows) {
                        "Windows 将运行下载的 EXE / MSI 安装包；安装完成后重启 Apilogue，标签页与未保存草稿会自动恢复。".to_string()
                    } else {
                        "Linux 将提示手动安装 AppImage / 包管理器安装；安装完成后重启 Apilogue，标签页与未保存草稿会自动恢复。".to_string()
                    },
                ));
        }
        UpdatePhase::Error { message, manifest } => {
            body = body.child(info_box(
                &t,
                Ic::Alert,
                t.danger_text,
                t.danger_soft,
                t.danger,
                message.clone(),
            ));
            body = body.child(normal(
                if manifest.is_some() {
                    "校验失败的临时文件已被删除；可重试下载或检查网络 / 镜像源设置。"
                } else {
                    "可检查网络、自定义清单 URL、镜像源与全局代理 / CA 设置后重试；任何失败都不会影响当前安装与本地数据。"
                },
                11.,
                t.text_faint,
            ));
        }
    }

    /* ----------------------------- footer ----------------------------- */

    let mut foot = row().items_center().px(px(24.)).pt(px(16.)).pb(px(18.)).gap(px(8.));

    match &phase {
        UpdatePhase::Available { manifest, skipped } => {
            if *skipped {
                foot = foot.child(
                    div()
                        .id("update-clear-skip")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.clear_skipped_update_version(cx)))
                        .child(normal("清除跳过记录", 12., t.text_muted)),
                );
            } else {
                let version = manifest.version.clone();
                foot = foot.child(
                    div()
                        .id("update-skip")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.skip_update_version(version.clone(), cx)
                        }))
                        .child(normal("跳过此版本", 12., t.text_muted)),
                );
            }
            foot = foot
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Ghost, None, "稍后", 34., false)
                        .id("update-later")
                        .on_click(cx.listener(close)),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Download), "下载并校验", 34., false)
                        .id("update-download")
                        .on_click(cx.listener(|this, _, _, cx| this.start_update_download(cx))),
                );
        }
        UpdatePhase::Downloading { .. } => {
            foot = foot
                .child(normal("下载在后台进行", 10.5, t.text_faint))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::DangerSoft, None, "取消下载", 34., false)
                        .id("update-cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_update_download(cx))),
                )
                .child(
                    button(&t, BtnKind::Secondary, None, "后台运行", 34., false)
                        .id("update-bg")
                        .on_click(cx.listener(close)),
                );
        }
        UpdatePhase::Downloaded { .. } => {
            foot = foot
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Ghost, None, "稍后", 34., false)
                        .id("update-later")
                        .on_click(cx.listener(close)),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Folder), "打开所在文件夹", 34., false)
                        .id("update-reveal")
                        .on_click(cx.listener(|this, _, _, cx| this.reveal_downloaded_update(cx))),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Play), "运行安装包", 34., false)
                        .id("update-run")
                        .on_click(cx.listener(|this, _, _, cx| this.run_downloaded_update(cx))),
                );
        }
        UpdatePhase::Rollout { .. } => {
            foot = foot
                .child(normal("未命中灰度不会下载安装包", 10.5, t.text_faint))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Secondary, None, "关闭", 34., false)
                        .id("update-close-btn")
                        .on_click(cx.listener(close)),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Refresh), "重新检查", 34., false)
                        .id("update-recheck")
                        .on_click(cx.listener(|this, _, _, cx| this.check_for_update(true, cx))),
                );
        }
        UpdatePhase::Error { manifest, .. } => {
            foot = foot.child(div().flex_1());
            if manifest.is_some() {
                foot = foot
                    .child(
                        button(&t, BtnKind::Secondary, Some(Ic::Refresh), "重新检查", 34., false)
                            .id("update-recheck")
                            .on_click(cx.listener(|this, _, _, cx| this.check_for_update(true, cx))),
                    )
                    .child(
                        button(&t, BtnKind::Primary, Some(Ic::Download), "重试下载", 34., false)
                            .id("update-retry-download")
                            .on_click(cx.listener(|this, _, _, cx| this.start_update_download(cx))),
                    );
            } else {
                foot = foot.child(
                    button(&t, BtnKind::Primary, Some(Ic::Refresh), "重新检查", 34., false)
                        .id("update-recheck")
                        .on_click(cx.listener(|this, _, _, cx| this.check_for_update(true, cx))),
                );
            }
        }
        UpdatePhase::Skipped { .. } => {
            foot = foot
                .child(
                    div()
                        .id("update-clear-skip")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.clear_skipped_update_version(cx)))
                        .child(normal("清除跳过记录", 12., t.text_muted)),
                )
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Primary, None, "关闭", 34., false)
                        .id("update-close-btn")
                        .on_click(cx.listener(close)),
                );
        }
        UpdatePhase::UpToDate { .. } => {
            foot = foot
                .child(normal("可随时重新检查", 10.5, t.text_faint))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Refresh), "重新检查", 34., false)
                        .id("update-recheck")
                        .on_click(cx.listener(|this, _, _, cx| this.check_for_update(true, cx))),
                );
        }
        UpdatePhase::Idle => {
            foot = foot.child(div().flex_1()).child(
                button(&t, BtnKind::Primary, Some(Ic::Refresh), "检查更新", 34., false)
                    .id("update-recheck")
                    .on_click(cx.listener(|this, _, _, cx| this.check_for_update(true, cx))),
            );
        }
        UpdatePhase::Checking => {
            foot = foot
                .child(normal(
                    if busy { "操作进行中，请稍候…" } else { "" },
                    10.5,
                    t.text_faint,
                ))
                .child(div().flex_1())
                .child(
                    button(&t, BtnKind::Secondary, None, "关闭", 34., false)
                        .id("update-close-btn")
                        .on_click(cx.listener(close)),
                );
        }
    }

    let modal = col()
        .id("update-modal")
        .w(px(640.))
        .max_w(px(720.))
        .rounded(px(16.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line_2)
        .overflow_hidden()
        .shadow(vec![BoxShadow {
            color: rgba(0x000000b3).into(),
            offset: point(px(0.), px(30.)),
            blur_radius: px(70.),
            spread_radius: px(0.),
            inset: false,
        }])
        .child(top)
        .child(body)
        .child(foot);

    div()
        .id("update-backdrop")
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if t.is_dark { rgba(0x040912a8) } else { rgba(0x0f172a80) })
        .child(modal)
        .into_any_element()
}
