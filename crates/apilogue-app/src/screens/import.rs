//! 05 · 导入与迁移（Postman 兼容性预览）

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;

pub fn render(_app: &ApilogueApp, t: &Tokens, _cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let head = row()
        .flex_none()
        .items_start()
        .mb(px(12.))
        .child(
            col()
                .child(bold("导入与迁移", 18., t.text))
                .child(
                    div().mt(px(4.)).child(normal(
                        "从 Postman、配置数据包或 cURL 导入；导入前先查看内容与兼容性，确认后才会写入本地数据",
                        12.,
                        t.text_muted,
                    )),
                ),
        )
        .child(div().flex_1())
        .child(button(&t, BtnKind::Ghost, Some(Ic::History), "导入历史", 28., true));

    let body = row()
        .flex_1()
        .min_h(px(0.))
        .items_start()
        .gap(px(14.))
        .child(dialog_card(&t))
        .child(aside(&t));

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .px(px(22.))
        .pt(px(16.))
        .pb(px(14.))
        .overflow_hidden()
        .child(head)
        .child(body)
        .into_any_element()
}

fn step_done(t: &Tokens, label: &'static str) -> AnyElement {
    row()
        .flex_none()
        .gap(px(7.))
        .child(
            div()
                .size(px(20.))
                .rounded(px(10.))
                .bg(t.accent_soft)
                .border_1()
                .border_color(t.accent_line)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.accent_text, 10.)),
        )
        .child(normal(label, 12., t.text_muted))
        .into_any_element()
}

fn step(t: &Tokens, n: &'static str, label: &'static str, active: bool) -> AnyElement {
    let (fg, bg, border) = if active {
        (t.on_accent, t.accent, t.accent)
    } else {
        (t.text_muted, t.panel, t.line_2)
    };
    row()
        .flex_none()
        .gap(px(7.))
        .child(
            div()
                .size(px(20.))
                .rounded(px(10.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .flex()
                .items_center()
                .justify_center()
                .child(mono(n, 10., fg, FontWeight::SEMIBOLD)),
        )
        .child(txt(
            label,
            12.,
            if active { t.text } else { t.text_faint },
            if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
        ))
        .into_any_element()
}

fn stepper(t: &Tokens) -> AnyElement {
    let line = || div().flex_1().h(px(1.)).bg(t.line);
    row()
        .flex_none()
        .px(px(18.))
        .py(px(12.))
        .gap(px(10.))
        .border_b_1()
        .border_color(t.line)
        .child(step_done(t, "选择来源"))
        .child(line())
        .child(step(t, "2", "预览与兼容性", true))
        .child(line())
        .child(step(t, "3", "完成", false))
        .into_any_element()
}

fn src_tab(t: &Tokens, ic: Ic, label: &'static str, active: bool) -> AnyElement {
    let mut el = row().h(px(30.)).px(px(10.)).gap(px(6.)).rounded(px(7.)).border_1();
    if active {
        el = el
            .bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(icon(ic, t.accent_text, 13.))
            .child(semibold(label, 12., t.accent_text));
    } else {
        el = el
            .border_color(rgba(0x00000000))
            .child(icon(ic, t.text_muted, 13.))
            .child(normal(label, 12., t.text_muted));
    }
    el.into_any_element()
}

fn dropzone(t: &Tokens) -> AnyElement {
    row()
        .flex_none()
        .mx(px(18.))
        .mt(px(12.))
        .px(px(14.))
        .py(px(10.))
        .gap(px(11.))
        .rounded(px(10.))
        .bg(t.bg_2)
        .border_1()
        .border_dashed()
        .border_color(t.line_3)
        .child(
            div()
                .flex_none()
                .size(px(36.))
                .rounded(px(9.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::File, t.text_muted, 17.)),
        )
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(mono("用户服务.postman_collection.json", 12., t.text, FontWeight::SEMIBOLD))
                .child(normal(
                    "2.4 MB · 拖拽文件到此处替换 · 已按 Postman Collection v2.1 解析",
                    11.,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .child(pill(t, Tone::Ok, Some(Ic::Check), "解析成功"))
                .child(button(t, BtnKind::Ghost, None, "重新选择", 28., true)),
        )
        .into_any_element()
}

fn summary(t: &Tokens) -> AnyElement {
    let item = |value: &'static str, label: &'static str, warn: bool| -> AnyElement {
        col()
            .flex_1()
            .h(px(48.))
            .px(px(9.))
            .py(px(6.))
            .rounded(px(8.))
            .bg(t.bg_2)
            .border_1()
            .border_color(t.line)
            .child(mono(value, 15., if warn { t.warn_text } else { t.text }, FontWeight::BOLD))
            .child(normal(label, 10.5, t.text_faint))
            .into_any_element()
    };
    row()
        .flex_none()
        .gap(px(8.))
        .px(px(18.))
        .pt(px(12.))
        .child(item("4", "集合", false))
        .child(item("32", "请求", false))
        .child(item("12", "脚本", false))
        .child(item("3", "需要降级处理", true))
        .into_any_element()
}

fn compat_row(ic: Ic, ic_color: Rgba, parts: Vec<AnyElement>, top_border: bool, t: &Tokens) -> AnyElement {
    let mut r = row().px(px(11.)).py(px(8.)).gap(px(8.)).child(icon(ic, ic_color, 13.));
    if top_border {
        r = r.border_t_1().border_color(t.line);
    }
    for p in parts {
        r = r.child(p);
    }
    r.into_any_element()
}

fn compat(t: &Tokens) -> AnyElement {
    let cnt = |s: &'static str, color: Rgba| -> AnyElement {
        normal(s, 11.5, color).into_any_element()
    };
    let head = row()
        .flex_none()
        .h(px(32.))
        .px(px(11.))
        .gap(px(7.))
        .bg(t.bg_2)
        .border_b_1()
        .border_color(t.line)
        .child(icon(Ic::Shield, t.text_muted, 13.))
        .child(semibold("兼容性报告", 11.5, t.text_2))
        .child(div().flex_1())
        .child(normal("导入后可在集合描述中查看", 11., t.text_faint));

    col()
        .flex_none()
        .mx(px(18.))
        .mt(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(head)
        .child(compat_row(
            Ic::Check,
            t.ok,
            vec![
                cnt("变量、Headers、Body、Auth 与示例", t.text_2),
                cnt(" — 完整支持（28 个请求）", t.text_muted),
            ],
            false,
            t,
        ))
        .child(compat_row(
            Ic::Check,
            t.ok,
            vec![
                cnt("Postman 脚本", t.text_2),
                cnt(" — 11 / 12 可直接运行，已兼容 lodash、CryptoJS、pm.* 等", t.text_muted),
            ],
            true,
            t,
        ))
        .child(compat_row(
            Ic::Alert,
            t.warn,
            vec![
                normal("「生成签名」脚本第 3 行使用了未兼容的模块 ", 11.5, t.text_2).into_any_element(),
                mono("require('npm:crypto-js')", 11.5, t.warn_text, FontWeight::MEDIUM).into_any_element(),
                cnt(" — 导入后保留原文并标记为不执行", t.text_muted),
                div().flex_1().into_any_element(),
                txt("查看脚本", 11.5, t.accent_text, FontWeight::MEDIUM).into_any_element(),
            ],
            true,
            t,
        ))
        .child(compat_row(
            Ic::Alert,
            t.warn,
            vec![
                cnt("云端 Mock 与 Monitor 配置 2 项不支持", t.text_2),
                cnt(" — 已忽略，不影响集合使用", t.text_muted),
            ],
            true,
            t,
        ))
        .into_any_element()
}

fn pv_item(t: &Tokens, m: Method, name: &'static str, warn: bool) -> AnyElement {
    row()
        .flex_1()
        .min_w(px(0.))
        .h(px(27.))
        .gap(px(7.))
        .child(method_tag(t, m, 17., 34., 9.))
        .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(normal(name, 12., t.text_2)))
        .child(icon(
            if warn { Ic::Alert } else { Ic::Check },
            if warn { t.warn } else { t.ok },
            12.,
        ))
        .into_any_element()
}

fn preview_box(t: &Tokens) -> AnyElement {
    let head = row()
        .flex_none()
        .h(px(32.))
        .px(px(11.))
        .gap(px(7.))
        .bg(t.bg_2)
        .border_b_1()
        .border_color(t.line)
        .child(icon(Ic::Layers, t.text_muted, 13.))
        .child(semibold("导入预览 · 用户服务", 11.5, t.text_2))
        .child(div().flex_1())
        .child(normal("展示前 8 个请求（共 32 个）", 11., t.text_faint));

    let line = |a: AnyElement, b: AnyElement| -> AnyElement {
        row().gap(px(14.)).child(a).child(b).into_any_element()
    };

    col()
        .flex_none()
        .mx(px(18.))
        .mt(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(head)
        .child(
            col()
                .px(px(11.))
                .pt(px(6.))
                .pb(px(8.))
                .child(line(
                    pv_item(t, Method::Get, "获取用户列表", false),
                    pv_item(t, Method::Post, "创建用户", false),
                ))
                .child(line(
                    pv_item(t, Method::Get, "获取用户详情", false),
                    pv_item(t, Method::Post, "生成签名", true),
                ))
                .child(line(
                    pv_item(t, Method::Del, "删除用户", false),
                    pv_item(t, Method::Post, "登录", false),
                ))
                .child(line(
                    pv_item(t, Method::Post, "刷新 Token", false),
                    pv_item(t, Method::Get, "订单详情", false),
                )),
        )
        .into_any_element()
}

fn radio(t: &Tokens, label: &'static str, active: bool) -> Div {
    let mut el = row()
        .flex_none()
        .h(px(30.))
        .px(px(9.))
        .gap(px(6.))
        .rounded(px(7.))
        .border_1();
    let rd = if active {
        div()
            .flex_none()
            .size(px(12.))
            .rounded(px(6.))
            .border_1()
            .border_color(t.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(dot(6., t.accent))
    } else {
        div()
            .flex_none()
            .size(px(12.))
            .rounded(px(6.))
            .border_1()
            .border_color(t.line_3)
    };
    if active {
        el = el
            .bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(rd)
            .child(normal(label, 11.5, t.text));
    } else {
        el = el
            .bg(t.input)
            .border_color(t.line)
            .child(rd)
            .child(normal(label, 11.5, t.text_muted));
    }
    el
}

fn options(t: &Tokens) -> AnyElement {
    let cred = row()
        .flex_none()
        .h(px(28.))
        .px(px(9.))
        .gap(px(7.))
        .rounded(px(7.))
        .bg(t.accent_soft)
        .border_1()
        .border_color(t.accent_line)
        .child(
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.on_accent, 10.)),
        )
        .child(normal("不导入凭据", 11.5, t.text));

    row()
        .flex_none()
        .items_start()
        .gap(px(12.))
        .px(px(18.))
        .pt(px(12.))
        .child(
            col()
                .flex_none()
                .gap(px(6.))
                .child(normal("导入模式", 11., t.text_muted))
                .child(
                    row()
                        .gap(px(6.))
                        .child(radio(t, "合并（跳过重复）", true))
                        .child(radio(t, "覆盖", false))
                        .child(radio(t, "另存为副本", false)),
                ),
        )
        .child(
            col()
                .flex_1()
                .gap(px(6.))
                .child(normal("凭据处理", 11., t.text_muted))
                .child(
                    row()
                        .gap(px(8.))
                        .child(cred)
                        .child(normal("密码 / Token 需在新环境重新填写", 11., t.text_faint)),
                ),
        )
        .into_any_element()
}

fn dialog_foot(t: &Tokens) -> AnyElement {
    row()
        .flex_none()
        .mt(px(12.))
        .border_t_1()
        .border_color(t.line)
        .px(px(18.))
        .py(px(12.))
        .gap(px(8.))
        .child(icon(Ic::Shield, t.text_faint, 12.))
        .child(normal("导入失败会自动回滚，不会破坏现有数据", 11., t.text_faint))
        .child(div().flex_1())
        .child(button(t, BtnKind::Ghost, None, "取消", 32., false))
        .child(button(t, BtnKind::Secondary, None, "上一步", 32., false))
        .child(button(t, BtnKind::Primary, Some(Ic::Upload), "导入 32 个请求", 32., false))
        .into_any_element()
}

fn dialog_card(t: &Tokens) -> AnyElement {
    card(t)
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(stepper(t))
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .px(px(18.))
                .pt(px(12.))
                .child(src_tab(t, Ic::Package, "Postman Collection", true))
                .child(src_tab(t, Ic::Database, "配置数据包 .zip", false))
                .child(src_tab(t, Ic::Terminal, "cURL", false))
                .child(src_tab(t, Ic::Braces, "OpenAPI", false)),
        )
        .child(dropzone(t))
        .child(summary(t))
        .child(compat(t))
        .child(preview_box(t))
        .child(options(t))
        .child(div().flex_1())
        .child(dialog_foot(t))
        .into_any_element()
}

/* ----------------------------- right column ----------------------------- */

fn side_head(t: &Tokens, ic: Ic, title: &'static str, right: Option<&'static str>) -> AnyElement {
    let mut r = row()
        .px(px(16.))
        .pt(px(13.))
        .gap(px(7.))
        .child(icon(ic, t.text_muted, 14.))
        .child(bold(title, 12.5, t.text));
    if let Some(right) = right {
        r = r.child(div().flex_1()).child(normal(right, 11., t.text_faint));
    }
    r.into_any_element()
}

fn aside(t: &Tokens) -> AnyElement {
    let pkg_row = |ic: Ic, label: &'static str, value: &'static str, warn: bool| -> AnyElement {
        row()
            .h(px(30.))
            .gap(px(8.))
            .child(icon(ic, t.text_faint, 13.))
            .child(normal(label, 12., t.text_2))
            .child(div().flex_1())
            .child(mono(value, 10.5, if warn { t.warn_text } else { t.text_faint }, FontWeight::MEDIUM))
            .into_any_element()
    };

    let pkg_card = card(t)
        .child(side_head(t, Ic::Package, "将导入的内容", Some("可取消勾选")))
        .child(
            col()
                .px(px(12.))
                .pt(px(8.))
                .child(pkg_row(Ic::Layers, "集合", "4", false))
                .child(pkg_row(Ic::Globe, "环境", "3", false))
                .child(pkg_row(Ic::File, "请求", "32", false))
                .child(pkg_row(Ic::Braces, "脚本", "12", false))
                .child(pkg_row(Ic::Eye, "响应示例", "8", false))
                .child(pkg_row(Ic::Lock, "证书与代理设置", "2 项忽略", true)),
        )
        .child(div().h(px(10.)));

    let rule = |lead: &'static str, rest: &'static str| -> AnyElement {
        row()
            .items_start()
            .gap(px(7.))
            .px(px(14.))
            .pt(px(7.))
            .child(div().w(px(5.)).h(px(5.)).mt(px(5.)).rounded(px(3.)).flex_none().bg(t.accent))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    format!("{lead}{rest}"),
                    11.5,
                    t.text_muted,
                )),
            )
            .into_any_element()
    };
    let rule_card = card(t)
        .child(side_head(t, Ic::Info, "导入模式说明", None))
        .child(rule("合并：", "跳过 ID 相同的已有请求，其余内容新增到目标集合。"))
        .child(rule("覆盖：", "以导入内容替换同名集合，原集合先进入回收站。"))
        .child(rule("另存为副本：", "保留原集合，生成带「副本」后缀的新集合。"))
        .child(div().h(px(12.)));

    let past = |ic: Ic, name: &'static str, tm: &'static str| -> AnyElement {
        row()
            .gap(px(8.))
            .py(px(5.))
            .child(icon(ic, t.text_faint, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(normal(name, 11.5, t.text_2).text_ellipsis()),
            )
            .child(normal(tm, 10.5, t.text_faint))
            .into_any_element()
    };
    let past_card = card(t)
        .child(side_head(t, Ic::History, "最近导入", None))
        .child(
            col()
                .px(px(12.))
                .pt(px(6.))
                .pb(px(8.))
                .child(past(Ic::File, "订单服务.postman_collection.json", "12-24 14:02"))
                .child(past(Ic::Database, "Apilogue-配置数据包.zip", "12-20 09:11"))
                .child(past(Ic::Terminal, "从 cURL 创建「创建订单」", "12-18 17:45")),
        );

    let tip = row()
        .items_start()
        .gap(px(9.))
        .px(px(13.))
        .py(px(11.))
        .rounded(px(12.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Shield, t.accent_text, 15.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold("敏感值默认剔除", 12., t.text))
                .child(paragraph(
                    "导入数据包或 Postman 环境时，Secret 变量、密码与 Token 不会被写入；导出时同样默认脱敏。",
                    11.,
                    t.text_muted,
                )),
        )
        .into_any_element();

    col()
        .flex_none()
        .w(px(292.))
        .min_w(px(292.))
        .max_w(px(292.))
        .gap(px(12.))
        .child(pkg_card.into_any_element())
        .child(rule_card.into_any_element())
        .child(past_card.into_any_element())
        .child(tip)
        .into_any_element()
}
