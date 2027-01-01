//! 07 · 外观与语言（主题设置）

use crate::app::{ApilogueApp, SettingsTab};
use crate::i18n::Language;
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::{tokens, tokens_from_custom, ThemeMode, Tokens};
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let current_name = app.current_theme_name();
    let current_mode = app.current_theme_mode_label();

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
                        format!("当前：{} · {}", current_name, current_mode),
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
                                .child(theme_card(app, &t, cx))
                                .child(display_card(app, &t, cx))
                                .child(live_preview_card(app, &t)),
                        )
                        .child(right_column(app, &t)),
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

fn preview_tokens(t: &Tokens, p: &Tokens) -> AnyElement {
    div()
        .w_full()
        .h(px(138.))
        .rounded(px(8.))
        .overflow_hidden()
        .border_1()
        .border_color(t.line)
        .child(mini(p))
        .into_any_element()
}

fn preview_theme(t: &Tokens, mode: ThemeMode) -> AnyElement {
    preview_tokens(t, &tokens(mode))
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

fn tmeta(t: &Tokens, name: &str, sub: &str, active: bool) -> AnyElement {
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

fn theme_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let active_theme = app.theme;
    let follow = app.follow_system_theme;
    let active_custom_present = !follow && app.current_custom_theme().is_some();

    let mut cards = row().flex_wrap().items_stretch().gap(px(10.));
    for mode in ThemeMode::ALL {
        let active = !follow && !active_custom_present && active_theme == mode;
        let id = match mode {
            ThemeMode::Dark => "theme-dark",
            ThemeMode::Light => "theme-light",
            ThemeMode::HighContrast => "theme-high-contrast",
            ThemeMode::Warm => "theme-warm",
            ThemeMode::Oled => "theme-oled",
        };
        let card_el = tcard_base(&t, active)
            .id(id)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_theme(mode, cx)))
            .child(preview_theme(&t, mode))
            .child(tmeta(&t, mode.name(), mode.mode_label(), active));
        cards = cards.child(card_el);
    }

    let auto_active = follow;
    let auto_sub = if auto_active {
        format!("当前系统：{}", active_theme.name())
    } else {
        "随系统深浅色实时切换".to_string()
    };
    let auto_card = tcard_base(&t, auto_active)
        .id("theme-auto")
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, window, cx| {
            this.set_follow_system_theme(true, window, cx)
        }))
        .child(preview_auto(&t))
        .child(tmeta(&t, "跟随系统", &auto_sub, auto_active));
    cards = cards.child(auto_card);

    // THM-12: imported custom themes with per-card export / delete.
    let mut custom_cards = row().flex_wrap().items_stretch().gap(px(10.));
    for data in &app.custom_themes {
        let active = !follow
            && app.active_custom_theme.as_deref() == Some(data.id.as_str())
            && app.current_custom_theme().is_some();
        let preview = tokens_from_custom(data).unwrap_or_else(|| tokens(ThemeMode::Dark));
        let sub = if data.mode.eq_ignore_ascii_case("light") {
            "自定义 · 亮色"
        } else {
            "自定义 · 深色"
        };
        let activate_id = data.id.clone();
        let body = tcard_base(&t, active)
            .id(SharedString::from(format!("theme-custom-{}", data.id)))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.activate_custom_theme(&activate_id, cx)
            }))
            .child(preview_tokens(&t, &preview))
            .child(tmeta(&t, &data.name_zh, sub, active));
        let export_arg = data.id.clone();
        let delete_arg = data.id.clone();
        let actions = row()
            .gap(px(6.))
            .child(
                button(&t, BtnKind::Secondary, Some(Ic::Download), "导出", 26., false)
                    .id(SharedString::from(format!("theme-custom-export-{}", data.id)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.export_theme_file(&export_arg, window, cx)
                    })),
            )
            .child(
                button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "删除", 26., false)
                    .id(SharedString::from(format!("theme-custom-delete-{}", data.id)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.delete_custom_theme(&delete_arg, cx)
                    })),
            );
        custom_cards = custom_cards.child(
            col()
                .flex_none()
                .w(px(204.))
                .gap(px(6.))
                .child(body)
                .child(actions),
        );
    }

    let mut custom_section = col()
        .px(px(16.))
        .pt(px(12.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Layers, t.text_faint, 12.))
                .child(semibold(
                    format!("自定义主题（{}）", app.custom_themes.len()),
                    11.5,
                    t.text_2,
                ))
                .child(normal(
                    "仅保存在本机 · 不随数据包 / WebDAV 同步",
                    10.5,
                    t.text_faint,
                )),
        );
    if app.custom_themes.is_empty() {
        custom_section = custom_section.child(normal(
            "尚未导入自定义主题；点击上方「导入主题」选择 .apilogue-theme.json 文件，导入后可随时删除恢复默认。",
            10.5,
            t.text_faint,
        ));
    } else {
        custom_section = custom_section.child(custom_cards);
    }

    let feedback = app.theme_feedback.as_ref().map(|(ok, message)| {
        let (ic, color, bg) = if *ok {
            (Ic::Check, t.ok_text, t.ok_soft)
        } else {
            (Ic::Alert, t.danger_text, t.danger_soft)
        };
        row()
            .items_start()
            .gap(px(7.))
            .mx(px(16.))
            .mt(px(10.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(8.))
            .bg(bg)
            .child(icon(ic, color, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(message.clone(), 11., color)),
            )
            .into_any_element()
    });

    let toolbar = row()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(10.))
        .child(
            row()
                .gap(px(6.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Upload), "导入主题", 28., false)
                        .id("theme-import-open")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_theme_import(window, cx)
                        })),
                )
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Download),
                        "导出当前主题",
                        28.,
                        false,
                    )
                    .id("theme-export-current")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.export_current_theme(window, cx)
                    })),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Code), "主题模板", 28., false)
                        .id("theme-export-template")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.export_theme_template(window, cx)
                        })),
                ),
        )
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "主题文件 .apilogue-theme.json · schema v1 · SHA-256 校验；同名自定义主题覆盖前会先提示",
                10.5,
                t.text_faint,
            )),
        );

    let mut theme_card_el = card(&t)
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
                .child(normal(
                    format!(
                        "内置 {} 套 + 跟随系统 + 自定义 {} 套 · 点击即时生效",
                        ThemeMode::ALL.len(),
                        app.custom_themes.len()
                    ),
                    11.,
                    t.text_faint,
                )),
        )
        .child(toolbar)
        .child(
            cards
                .px(px(16.))
                .pt(px(12.)),
        )
        .child(custom_section);
    if let Some(feedback) = feedback {
        theme_card_el = theme_card_el.child(feedback);
    }
    theme_card_el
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
                        "主题由语义 Token 驱动：新增内置主题只需添加 themes/<id>.json 资源文件；THM-12 自定义主题可从主题文件导入 / 导出，带 schema 版本与 SHA-256 校验，仅保存在本机。跟随系统会监听系统深浅色变化并实时切换。",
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

    let mut language_chips = row().gap(px(4.));
    for language in Language::ALL {
        let active = !app.follow_system_language && app.language == language;
        let base = row()
            .id(SharedString::from(format!("language-{}", language.id())))
            .h(px(28.))
            .px(px(8.))
            .gap(px(4.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_language(language, cx)));
        let chip = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 11.))
                .child(normal(language.label(), 11., t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .hover(move |s| s.bg(t.panel_2))
                .child(normal(language.label(), 11., t.text_muted))
        };
        language_chips = language_chips.child(chip);
    }
    let language_controls = col().gap(px(6.)).child(language_chips).child(
        row()
            .id("language-follow-system")
            .h(px(26.))
            .px(px(6.))
            .gap(px(6.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_follow_system_language(cx)))
            .child(checkbox_box(app.follow_system_language, &t))
            .child(normal(
                "跟随系统语言",
                11.,
                if app.follow_system_language {
                    t.accent_text
                } else {
                    t.text_muted
                },
            )),
    );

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
                                .child(language_controls)
                                .child(normal(
                                    "简体中文 / English 随安装包内置 · 切换立即生效",
                                    10.5,
                                    t.text_faint,
                                )),
                        ),
                )
                .child({
                    let enabled = app.tray_enabled;
                    row()
                        .id("display-tray-toggle")
                        .items_start()
                        .gap(px(9.))
                        .p(px(9.))
                        .rounded(px(9.))
                        .bg(if enabled { t.accent_soft } else { t.panel_2 })
                        .border_1()
                        .border_color(if enabled { t.accent_line } else { t.line })
                        .cursor_pointer()
                        .hover(move |s| s.border_color(t.accent_line))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_tray_enabled(cx)))
                        .child(checkbox_box(enabled, &t))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(3.))
                                .child(semibold(
                                    "系统托盘（最小化到托盘）",
                                    11.5,
                                    if enabled { t.accent_text } else { t.text },
                                ))
                                .child(paragraph(
                                    "启用后点击窗口最小化会隐藏到系统托盘：单击 / 双击托盘图标恢复窗口，右键菜单可「显示主窗口」或「退出 Apilogue」；关闭后最小化恢复正常行为。当前平台支持：Windows（其他平台为无操作占位）。",
                                    10.,
                                    t.text_muted,
                                )),
                        )
                })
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

fn live_preview_card(app: &ApilogueApp, t: &Tokens) -> AnyElement {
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
                        app.current_theme_name(),
                        app.current_theme_mode_label()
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

fn swatch(t: &Tokens, label: &'static str, color: Rgba) -> AnyElement {
    let hex = if color.a >= 1.0 {
        format!(
            "#{:02X}{:02X}{:02X}",
            ((color.r * 255.0).round() as u8),
            ((color.g * 255.0).round() as u8),
            ((color.b * 255.0).round() as u8)
        )
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            ((color.r * 255.0).round() as u8),
            ((color.g * 255.0).round() as u8),
            ((color.b * 255.0).round() as u8),
            ((color.a * 255.0).round() as u8)
        )
    };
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

fn right_column(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let t = *t;

    let swatches: [(&'static str, Rgba); 8] = [
        ("背景", t.bg),
        ("面板", t.panel),
        ("文本", t.text),
        ("次文本", t.text_muted),
        ("主色", t.accent),
        ("POST", t.m_post),
        ("危险", t.danger),
        ("语法 Key", t.syn_key),
    ];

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
                    format!("{} · 只读", app.current_theme_name()),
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
                        .child(swatch(&t, swatches[0].0, swatches[0].1))
                        .child(swatch(&t, swatches[1].0, swatches[1].1)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(swatch(&t, swatches[2].0, swatches[2].1))
                        .child(swatch(&t, swatches[3].0, swatches[3].1)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(swatch(&t, swatches[4].0, swatches[4].1))
                        .child(swatch(&t, swatches[5].0, swatches[5].1)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(swatch(&t, swatches[6].0, swatches[6].1))
                        .child(swatch(&t, swatches[7].0, swatches[7].1)),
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
                        .child(bold("内置主题与扩展", 12.5, t.text)),
                )
                .child(normal("已内置 5 套 · THM-11", 11., t.text_faint)),
        )
        .child(plan_row(
            [rgb(0x0a0a0a), rgb(0xffffff), rgb(0xffd400)],
            "高对比度",
            "已内置",
            true,
        ))
        .child(plan_row(
            [rgb(0xf5ecd9), rgb(0x3b2f26), rgb(0xc2703d)],
            "暖色护眼",
            "已内置",
            true,
        ))
        .child(plan_row(
            [rgb(0x000000), rgb(0x34d399), rgb(0xe5e7eb)],
            "OLED 纯黑",
            "已内置",
            true,
        ))
        .child(plan_row(
            [t.panel, t.panel_2, t.panel_3],
            "自定义主题导入 / 导出",
            "已支持",
            true,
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
