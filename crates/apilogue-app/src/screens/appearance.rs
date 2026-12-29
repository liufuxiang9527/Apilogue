//! 07 · 外观与语言（主题设置）

use crate::app::{ApilogueApp, SettingsTab};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::{tokens, ThemeMode, Tokens};
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let mode = app.theme;

    let main = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(16.))
        .px(px(24.))
        .pb(px(14.))
        .child(page_head(
            &t,
            "外观与语言",
            "切换主题、语言与显示设置会立即生效并保存在本地，无需重启",
            Some(
                row()
                    .h(px(26.))
                    .px(px(9.))
                    .gap(px(6.))
                    .rounded(px(13.))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(icon(Ic::Sun, t.text_muted, 12.))
                    .child(normal(
                        format!(
                            "当前：{} · {}",
                            mode.name(),
                            if mode == ThemeMode::Dark { "深色" } else { "亮色" }
                        ),
                        11.5,
                        t.text_muted,
                    ))
                    .into_any_element(),
            ),
        ))
        .child(
            div()
                .id("appearance-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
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
                                .child(theme_card(&t, mode, cx))
                                .child(display_card(app, &t, cx))
                                .child(live_preview_card(app, &t, mode)),
                        )
                        .child(right_column(&t)),
                ),
        );

    settings_page(&t, SettingsTab::Appearance, main.into_any_element(), cx)
}

/* ----------------------------- theme previews ----------------------------- */

fn bar(width: f32, color: Rgba) -> Div {
    div()
        .flex_none()
        .h(px(3.))
        .w(px(width))
        .rounded(px(2.))
        .bg(color)
}

/// A 209x138 skeleton "mini window" painted with a fixed theme's tokens.
fn mini(p: &Tokens) -> AnyElement {
    col()
        .w_full()
        .h(px(138.))
        .bg(p.bg)
        .pt(px(7.))
        .px(px(8.))
        .pb(px(8.))
        .gap(px(6.))
        .child(
            row()
                .h(px(9.))
                .gap(px(4.))
                .child(dot(5., p.accent))
                .child(bar(22., p.panel_3))
                .child(
                    div()
                        .ml(px(14.))
                        .w(px(84.))
                        .h(px(8.))
                        .rounded(px(3.))
                        .bg(p.panel),
                ),
        )
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .gap(px(5.))
                .child(
                    col()
                        .flex_none()
                        .w(px(48.))
                        .h_full()
                        .rounded(px(4.))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.line)
                        .pt(px(5.))
                        .px(px(4.))
                        .gap(px(5.))
                        .child(bar(38., p.accent))
                        .child(bar(30., p.panel_3))
                        .child(bar(35., p.panel_3))
                        .child(bar(24., p.panel_3))
                        .child(bar(32., p.panel_3)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .gap(px(5.))
                        .child(
                            row()
                                .h(px(17.))
                                .px(px(4.))
                                .gap(px(3.))
                                .rounded(px(4.))
                                .bg(p.panel)
                                .border_1()
                                .border_color(p.line)
                                .child(div().w(px(12.)).h(px(7.)).rounded(px(2.)).bg(p.m_post))
                                .child(bar(44., p.panel_3))
                                .child(div().flex_1())
                                .child(div().w(px(16.)).h(px(9.)).rounded(px(3.)).bg(p.accent)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .rounded(px(4.))
                                .bg(p.panel)
                                .border_1()
                                .border_color(p.line)
                                .pt(px(7.))
                                .px(px(6.))
                                .gap(px(6.))
                                .child(row().gap(px(4.)).child(bar(28., p.syn_key)).child(bar(46., p.syn_str)))
                                .child(row().gap(px(4.)).child(bar(34., p.syn_key)).child(bar(30., p.syn_str)))
                                .child(row().gap(px(4.)).child(bar(22., p.syn_key)).child(bar(36., p.syn_num)))
                                .child(row().gap(px(4.)).child(bar(16., p.panel_3)).child(bar(48., p.syn_str)))
                                .child(row().gap(px(4.)).child(bar(26., p.panel_3)).child(bar(38., p.panel_3))),
                        ),
                ),
        )
        .into_any_element()
}

fn preview_dark(t: &Tokens) -> AnyElement {
    let p = tokens(ThemeMode::Dark);
    div()
        .w_full()
        .h(px(138.))
        .rounded(px(8.))
        .overflow_hidden()
        .border_1()
        .border_color(t.line)
        .child(mini(&p))
        .into_any_element()
}

fn preview_light(t: &Tokens) -> AnyElement {
    let p = tokens(ThemeMode::Light);
    div()
        .w_full()
        .h(px(138.))
        .rounded(px(8.))
        .overflow_hidden()
        .border_1()
        .border_color(t.line)
        .child(mini(&p))
        .into_any_element()
}

fn preview_auto(t: &Tokens) -> AnyElement {
    let dark = tokens(ThemeMode::Dark);
    let light = tokens(ThemeMode::Light);
    div()
        .relative()
        .w_full()
        .h(px(138.))
        .rounded(px(8.))
        .overflow_hidden()
        .border_1()
        .border_color(t.line)
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(93.))
                .h_full()
                .overflow_hidden()
                .child(mini(&dark)),
        )
        .child(
            div()
                .absolute()
                .left(px(93.))
                .top(px(0.))
                .w(px(92.))
                .h_full()
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .left(px(-93.))
                        .top(px(0.))
                        .child(mini(&light)),
                ),
        )
        .into_any_element()
}

fn check_round(t: &Tokens, active: bool) -> Div {
    if active {
        div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .bg(t.accent)
            .border_1()
            .border_color(t.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Check, t.on_accent, 11.))
    } else {
        div()
            .flex_none()
            .size(px(18.))
            .rounded(px(9.))
            .border_1()
            .border_color(t.line_3)
    }
}

fn tcard_base(t: &Tokens, active: bool) -> Div {
    let base = col()
        .flex_none()
        .w(px(204.))
        .p(px(8.))
        .gap(px(8.))
        .rounded(px(11.))
        .bg(t.bg_2)
        .border_1();
    if active {
        base.border_color(t.accent_line).bg(if t.is_dark {
            alpha_hex(0x34d399, 0.07)
        } else {
            alpha_hex(0x059669, 0.05)
        })
    } else {
        base.border_color(t.line)
    }
}

fn tmeta(t: &Tokens, name: &'static str, sub: &'static str, active: bool) -> AnyElement {
    row()
        .gap(px(8.))
        .px(px(2.))
        .pb(px(2.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(name, 12.5, t.text))
                .child(normal(sub, 10.5, t.text_faint)),
        )
        .child(check_round(t, active))
        .into_any_element()
}

/* ----------------------------- theme card ----------------------------- */

fn theme_card(t: &Tokens, mode: ThemeMode, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let dark_active = mode == ThemeMode::Dark;
    let light_active = mode == ThemeMode::Light;

    let dark_card = tcard_base(&t, dark_active)
        .id("theme-dark")
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.set_theme(ThemeMode::Dark, cx)
        }))
        .child(preview_dark(&t))
        .child(tmeta(&t, "深邃午夜", "深色 · 默认", dark_active));

    let light_card = tcard_base(&t, light_active)
        .id("theme-light")
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.set_theme(ThemeMode::Light, cx)
        }))
        .child(preview_light(&t))
        .child(tmeta(&t, "晨光白", "亮色", light_active));

    let auto_card = tcard_base(&t, false)
        .id("theme-auto")
        .cursor_pointer()
        .child(preview_auto(&t))
        .child(tmeta(&t, "跟随系统", "随系统深浅色切换 · P1", false));

    let more_card = col()
        .flex_none()
        .w(px(204.))
        .items_center()
        .justify_center()
        .gap(px(6.))
        .p(px(8.))
        .rounded(px(11.))
        .border_1()
        .border_dashed()
        .border_color(t.line_2)
        .child(
            div()
                .size(px(32.))
                .rounded(px(10.))
                .border_1()
                .border_dashed()
                .border_color(t.line_3)
                .bg(t.panel)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Plus, t.text_muted, 14.)),
        )
        .child(semibold("更多主题", 12., t.text_2))
        .child(
            col()
                .items_center()
                .child(normal("高对比度 · 暖色护眼", 10.5, t.text_faint))
                .child(normal("OLED 纯黑 · 自定义主题包", 10.5, t.text_faint)),
        );

    card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Sun, t.text_muted, 14.))
                        .child(bold("主题", 12.5, t.text)),
                )
                .child(normal("内置 2 套 + 跟随系统 · 更多主题可扩展", 11., t.text_faint)),
        )
        .child(
            row()
                .flex_wrap()
                .items_stretch()
                .gap(px(10.))
                .px(px(16.))
                .pt(px(12.))
                .child(dark_card)
                .child(light_card)
                .child(auto_card)
                .child(more_card),
        )
        .child(
            row()
                .items_start()
                .gap(px(7.))
                .px(px(16.))
                .pt(px(10.))
                .pb(px(14.))
                .child(icon(Ic::Info, t.text_faint, 13.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "主题由语义 Token 驱动：新增主题只需添加 themes/<id>.json 资源文件，无需修改业务代码，切换后全局即时生效。",
                        11.5,
                        t.text_muted,
                    )),
                ),
        )
        .into_any_element()
}

/* ----------------------------- display & language ----------------------------- */

fn tile_label(t: &Tokens, ic: Ic, label: &'static str) -> AnyElement {
    row()
        .gap(px(6.))
        .child(icon(ic, t.text_faint, 12.))
        .child(normal(label, 11., t.text_muted))
        .into_any_element()
}

fn display_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let mut zoom = row()
        .h(px(34.))
        .w(px(300.))
        .p(px(3.))
        .gap(px(2.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line);
    for pct in crate::scale::UI_SCALE_OPTIONS {
        let active = app.ui_scale == pct;
        let base = div()
            .id(SharedString::from(format!("display-scale-{pct}")))
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_ui_scale(pct, cx)));
        zoom = zoom.child(if active {
            base.bg(t.panel_3)
                .hover(move |s| s.bg(t.panel_3))
                .child(semibold(format!("{pct}%"), 11.5, t.text))
        } else {
            base.hover(move |s| s.bg(t.panel_2))
                .child(normal(format!("{pct}%"), 11.5, t.text_muted))
        });
    }

    let at_min = app.code_font_size <= crate::scale::CODE_FONT_SIZE_MIN;
    let at_max = app.code_font_size >= crate::scale::CODE_FONT_SIZE_MAX;
    let stepper = row()
        .h(px(34.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(
            div()
                .id("display-font-dec")
                .w(px(30.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(|this, _, _, cx| this.step_code_font_size(-1, cx)))
                .child(icon(
                    Ic::Min,
                    if at_min { t.text_faint } else { t.text_muted },
                    12.,
                )),
        )
        .child(
            div()
                .w(px(52.))
                .h_full()
                .border_l_1()
                .border_r_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .justify_center()
                .child(mono(
                    format!("{} px", app.code_font_size),
                    12.,
                    t.text,
                    FontWeight::SEMIBOLD,
                )),
        )
        .child(
            div()
                .id("display-font-inc")
                .w(px(30.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(|this, _, _, cx| this.step_code_font_size(1, cx)))
                .child(icon(
                    Ic::Plus,
                    if at_max { t.text_faint } else { t.text_muted },
                    12.,
                )),
        );

    let select = |label: &'static str| -> Div {
        row()
            .h(px(34.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(8.))
            .bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(normal(label, 12., t.text))
            .child(div().flex_1())
            .child(icon(Ic::ChevDown, t.text_faint, 13.))
    };

    let mut mono_chips = row().flex_wrap().gap(px(4.));
    for font in crate::fonts::MonoFont::ALL {
        let active = app.mono_font == font;
        let base = row()
            .id(SharedString::from(format!("display-mono-{}", font.id())))
            .h(px(28.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_mono_font(font, cx)));
        let label = mono(font.label(), 10.5, if active { t.accent_text } else { t.text_muted }, FontWeight::MEDIUM)
            .font_family(font.family());
        mono_chips = mono_chips.child(if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(label)
        } else {
            base.bg(t.input).border_color(t.line).child(label)
        });
    }

    card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Settings, t.text_muted, 14.))
                        .child(bold("显示与语言", 12.5, t.text)),
                )
                .child(normal("修改后立即生效", 11., t.text_faint)),
        )
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .gap(px(12.))
                .child(
                    row()
                        .items_start()
                        .gap(px(18.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(tile_label(&t, Ic::Max, "界面缩放"))
                                .child(zoom),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(tile_label(&t, Ic::Terminal, "代码字号"))
                                .child(stepper)
                                .child(normal(
                                    "作用于请求 / 响应编辑器与 Console · 10–18 px",
                                    10.5,
                                    t.text_faint,
                                )),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(18.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(tile_label(&t, Ic::Braces, "等宽字体"))
                                .child(mono_chips)
                                .child(normal(
                                    format!(
                                        "当前 {} · 中文回退 Microsoft YaHei / NSimSun",
                                        app.mono_font.label()
                                    ),
                                    10.5,
                                    t.text_faint,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(tile_label(&t, Ic::Globe, "界面语言"))
                                .child(select("简体中文（默认）"))
                                .child(normal("English 随安装包内置 · 详细设置见多语言", 10.5, t.text_faint)),
                        ),
                )
                .child({
                    let dpi =
                        crate::window_state::display_scale_percent(app.display_scale_factor);
                    let (dw, dh) = app.display_logical_size;
                    let min_w = apilogue_storage::WindowStateData::MIN_WIDTH;
                    let min_h = apilogue_storage::WindowStateData::MIN_HEIGHT;
                    let text = if dw > 0.0 && dh > 0.0 {
                        format!(
                            "当前显示器：{dw:.0}×{dh:.0} 逻辑像素 · 系统缩放 {dpi}% · 窗口最小 {min_w}×{min_h} · 跨显示器 / DPI 变化自动重绘"
                        )
                    } else {
                        format!(
                            "系统缩放 {dpi}% · 窗口最小 {min_w}×{min_h} · 跨显示器 / DPI 变化自动重绘"
                        )
                    };
                    row()
                        .gap(px(6.))
                        .child(icon(Ic::Max, t.text_faint, 12.))
                        .child(normal(text, 10.5, t.text_faint))
                }),
        )
        .into_any_element()
}

/* ----------------------------- live preview ----------------------------- */

fn live_preview_card(app: &ApilogueApp, t: &Tokens, mode: ThemeMode) -> AnyElement {
    let t = *t;
    let code_size = app.code_font_size as f32;

    let code = col()
        .flex_1()
        .min_w(px(0.))
        .rounded(px(9.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .px(px(12.))
        .py(px(9.))
        .gap(px(0.))
        .child(mono("{", code_size, t.syn_punc, FontWeight::NORMAL))
        .child(
            row()
                .pl(px(12.))
                .child(mono("\"status\"", code_size, t.syn_key, FontWeight::NORMAL))
                .child(mono(":", code_size, t.syn_punc, FontWeight::NORMAL))
                .child(spacer(4., 0.))
                .child(mono("\"active\"", code_size, t.syn_str, FontWeight::NORMAL))
                .child(mono(",", code_size, t.syn_punc, FontWeight::NORMAL)),
        )
        .child(
            row()
                .pl(px(12.))
                .child(mono("\"count\"", code_size, t.syn_key, FontWeight::NORMAL))
                .child(mono(":", code_size, t.syn_punc, FontWeight::NORMAL))
                .child(spacer(4., 0.))
                .child(mono("42", code_size, t.syn_num, FontWeight::NORMAL))
                .child(mono(",", code_size, t.syn_punc, FontWeight::NORMAL)),
        )
        .child(
            row()
                .pl(px(12.))
                .child(mono("\"verified\"", code_size, t.syn_key, FontWeight::NORMAL))
                .child(mono(":", code_size, t.syn_punc, FontWeight::NORMAL))
                .child(spacer(4., 0.))
                .child(mono("true", code_size, t.syn_bool, FontWeight::NORMAL)),
        )
        .child(mono("}", code_size, t.syn_punc, FontWeight::NORMAL));

    let controls = col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(9.))
        .child(
            row()
                .gap(px(7.))
                .child(button(&t, BtnKind::Primary, Some(Ic::Send), "发送", 28., true))
                .child(button(&t, BtnKind::Secondary, None, "保存", 28., true))
                .child(pill(&t, Tone::Ok, Some(Ic::Check), "201 Created"))
                .child(pill(&t, Tone::Warn, None, "409 冲突")),
        )
        .child(
            row()
                .gap(px(7.))
                .child(method_tag(&t, Method::Get, 20., 40., 9.5))
                .child(method_tag(&t, Method::Post, 20., 40., 9.5))
                .child(method_tag(&t, Method::Put, 20., 40., 9.5))
                .child(method_tag(&t, Method::Patch, 20., 40., 9.5))
                .child(method_tag(&t, Method::Del, 20., 40., 9.5)),
        )
        .child(
            row()
                .h(px(36.))
                .px(px(10.))
                .rounded(px(8.))
                .bg(t.panel)
                .border_1()
                .border_color(t.accent_line)
                .child(
                    div()
                        .px(px(3.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(t.accent_soft)
                        .child(mono("{{base_url}}", 12., t.accent_text, FontWeight::SEMIBOLD)),
                )
                .child(mono("/", 12., t.text_faint, FontWeight::NORMAL))
                .child(mono("v1/users", 12., t.text, FontWeight::NORMAL)),
        );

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
                .child(normal(
                    format!(
                        "当前主题 · {}（{}）",
                        mode.name(),
                        if mode == ThemeMode::Dark { "深色" } else { "亮色" }
                    ),
                    11.,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .items_start()
                .gap(px(14.))
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .child(controls)
                .child(code),
        )
        .into_any_element()
}

/* ----------------------------- right column ----------------------------- */

fn swatch(t: &Tokens, label: &'static str, hex: &'static str, color: Rgba) -> AnyElement {
    row()
        .flex_1()
        .min_w(px(0.))
        .gap(px(7.))
        .child(
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(5.))
                .bg(color)
                .border_1()
                .border_color(t.line_2),
        )
        .child(normal(label, 11.5, t.text_2))
        .child(div().flex_1())
        .child(mono(hex, 10., t.text_faint, FontWeight::NORMAL))
        .into_any_element()
}

fn right_column(t: &Tokens) -> AnyElement {
    let t = *t;

    let swatches: [(&'static str, &'static str, Rgba); 8] = if t.is_dark {
        [
            ("背景", "#0B1322", t.bg),
            ("面板", "#111C30", t.panel),
            ("文本", "#E8EFF9", t.text),
            ("次文本", "#8BA0BC", t.text_muted),
            ("主色", "#34D399", t.accent),
            ("POST", "#FBBF24", t.m_post),
            ("危险", "#F87171", t.danger),
            ("语法 Key", "#93C5FD", t.syn_key),
        ]
    } else {
        [
            ("背景", "#F4F6FA", t.bg),
            ("面板", "#FFFFFF", t.panel),
            ("文本", "#0F172A", t.text),
            ("次文本", "#5B6B82", t.text_muted),
            ("主色", "#059669", t.accent),
            ("POST", "#B45309", t.m_post),
            ("危险", "#DC2626", t.danger),
            ("语法 Key", "#1D4ED8", t.syn_key),
        ]
    };

    let token_card = card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Layers, t.text_muted, 14.))
                        .child(bold("当前主题 Token", 12.5, t.text)),
                )
                .child(normal(
                    format!("{} · 只读", if t.is_dark { "深邃午夜" } else { "晨光白" }),
                    11.,
                    t.text_faint,
                )),
        )
        .child(
            col()
                .px(px(16.))
                .pt(px(10.))
                .gap(px(7.))
                .child(
                    row()
                        .gap(px(6.))
                        .child(swatch(&t, swatches[0].0, swatches[0].1, swatches[0].2))
                        .child(swatch(&t, swatches[1].0, swatches[1].1, swatches[1].2)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(swatch(&t, swatches[2].0, swatches[2].1, swatches[2].2))
                        .child(swatch(&t, swatches[3].0, swatches[3].1, swatches[3].2)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(swatch(&t, swatches[4].0, swatches[4].1, swatches[4].2))
                        .child(swatch(&t, swatches[5].0, swatches[5].1, swatches[5].2)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(swatch(&t, swatches[6].0, swatches[6].1, swatches[6].2))
                        .child(swatch(&t, swatches[7].0, swatches[7].1, swatches[7].2)),
                ),
        )
        .child(
            row()
                .gap(px(7.))
                .mx(px(16.))
                .mt(px(11.))
                .pt(px(10.))
                .border_t_1()
                .border_color(t.line)
                .child(normal("语法高亮", 11., t.text_muted))
                .child(syn_tok(&t, "key", t.syn_key, "key"))
                .child(syn_tok(&t, "\"string\"", t.syn_str, "string"))
                .child(syn_tok(&t, "42", t.syn_num, "num"))
                .child(syn_tok(&t, "true", t.syn_bool, "bool")),
        )
        .child(div().h(px(14.)))
        .into_any_element();

    let arch_row = |n: &'static str, text: &'static str| -> AnyElement {
        row()
            .items_start()
            .gap(px(9.))
            .px(px(14.))
            .pt(px(8.))
            .child(
                div()
                    .flex_none()
                    .size(px(18.))
                    .rounded(px(6.))
                    .bg(t.accent_soft)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(mono(n, 10., t.accent_text, FontWeight::BOLD)),
            )
            .child(div().flex_1().min_w(px(0.)).child(paragraph(text, 11.5, t.text_muted)))
            .into_any_element()
    };
    let arch_card = card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Package, t.text_muted, 14.))
                        .child(bold("主题架构", 12.5, t.text)),
                )
                .child(normal("可扩展 · THM-03", 11., t.text_faint)),
        )
        .child(arch_row("1", "主题资源 themes/<id>.json：声明 id、名称、明暗属性、颜色 Token 与语法配色。"))
        .child(arch_row("2", "注册表加载：内置主题与外部主题使用同一结构，启动时注册并校验。"))
        .child(arch_row("3", "组件只读 Token：切换主题更新全局主题状态并重绘全部窗口，无需重启。"))
        .child(div().h(px(14.)))
        .into_any_element();

    let plan_row = |dots: [Rgba; 3], name: &'static str, tag_text: &'static str, next: bool| -> AnyElement {
        let tag = if next {
            row()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .bg(t.accent_soft)
                .child(mono(tag_text, 9.5, t.accent_text, FontWeight::SEMIBOLD))
        } else {
            row()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .bg(t.panel_2)
                .child(mono(tag_text, 9.5, t.text_faint, FontWeight::SEMIBOLD))
        };
        row()
            .gap(px(8.))
            .px(px(14.))
            .pt(px(7.))
            .child(
                row()
                    .gap(px(3.))
                    .child(dot(9., dots[0]))
                    .child(dot(9., dots[1]))
                    .child(dot(9., dots[2])),
            )
            .child(normal(name, 12., t.text_2))
            .child(div().flex_1())
            .child(tag)
            .into_any_element()
    };
    let plan_card = card(&t)
        .child(
            row()
                .justify_between()
                .px(px(16.))
                .pt(px(13.))
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Sun, t.text_muted, 14.))
                        .child(bold("后续主题计划", 12.5, t.text)),
                )
                .child(normal("按需扩展", 11., t.text_faint)),
        )
        .child(plan_row(
            [rgb(0x0a0a0a), rgb(0xffffff), rgb(0xffd400)],
            "高对比度",
            "P2",
            true,
        ))
        .child(plan_row(
            [rgb(0xf5ecd9), rgb(0x3b2f26), rgb(0xc2703d)],
            "暖色护眼",
            "P2",
            false,
        ))
        .child(plan_row(
            [rgb(0x000000), rgb(0x34d399), rgb(0xe5e7eb)],
            "OLED 纯黑",
            "P2",
            false,
        ))
        .child(plan_row(
            [t.panel, t.panel_2, t.panel_3],
            "自定义主题导入",
            "P3",
            false,
        ))
        .child(div().h(px(12.)))
        .into_any_element();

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
                .child(semibold("对比度与可访问性基线", 12., t.text))
                .child(paragraph(
                    "两套内置主题正文对比度 ≥ 4.5:1；状态同时用图标与文字表达，不单靠颜色区分。",
                    11.,
                    t.text_muted,
                )),
        )
        .into_any_element();

    col()
        .flex_none()
        .w(px(318.))
        .min_w(px(318.))
        .max_w(px(318.))
        .gap(px(12.))
        .child(token_card)
        .child(arch_card)
        .child(plan_card)
        .child(tip)
        .into_any_element()
}

fn syn_tok(t: &Tokens, label: &'static str, color: Rgba, _kind: &'static str) -> AnyElement {
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(5.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .child(mono(label, 10.5, color, FontWeight::SEMIBOLD))
        .into_any_element()
}
