//! 02 · 环境与变量

use crate::app::{ApilogueApp, MainScreen, SettingsTab, View};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;

pub fn render(_app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_row()
        .child(sidebar(&t, cx))
        .child(main_area(&t))
        .into_any_element()
}

/* ----------------------------- sidebar ----------------------------- */

fn sidebar(t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let seg_btn = |ic: Ic, label: &'static str, active: bool| -> Div {
        let b = row()
            .flex_1()
            .h_full()
            .justify_center()
            .gap(px(5.))
            .rounded(px(6.))
            .cursor_pointer();
        if active {
            b.bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(icon(ic, t.text, 13.))
                .child(semibold(label, 12., t.text))
        } else {
            b.hover(move |s| s.bg(t.panel))
                .child(icon(ic, t.text_muted, 13.))
                .child(normal(label, 12., t.text_muted))
        }
    };

    let seg = row()
        .mt(px(12.))
        .mx(px(12.))
        .mb(px(6.))
        .p(px(3.))
        .gap(px(2.))
        .h(px(32.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .rounded(px(9.))
        .child(
            seg_btn(Ic::Layers, "集合", false)
                .id("env-seg-collections")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Main(MainScreen::Workspace), cx)
                })),
        )
        .child(seg_btn(Ic::Globe, "环境", true))
        .child(seg_btn(Ic::History, "历史", false));

    let head = row()
        .justify_between()
        .pt(px(10.))
        .pb(px(6.))
        .pl(px(16.))
        .pr(px(12.))
        .child(
            row()
                .gap(px(6.))
                .child(normal("环境", 11., t.text_faint))
                .child(txt("3", 11., t.text_muted, FontWeight::SEMIBOLD)),
        )
        .child(icon_btn(Ic::Plus, t.text_muted, 13., 24., t.panel_2));

    let tree = col()
        .flex_1()
        .min_h(px(0.))
        .px(px(8.))
        .overflow_hidden()
        .child(env_row(&t, t.accent, "开发环境", "4", true))
        .child(env_row(&t, t.m_put, "预发布环境", "5", false))
        .child(env_row(&t, t.warn, "生产环境", "6", false))
        .child(spacer(0., 6.))
        .child(
            row()
                .justify_between()
                .pt(px(6.))
                .pb(px(4.))
                .pl(px(8.))
                .pr(px(4.))
                .child(
                    row()
                        .gap(px(6.))
                        .child(normal("全局变量", 11., t.text_faint))
                        .child(txt("6", 11., t.text_muted, FontWeight::SEMIBOLD)),
                )
                .child(icon_btn(Ic::Plus, t.text_muted, 13., 24., t.panel_2)),
        )
        .child(
            row()
                .h(px(30.))
                .px(px(7.))
                .gap(px(6.))
                .rounded(px(7.))
                .child(icon(Ic::Globe, t.text_muted, 13.))
                .child(normal("全局变量", 12.5, t.text_2))
                .child(div().flex_1())
                .child(count_badge(&t, "6")),
        )
        .child(
            row()
                .h(px(30.))
                .px(px(7.))
                .gap(px(6.))
                .rounded(px(7.))
                .child(icon(Ic::History, t.text_muted, 13.))
                .child(normal("环境历史", 12.5, t.text_2)),
        );

    let footer = row()
        .flex_none()
        .id("env-side-webdav")
        .border_t_1()
        .border_color(t.line)
        .px(px(12.))
        .pt(px(10.))
        .pb(px(11.))
        .gap(px(10.))
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel))
        .on_click(cx.listener(|this, _, _, cx| {
            this.go(View::Settings(SettingsTab::WebDav), cx)
        }))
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
                .child(semibold("WebDAV 已同步", 12., t.text))
                .child(normal("坚果云 · 2 分钟前", 11., t.text_faint)),
        )
        .child(div().flex_1())
        .child(icon_btn(Ic::Refresh, t.text_muted, 13., 24., t.panel_2));

    col()
        .flex_none()
        .w(px(286.))
        .min_h(px(0.))
        .bg(t.sidebar)
        .border_r_1()
        .border_color(t.line)
        .child(seg)
        .child(head)
        .child(tree)
        .child(footer)
        .into_any_element()
}

fn count_badge(t: &Tokens, label: &str) -> Div {
    row()
        .flex_none()
        .h(px(17.))
        .px(px(6.))
        .rounded(px(9.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(mono(label, 10., t.text_faint, FontWeight::SEMIBOLD))
}

fn env_row(t: &Tokens, dot_color: Rgba, name: &'static str, count: &'static str, active: bool) -> Div {
    let r = row()
        .relative()
        .h(px(30.))
        .px(px(7.))
        .gap(px(7.))
        .rounded(px(7.));
    if active {
        r.bg(t.sel)
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(7.))
                    .w(px(2.))
                    .h(px(16.))
                    .rounded(px(1.))
                    .bg(t.accent),
            )
            .child(dot(7., dot_color))
            .child(semibold(name, 12.5, t.text))
            .child(div().flex_1())
            .child(count_badge(t, count))
    } else {
        r.child(dot(7., dot_color))
            .child(normal(name, 12.5, t.text_2))
            .child(div().flex_1())
            .child(count_badge(t, count))
    }
}

/* ----------------------------- main ----------------------------- */

fn search_box(t: &Tokens, width: f32, placeholder: &'static str) -> Div {
    row()
        .w(px(width))
        .h(px(26.))
        .px(px(8.))
        .gap(px(6.))
        .rounded(px(7.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Search, t.text_faint, 11.))
        .child(normal(placeholder, 11.5, t.text_faint))
}

fn main_area(t: &Tokens) -> AnyElement {
    let t = *t;

    let head = row()
        .items_start()
        .gap(px(12.))
        .mb(px(14.))
        .child(
            col()
                .child(
                    row()
                        .gap(px(9.))
                        .child(bold("开发环境", 18., t.text))
                        .child(pill(&t, Tone::Ok, Some(Ic::Check), "当前激活")),
                )
                .child(
                    div()
                        .mt(px(4.))
                        .child(normal("4 个已启用变量 · 用于本地联调与测试环境", 12., t.text_muted)),
                ),
        )
        .child(div().flex_1())
        .child(
            row()
                .gap(px(8.))
                .pt(px(2.))
                .child(button(&t, BtnKind::Ghost, Some(Ic::Upload), "从 .env 导入", 28., true))
                .child(button(&t, BtnKind::Ghost, Some(Ic::Download), "导出", 28., true))
                .child(button(&t, BtnKind::Secondary, Some(Ic::Copy), "复制环境", 28., true))
                .child(button(&t, BtnKind::Primary, Some(Ic::Plus), "新增变量", 28., true)),
        );

    let grid = row()
        .flex_1()
        .min_h(px(0.))
        .items_start()
        .gap(px(14.))
        .child(variables_card(&t))
        .child(
            col()
                .flex_none()
                .w(px(322.))
                .h_full()
                .gap(px(12.))
                .child(scope_card(&t))
                .child(preview_card(&t))
                .child(refs_card(&t))
                .child(tip_card(&t)),
        );

    col().flex_1().min_w(px(0.)).min_h(px(0.)).pt(px(16.)).px(px(22.)).pb(px(14.))
        .child(head)
        .child(grid)
        .into_any_element()
}

struct VarRow {
    key: &'static str,
    value: &'static str,
    secret: bool,
    enabled: bool,
    desc: &'static str,
}

fn variables_card(t: &Tokens) -> AnyElement {
    let t = *t;

    let rows = [
        VarRow { key: "base_url", value: "https://api.apilogue.dev", secret: false, enabled: true, desc: "API 基础地址" },
        VarRow { key: "api_version", value: "v1", secret: false, enabled: true, desc: "接口版本前缀" },
        VarRow { key: "token", value: "••••••••••••••••", secret: true, enabled: true, desc: "测试环境访问令牌" },
        VarRow { key: "tenant_id", value: "acme-labs", secret: false, enabled: true, desc: "租户标识" },
        VarRow { key: "timeout_ms", value: "30000", secret: false, enabled: false, desc: "请求超时（毫秒）" },
        VarRow { key: "admin_email", value: "admin@apilogue.dev", secret: false, enabled: false, desc: "测试账号邮箱" },
        VarRow { key: "webhook_secret", value: "••••••••••••", secret: true, enabled: false, desc: "Webhook 验签密钥" },
        VarRow { key: "user_agent", value: "Apilogue/0.6", secret: false, enabled: false, desc: "自定义 User-Agent" },
        VarRow { key: "api_region", value: "cn-east-1", secret: false, enabled: false, desc: "服务区域" },
    ];

    let mut table = col().w_full();
    // header row
    table = table.child(
        row()
            .h(px(32.))
            .px(px(16.))
            .gap(px(8.))
            .bg(t.bg_2)
            .border_t_1()
            .border_b_1()
            .border_color(t.line)
            .child(normal("启用", 11., t.text_faint))
            .child(div().w(px(172.)).child(normal("变量名", 11., t.text_faint)))
            .child(div().w(px(280.)).child(normal("值", 11., t.text_faint)))
            .child(div().w(px(76.)).child(normal("类型", 11., t.text_faint)))
            .child(div().flex_1().child(normal("说明", 11., t.text_faint)))
            .child(div().w(px(24.))),
    );

    for (idx, r) in rows.iter().enumerate() {
        let mut row_el = row()
            .h(px(48.))
            .px(px(16.))
            .gap(px(8.))
            .border_b_1()
            .border_color(t.line);

        // checkbox
        let mut check = div()
            .flex_none()
            .size(px(15.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center();
        if r.enabled {
            check = check.bg(t.accent).child(icon(Ic::Check, t.on_accent, 10.));
        } else {
            check = check.bg(t.input).border_1().border_color(t.line_3);
        }
        row_el = row_el.child(check);

        // key
        row_el = row_el.child(
            div()
                .w(px(172.))
                .child(mono(r.key, 12., t.text, FontWeight::MEDIUM)),
        );

        // value
        if r.secret {
            row_el = row_el.child(
                row()
                    .w(px(280.))
                    .gap(px(6.))
                    .child(mono(r.value, 13., t.text_2, FontWeight::NORMAL))
                    .child(div().flex_1())
                    .child(icon(Ic::EyeOff, t.text_faint, 13.)),
            );
        } else {
            row_el = row_el.child(
                div()
                    .w(px(280.))
                    .overflow_hidden()
                    .child(mono(r.value, 12., t.text_2, FontWeight::NORMAL)),
            );
        }

        // type
        let type_el = if r.secret {
            row()
                .flex_none()
                .h(px(20.))
                .px(px(6.))
                .gap(px(4.))
                .rounded(px(5.))
                .bg(t.warn_soft)
                .child(icon(Ic::Lock, t.warn_text, 10.))
                .child(txt("Secret", 10., t.warn_text, FontWeight::SEMIBOLD))
        } else {
            tag(&t, t.text_muted, t.panel_2, "默认")
        };
        row_el = row_el.child(row().w(px(76.)).child(type_el));

        // description
        row_el = row_el.child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .child(normal(r.desc, 12., t.text_muted)),
        );

        // more
        let _ = idx;
        row_el = row_el.child(icon_btn(Ic::More, t.text_faint, 13., 24., t.panel_2));

        table = table.child(row_el);
    }

    let add_row = row()
        .mx(px(16.))
        .mt(px(10.))
        .h(px(38.))
        .px(px(11.))
        .gap(px(7.))
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(t.line_2)
        .cursor_pointer()
        .hover(move |s| s.bg(t.bg_2))
        .child(icon(Ic::Plus, t.text_muted, 13.))
        .child(normal("添加变量", 12., t.text_muted));

    let foot = row()
        .flex_none()
        .border_t_1()
        .border_color(t.line)
        .px(px(16.))
        .py(px(10.))
        .gap(px(8.))
        .child(icon(Ic::Info, t.text_faint, 13.))
        .child(normal("变量名区分大小写，在 URL、Headers、Body 与脚本中使用 {{变量名}} 引用", 11.5, t.text_faint))
        .child(div().flex_1())
        .child(button(&t, BtnKind::Ghost, Some(Ic::Pencil), "批量编辑", 28., true));

    let head = row()
        .justify_between()
        .px(px(16.))
        .pt(px(13.))
        .pb(px(12.))
        .border_b_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Braces, t.text_muted, 14.))
                .child(bold("变量", 12.5, t.text)),
        )
        .child(
            row()
                .gap(px(8.))
                .child(normal("已启用 4 / 10", 11., t.text_faint))
                .child(search_box(&t, 168., "筛选变量…")),
        );

    card(&t)
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .child(head)
        .child(table)
        .child(add_row)
        .child(div().flex_1())
        .child(foot)
        .into_any_element()
}

fn scope_card(t: &Tokens) -> AnyElement {
    let t = *t;
    let item = |rank: &'static str,
                name: &'static str,
                src: &'static str,
                cnt: &'static str,
                active: bool,
                dim: bool|
     -> AnyElement {
        let mut r = row().h(px(33.)).px(px(8.)).gap(px(7.)).rounded(px(7.));
        if active {
            r = r.bg(t.accent_soft);
        }
        if dim {
            r = r.opacity(0.55);
        }
        r.child(div().w(px(14.)).child(mono(rank, 10., t.text_faint, FontWeight::SEMIBOLD)))
            .child(semibold(name, 12., if active { t.accent_text } else { t.text }))
            .child(normal(src, 11., t.text_faint))
            .child(div().flex_1())
            .child(mono(cnt, 10.5, if active { t.accent_text } else { t.text_faint }, FontWeight::MEDIUM))
            .into_any_element()
    };

    card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Layers, t.text_muted, 14.))
                        .child(bold("作用域解析", 12.5, t.text)),
                )
                .child(normal("优先级 高 → 低", 11., t.text_faint)),
        )
        .child(
            col()
                .px(px(10.))
                .pt(px(8.))
                .gap(px(2.))
                .child(item("1", "Local", "运行时 / 脚本", "0", false, true))
                .child(item("2", "Data", "Runner 数据文件", "0", false, true))
                .child(item("3", "Environment", "开发环境", "4", true, false))
                .child(item("4", "Collection", "用户服务", "2", false, false))
                .child(item("5", "Global", "全局", "6", false, false))
                .child(item("6", "Dynamic", "内置动态变量", "$", false, true)),
        )
        .child(
            div().px(px(16.)).pt(px(4.)).child(normal("同名变量按序号靠前者生效", 10.5, t.text_faint)),
        )
        .into_any_element()
}

fn preview_card(t: &Tokens) -> AnyElement {
    let t = *t;
    card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Eye, t.text_muted, 14.))
                        .child(bold("实时预览", 12.5, t.text)),
                )
                .child(normal("请求地址", 11., t.text_faint)),
        )
        .child(
            col()
                .px(px(14.))
                .pt(px(10.))
                .gap(px(8.))
                .child(
                    row()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(t.code_bg)
                        .border_1()
                        .border_color(t.line)
                        .child(mono("{{base_url}}", 11.5, t.accent_text, FontWeight::SEMIBOLD))
                        .child(mono("/", 11.5, t.text_2, FontWeight::NORMAL))
                        .child(mono("{{api_version}}", 11.5, t.accent_text, FontWeight::SEMIBOLD))
                        .child(mono("/users", 11.5, t.text_2, FontWeight::NORMAL)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon(Ic::ArrowRight, t.accent, 13.))
                        .child(mono("https://api.apilogue.dev/v1/users", 11.5, t.text, FontWeight::NORMAL)),
                )
                .child(normal("发送时按当前环境替换 2 个变量", 11., t.text_faint)),
        )
        .child(div().h(px(12.)))
        .into_any_element()
}

fn refs_card(t: &Tokens) -> AnyElement {
    let t = *t;
    let ref_row = |name: &'static str, width: f32, count: &'static str| -> AnyElement {
        row()
            .px(px(14.))
            .py(px(6.))
            .gap(px(8.))
            .child(div().w(px(88.)).child(mono(name, 11.5, t.text, FontWeight::MEDIUM)))
            .child(
                div()
                    .flex_1()
                    .h(px(5.))
                    .rounded(px(3.))
                    .bg(t.panel_2)
                    .overflow_hidden()
                    .child(div().w(px(width)).h_full().rounded(px(3.)).bg(t.accent)),
            )
            .child(
                div()
                    .w(px(44.))
                    .child(txt(count, 10.5, t.text_faint, FontWeight::MEDIUM).font_family(MONO_FONT)),
            )
            .into_any_element()
    };
    card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Link, t.text_muted, 14.))
                        .child(bold("变量引用", 12.5, t.text)),
                )
                .child(normal("当前集合", 11., t.text_faint)),
        )
        .child(
            col()
                .pt(px(8.))
                .pb(px(2.))
                .child(ref_row("base_url", 132., "12 处"))
                .child(ref_row("api_version", 92., "8 处"))
                .child(ref_row("token", 58., "5 处"))
                .child(ref_row("tenant_id", 34., "3 处"))
                .child(ref_row("admin_email", 0., "未使用")),
        )
        .into_any_element()
}

fn tip_card(t: &Tokens) -> AnyElement {
    let t = *t;
    row()
        .flex_none()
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
                .child(semibold("Secret 变量自动保护", 12., t.text))
                .child(paragraph(
                    "值默认掩码显示；导出配置数据包时自动剔除，日志与历史记录中脱敏。",
                    11.,
                    t.text_muted,
                )),
        )
        .into_any_element()
}
