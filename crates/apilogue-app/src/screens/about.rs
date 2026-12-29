//! 设置 · 关于 Apilogue（版本、构建信息、更新通道与第三方开源许可，UX-16）

use crate::app::{
    ApilogueApp, SettingsTab, UpdateChannel, APP_BRANCH, APP_BUILD_NUMBER, APP_BUILT_AT_RAW,
    APP_COMMIT, APP_VERSION,
};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

const LICENSE_ROWS: [(&str, &str); 8] = [
    ("gpui / gpui-kit", "MIT / Apache-2.0"),
    ("reqwest / hyper / tokio", "MIT / Apache-2.0"),
    ("rquickjs / QuickJS", "MIT"),
    ("serde / serde_json / serde_yaml", "MIT / Apache-2.0"),
    ("flate2 / brotli / zstd", "MIT / Apache-2.0 / BSD-3-Clause"),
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
    card(t)
        .flex_none()
        .px(px(16.))
        .py(px(14.))
        .gap(px(10.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Download, t.text_muted, 13.))
                .child(semibold("更新通道", 12.5, t.text))
                .child(div().flex_1())
                .child(button(t, BtnKind::Primary, Some(Ic::Refresh), "检查更新", 30., true)
                    .id("about-check-update")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_update = true;
                        cx.notify();
                    }))),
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
        .child(chips)
        .child(normal(
            "更新检查为手动入口：点击「检查更新」打开在线更新弹窗（当前构建演示本地更新体验，不执行后台下载）。",
            10.5,
            t.text_faint,
        ))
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
            "未捕获异常会写入 crash.log 并在下次启动时弹出提示（自动草稿同时恢复）；诊断报告仅包含版本、平台、数据目录与崩溃日志，不含令牌 / 密码 / Cookie 值 / 请求体。",
            10.5,
            t.text_faint,
        ))
        .child(
            button(&t, BtnKind::Secondary, Some(Ic::Download), "导出诊断报告", 30., true)
                .id("about-export-diagnostics")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.export_diagnostics_file(window, cx)
                })),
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
