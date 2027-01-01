//! Shared settings sidebar (used by 03 WebDAV and 07 Appearance pages).

use crate::app::{ApilogueApp, SettingsTab, View};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

fn nav_label(t: &Tokens, label: &'static str) -> AnyElement {
    div()
        .px(px(10.))
        .pt(px(4.))
        .pb(px(6.))
        .child(section_label(label, t.text_faint))
        .into_any_element()
}

fn nav_item(t: &Tokens, ic: Ic, label: &'static str, active: bool, badge_dot: bool) -> Div {
    let mut el = row()
        .relative()
        .h(px(34.))
        .px(px(10.))
        .gap(px(9.))
        .mb(px(2.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel));
    if active {
        el = el
            .bg(t.sel)
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(8.))
                    .w(px(2.))
                    .h(px(18.))
                    .rounded(px(1.))
                    .bg(t.accent),
            )
            .child(icon(ic, t.accent_text, 15.))
            .child(semibold(label, 12.5, t.text));
    } else {
        el = el
            .child(icon(ic, t.text_muted, 15.))
            .child(normal(label, 12.5, t.text_2));
    }
    if badge_dot {
        el = el.child(div().flex_1()).child(crate::ui::dot(6., t.accent));
    }
    el
}

pub fn settings_page(
    t: &Tokens,
    active: SettingsTab,
    main: AnyElement,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;

    let nav = col()
        .flex_none()
        .w(px(226.))
        .min_h(px(0.))
        .h_full()
        .bg(t.sidebar)
        .border_r_1()
        .border_color(t.line)
        .pt(px(14.))
        .px(px(10.))
        .child(nav_label(&t, "应用"))
        .child(nav_item(&t, Ic::Settings, "通用", false, false))
        .child(
            nav_item(&t, Ic::Sun, "外观与语言", active == SettingsTab::Appearance, false)
                .id("nav-appearance")
                .role(Role::Tab)
                .aria_selected(active == SettingsTab::Appearance)
                .aria_label(crate::i18n::tr("外观与语言"))
                .accessibility_id("settings-nav-appearance")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Settings(SettingsTab::Appearance), cx)
                })),
        )
        .child(
            nav_item(&t, Ic::Wifi, "代理与网络", active == SettingsTab::Network, false)
                .id("nav-network")
                .role(Role::Tab)
                .aria_selected(active == SettingsTab::Network)
                .aria_label(crate::i18n::tr("代理与网络"))
                .accessibility_id("settings-nav-network")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Settings(SettingsTab::Network), cx)
                })),
        )
        .child(
            nav_item(&t, Ic::Command, "快捷键", active == SettingsTab::Shortcuts, false)
                .id("nav-shortcuts")
                .role(Role::Tab)
                .aria_selected(active == SettingsTab::Shortcuts)
                .aria_label(crate::i18n::tr("快捷键"))
                .accessibility_id("settings-nav-shortcuts")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Settings(SettingsTab::Shortcuts), cx)
                })),
        )
        .child(
            nav_item(&t, Ic::Terminal, "本地 Mock 服务", active == SettingsTab::Mock, false)
                .id("nav-mock")
                .role(Role::Tab)
                .aria_selected(active == SettingsTab::Mock)
                .aria_label(crate::i18n::tr("本地 Mock 服务"))
                .accessibility_id("settings-nav-mock")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Settings(SettingsTab::Mock), cx)
                })),
        )
        .child(div().h(px(12.)))
        .child(nav_label(&t, "数据"))
        .child(
            nav_item(&t, Ic::Cloud, "WebDAV 同步", active == SettingsTab::WebDav, true)
                .id("nav-webdav")
                .role(Role::Tab)
                .aria_selected(active == SettingsTab::WebDav)
                .aria_label(crate::i18n::tr("WebDAV 同步"))
                .accessibility_id("settings-nav-webdav")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Settings(SettingsTab::WebDav), cx)
                })),
        )
        .child(nav_item(&t, Ic::Download, "在线更新", false, false))
        .child(
            nav_item(&t, Ic::Database, "数据与备份", active == SettingsTab::Data, false)
                .id("nav-data")
                .role(Role::Tab)
                .aria_selected(active == SettingsTab::Data)
                .aria_label(crate::i18n::tr("数据与备份"))
                .accessibility_id("settings-nav-data")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Settings(SettingsTab::Data), cx)
                })),
        )
        .child(div().h(px(12.)))
        .child(nav_label(&t, "其他"))
        .child(
            nav_item(&t, Ic::Info, "关于 Apilogue", active == SettingsTab::About, false)
                .id("nav-about")
                .role(Role::Tab)
                .aria_selected(active == SettingsTab::About)
                .aria_label(crate::i18n::tr("关于 Apilogue"))
                .accessibility_id("settings-nav-about")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Settings(SettingsTab::About), cx)
                })),
        )
        .child(div().flex_1())
        .child(
            row()
                .h(px(40.))
                .mx(px(-10.))
                .px(px(18.))
                .gap(px(7.))
                .border_t_1()
                .border_color(t.line)
                .child(dot(6., t.ok))
                .child(normal("本地模式 · 无云端账号", 11., t.text_faint)),
        );

    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_row()
        .child(nav)
        .child(main)
        .into_any_element()
}

/// Page header used inside settings pages.
pub fn page_head(
    t: &Tokens,
    title: &'static str,
    subtitle: &'static str,
    right: Option<AnyElement>,
) -> AnyElement {
    let mut row_el = row()
        .items_start()
        .gap(px(12.))
        .mb(px(14.))
        .child(
            col()
                .child(bold(title, 18., t.text))
                .child(div().mt(px(4.)).child(normal(subtitle, 12., t.text_muted))),
        )
        .child(div().flex_1());
    if let Some(right) = right {
        row_el = row_el.child(div().pt(px(2.)).child(right));
    }
    row_el.into_any_element()
}
