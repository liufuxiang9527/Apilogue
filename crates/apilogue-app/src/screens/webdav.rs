//! 03 · WebDAV 同步设置

use crate::app::{ApilogueApp, SettingsTab};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;

pub fn render(_app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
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
            "将集合、环境与全局变量同步到自托管的 WebDAV 服务器，不依赖任何云端账号",
            Some(pill(&t, Tone::Ok, Some(Ic::Check), "已同步 · 2 分钟前").into_any_element()),
        ))
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .items_start()
                .gap(px(14.))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(12.))
                        .child(connection_card(&t))
                        .child(scope_card(&t))
                        .child(layout_card(&t))
                        .child(same_format_tip(&t)),
                )
                .child(
                    col()
                        .flex_none()
                        .w(px(382.))
                        .h_full()
                        .gap(px(12.))
                        .child(status_card(&t))
                        .child(caps_card(&t))
                        .child(log_card(&t)),
                ),
        );

    settings_page(&t, SettingsTab::WebDav, main.into_any_element(), cx)
}

fn card_head(t: &Tokens, ic: Ic, title: &'static str, right: &'static str) -> AnyElement {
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

fn input_box(t: &Tokens) -> Div {
    row()
        .h(px(34.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
}

fn field(t: &Tokens, label: &'static str, content: Div) -> Div {
    col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(5.))
        .child(normal(label, 11., t.text_muted))
        .child(content)
}

fn connection_card(t: &Tokens) -> AnyElement {
    card(t)
        .child(card_head(
            t,
            Ic::Cloud,
            "连接配置",
            "凭据加密存储于系统 keyring",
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
                            input_box(t)
                                .child(icon(Ic::Globe, t.text_faint, 13.))
                                .child(mono(
                                    "https://dav.jianguoyun.com/dav/",
                                    11.5,
                                    t.text,
                                    FontWeight::NORMAL,
                                )),
                        ))
                        .child(field(
                            t,
                            "远程目录",
                            input_box(t)
                                .child(icon(Ic::Folder, t.text_faint, 13.))
                                .child(mono("Apilogue/", 11.5, t.text, FontWeight::NORMAL)),
                        )),
                )
                .child(
                    row()
                        .gap(px(12.))
                        .child(field(
                            t,
                            "用户名",
                            input_box(t).child(normal("await_liu@example.com", 12., t.text)),
                        ))
                        .child(field(
                            t,
                            "密码 / 应用专用密码",
                            input_box(t)
                                .child(mono("••••••••••••••", 12., t.text, FontWeight::NORMAL))
                                .child(div().flex_1())
                                .child(icon(Ic::Lock, t.text_faint, 13.))
                                .child(icon(Ic::EyeOff, t.text_faint, 13.)),
                        )),
                )
                .child(
                    row()
                        .mx(px(0.))
                        .mt(px(2.))
                        .px(px(10.))
                        .py(px(9.))
                        .gap(px(8.))
                        .rounded(px(9.))
                        .bg(t.ok_soft)
                        .border_1()
                        .border_color(t.accent_line)
                        .child(icon(Ic::Check, t.ok, 15.))
                        .child(semibold("连接成功", 12., t.ok_text))
                        .child(normal("坚果云 WebDAV · 86 ms · 支持 ETag / If-Match", 11., t.text_muted))
                        .child(div().flex_1())
                        .child(button(t, BtnKind::Secondary, Some(Ic::Refresh), "测试连接", 26., true)),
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

fn opt_on(t: &Tokens, label: &'static str, count: &'static str) -> Div {
    row()
        .flex_none()
        .h(px(30.))
        .px(px(10.))
        .gap(px(7.))
        .rounded(px(8.))
        .bg(t.accent_soft)
        .border_1()
        .border_color(t.accent_line)
        .child(check_on(t))
        .child(normal(label, 12., t.text))
        .child(mono(count, 10., t.accent_text, FontWeight::MEDIUM))
}

fn opt_off(t: &Tokens, label: &'static str, hint: Option<&'static str>) -> Div {
    let mut el = row()
        .flex_none()
        .h(px(30.))
        .px(px(10.))
        .gap(px(7.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .opacity(0.68)
        .child(check_off(t))
        .child(normal(label, 12., t.text_muted));
    if let Some(hint) = hint {
        el = el.child(txt(hint, 10., t.text_faint, FontWeight::MEDIUM));
    }
    el
}

fn scope_card(t: &Tokens) -> AnyElement {
    let seg_item = |ic: Option<Ic>, label: &'static str, active: bool| -> AnyElement {
        let mut el = row()
            .flex_1()
            .h_full()
            .justify_center()
            .gap(px(5.))
            .rounded(px(6.))
            .child(if active {
                semibold(label, 11.5, t.text)
            } else {
                normal(label, 11.5, t.text_muted)
            })
            .into_any_element();
        if let Some(ic) = ic {
            el = row()
                .flex_1()
                .h_full()
                .justify_center()
                .gap(px(5.))
                .rounded(px(6.))
                .bg(t.panel_3)
                .child(icon(ic, t.text, 11.))
                .child(semibold(label, 11.5, t.text))
                .into_any_element();
        }
        el
    };
    let _ = seg_item;

    let dir_on = row()
        .flex_1()
        .h_full()
        .justify_center()
        .gap(px(5.))
        .rounded(px(6.))
        .bg(t.panel_3)
        .child(icon(Ic::Refresh, t.text, 11.))
        .child(semibold("双向同步", 11.5, t.text));

    let dirs = row()
        .h(px(34.))
        .p(px(3.))
        .gap(px(2.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(dir_on)
        .child(row().flex_1().h_full().justify_center().child(normal("仅上传", 11.5, t.text_muted)))
        .child(row().flex_1().h_full().justify_center().child(normal("仅下载", 11.5, t.text_muted)));

    card(t)
        .child(card_head(
            t,
            Ic::Layers,
            "同步范围与策略",
            "保存后下次同步生效",
        ))
        .child(
            row()
                .flex_wrap()
                .gap(px(8.))
                .px(px(16.))
                .pt(px(10.))
                .child(opt_on(t, "集合", "5"))
                .child(opt_on(t, "环境", "3"))
                .child(opt_on(t, "全局变量", "6"))
                .child(opt_off(t, "历史记录", Some("默认不同步")))
                .child(opt_off(t, "应用设置", None)),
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
                        .child(dirs),
                )
                .child(
                    col()
                        .flex_1()
                        .gap(px(5.))
                        .child(normal("冲突时", 11., t.text_muted))
                        .child(
                            row()
                                .h(px(34.))
                                .px(px(10.))
                                .justify_between()
                                .rounded(px(8.))
                                .bg(t.input)
                                .border_1()
                                .border_color(t.line)
                                .child(normal("保留较新版本", 12., t.text))
                                .child(icon(Ic::ChevDown, t.text_faint, 13.)),
                        ),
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
                    div().flex_1().child(paragraph(
                        "覆盖前会校验 ETag 与内容哈希，冲突不会静默覆盖；正在编辑的未保存草稿受保护，同步后已打开的标签页会提示刷新。",
                        11.,
                        t.text_muted,
                    )),
                ),
        )
        .into_any_element()
}

fn tree_line(parts: Vec<(String, Rgba, bool)>) -> AnyElement {
    // (text, color, bold)
    let mut r = row().h(px(21.));
    for (text, color, bold_flag) in parts {
        r = r.child(mono(
            text,
            if bold_flag { 11.5 } else { 11.5 },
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
            ("      # 版本号 · 校验和 · 设备标识".into(), faint, false),
        ]))
        .child(tree_line(vec![
            ("├─ ".into(), faint, false),
            ("collections/".into(), t.text_2, false),
            ("       # 用户服务.json · 订单服务.json · …".into(), faint, false),
        ]))
        .child(tree_line(vec![
            ("├─ ".into(), faint, false),
            ("environments/".into(), t.text_2, false),
            ("      # 开发环境.json · 预发布环境.json · …".into(), faint, false),
        ]))
        .child(tree_line(vec![
            ("└─ ".into(), faint, false),
            ("globals.json".into(), t.accent_text, true),
            ("       # 全局变量（凭据默认剔除）".into(), faint, false),
        ]));

    card(t)
        .child(card_head(t, Ic::Folder, "远端目录布局", "与配置数据包同构"))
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
                .gap(px(2.))
                .child(semibold("与配置数据包同构", 12., t.text))
                .child(paragraph(
                    "导出配置数据包等同于下载一份相同的目录快照；每次同步前自动在本地保留备份，可随时回滚到上一次同步状态。",
                    11.,
                    t.text_muted,
                )),
        )
        .into_any_element()
}

fn status_card(t: &Tokens) -> AnyElement {
    let stat = |num: &'static str, label: &'static str, color: Rgba, first: bool| -> AnyElement {
        let mut el = col().flex_1().items_center().py(px(8.));
        if !first {
            el = el.border_l_1().border_color(t.line);
        }
        el.child(mono(num, 16., color, FontWeight::BOLD))
            .child(div().mt(px(1.)).child(normal(label, 10.5, t.text_faint)))
            .into_any_element()
    };

    card(t)
        .child(card_head(t, Ic::Cloud, "同步状态", "坚果云"))
        .child(
            col().px(px(16.)).pt(px(2.)).pb(px(14.)).child(
                row()
                    .pb(px(12.))
                    .gap(px(13.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(56.))
                            .rounded(px(28.))
                            .bg(t.accent_soft)
                            .border_1()
                            .border_color(t.accent_line)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(Ic::Check, t.accent_text, 24.)),
                    )
                    .child(
                        col()
                            .gap(px(3.))
                            .child(bold("已同步", 16., t.text))
                            .child(normal("上次同步：今天 14:32 · 耗时 1.2 s", 11.5, t.text_muted)),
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
                    .child(stat("2", "新增", t.ok_text, true))
                    .child(stat("5", "更新", t.text, false))
                    .child(stat("0", "冲突", t.text, false)),
            )
            .child(
                row()
                    .mt(px(12.))
                    .gap(px(8.))
                    .child(button(t, BtnKind::Primary, Some(Ic::Refresh), "立即同步", 34., false).flex_1())
                    .child(button(t, BtnKind::Secondary, None, "保存配置", 34., false).flex_1()),
            ),
        )
        .into_any_element()
}

fn caps_card(t: &Tokens) -> AnyElement {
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

    card(t)
        .child(card_head(t, Ic::Shield, "服务器能力", "自动探测 · 坚果云"))
        .child(
            row()
                .flex_wrap()
                .gap(px(6.))
                .px(px(16.))
                .pt(px(9.))
                .pb(px(14.))
                .child(cap("ETag"))
                .child(cap("If-Match"))
                .child(cap("MKCOL"))
                .child(cap("PROPFIND"))
                .child(cap("Basic Auth"))
                .child(cap("MOVE")),
        )
        .into_any_element()
}

fn log_card(t: &Tokens) -> AnyElement {
    struct LogLine {
        time: &'static str,
        level: &'static str,
        level_color: Rgba,
        msg: &'static str,
        bright: bool,
    }
    let faint = t.text_faint;
    let lines = [
        LogLine { time: "14:32:07", level: "✓", level_color: t.ok, msg: "同步完成 · 新增 2 · 更新 5 · 冲突 0 · 1.2 s", bright: true },
        LogLine { time: "14:32:06", level: "↑", level_color: t.m_put, msg: "PUT collections/用户服务.json（If-Match）", bright: true },
        LogLine { time: "14:32:05", level: "↓", level_color: t.m_patch, msg: "GET environments/开发环境.json", bright: true },
        LogLine { time: "14:32:05", level: "→", level_color: faint, msg: "PROPFIND Apilogue/ · 24 项", bright: true },
        LogLine { time: "14:20:31", level: "✓", level_color: t.ok, msg: "连接测试通过 · 86 ms", bright: false },
        LogLine { time: "14:20:18", level: "!", level_color: faint, msg: "冲突已按「保留较新版本」处理 1 项", bright: false },
        LogLine { time: "13:58:02", level: "✓", level_color: t.ok, msg: "手动同步完成 · 新增 0 · 更新 3 · 冲突 0", bright: false },
        LogLine { time: "13:58:01", level: "↓", level_color: t.m_patch, msg: "GET manifest.json", bright: false },
        LogLine { time: "13:58:00", level: "→", level_color: faint, msg: "PROPFIND Apilogue/ · 21 项", bright: false },
    ];

    let mut body = col().px(px(12.)).pt(px(8.)).pb(px(10.));
    for l in lines {
        let msg_color = if l.bright { t.text_2 } else { t.text_faint };
        body = body.child(
            row()
                .h(px(21.))
                .gap(px(8.))
                .child(mono(l.time, 11., faint, FontWeight::NORMAL))
                .child(div().w(px(12.)).flex().justify_center().child(mono(l.level, 11., l.level_color, FontWeight::BOLD)))
                .child(mono(l.msg, 11., msg_color, FontWeight::NORMAL)),
        );
    }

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
                .child(
                    row()
                        .gap(px(4.))
                        .child(icon(Ic::Download, t.accent_text, 11.))
                        .child(normal("导出诊断", 11., t.accent_text)),
                ),
        )
        .child(body)
        .into_any_element()
}
