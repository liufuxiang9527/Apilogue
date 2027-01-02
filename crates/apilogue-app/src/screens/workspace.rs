//! 01 · 请求工作区（深色主界面）

use crate::app::{
    charset_key_label, collection_matches_filter, describe_auth, env_viewer_value,
    environment_variable_counts, favorite_first_order, folder_matches_filter,
    format_raw_headers, hex_dump, history_matches, html_preview_text, json_path_child,
    locate_response_match, oauth_token_status_text, redact_sensitive_url,
    request_matches_filter, response_search_analysis, ApilogueApp,
    AuthKind, AuthLocation, BodyMode, CollectionModalTab, ContextMenuTarget, DragItem,
    DuplicateSendPolicy,
    MainScreen, OAuthFlowKind, OAuthFlowTarget, RESPONSE_CHARSET_OPTIONS, PendingAction, RenameTarget, RequestBodyKind,
    RequestHttpVersion, RequestTab, ResponseFieldCopy, ResponseState, ResponseTab,
    SNAPSHOT_MAX_BODY_CHARS, ScriptTarget, SettingsTab, SidebarTab, SyncStatus, UnsavedChoice,
    VariableReferenceInfo, View, variable_counts,
};
use apilogue_storage::{
    CollectionData, FolderData, HistoryEntry, RequestData, ResponseLayout, ResponseViewData,
    TrashKind,
};
use crate::icons::{icon, Ic};
use crate::script_snippets::{ScriptSnippetTarget, SCRIPT_SNIPPETS};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::{human_size, InlineSpan, MarkdownBlock, Method as CoreMethod, TableAlign};
use apilogue_http::HttpResponseData;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::*;
use crate::scale::px;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// UX-20: text payload dragged out of the app as a real file (GPUI's external
/// drag payload supports files), e.g. response body → `response-body.txt`.
#[derive(Clone)]
struct DragOutText {
    text: String,
    path: PathBuf,
}

/// Floating ghost shown under the pointer while dragging a request / folder.
struct DragGhost {
    name: String,
    is_folder: bool,
    pos: Point<Pixels>,
    t: Tokens,
}

impl DragGhost {
    fn new(item: &DragItem, pos: Point<Pixels>, t: &Tokens) -> Self {
        Self {
            name: item.name.clone(),
            is_folder: item.is_folder,
            pos,
            t: *t,
        }
    }

    fn label(name: impl Into<String>, pos: Point<Pixels>, t: &Tokens) -> Self {
        Self {
            name: name.into(),
            is_folder: false,
            pos,
            t: *t,
        }
    }
}

/// Small tooltip view used by toolbar drag handles.
struct TextTip {
    text: String,
    t: Tokens,
}

impl Render for TextTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.t;
        div()
            .px(px(8.))
            .py(px(5.))
            .rounded(px(6.))
            .bg(t.panel_3)
            .border_1()
            .border_color(t.line_2)
            .child(normal(self.text.clone(), 10.5, t.text_2))
    }
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let t = self.t;
        div()
            .pl(self.pos.x - px(76.))
            .pt(self.pos.y - px(14.))
            .child(
                row()
                    .h(px(28.))
                    .px(px(10.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .bg(t.panel_3)
                    .border_1()
                    .border_color(t.accent_line)
                    .child(icon(
                        if self.is_folder { Ic::Folder } else { Ic::File },
                        t.accent_text,
                        12.,
                    ))
                    .child(raw_normal(self.name.clone(), 11.5, t.text)),
            )
    }
}

/// Hover tooltip for a variable pill in the request variable bar (ENV-07).
struct VariableTip {
    t: Tokens,
    name: String,
    defined: bool,
    secret: bool,
    source: &'static str,
    value: String,
    has_cycle: bool,
}

impl Render for VariableTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.t;
        let token = format!("{{{{{}}}}}", self.name);
        let mut panel = col()
            .w(px(292.))
            .p(px(10.))
            .gap(px(6.))
            .rounded(px(9.))
            .bg(t.panel_3)
            .border_1()
            .border_color(t.line_2);
        panel = panel.child(
            row()
                .gap(px(6.))
                .items_center()
                .child(icon(
                    if self.defined { Ic::Check } else { Ic::Alert },
                    if self.defined { t.accent_text } else { t.warn_text },
                    11.,
                ))
                .child(mono(
                    token.clone(),
                    11.5,
                    if self.defined {
                        t.accent_text
                    } else {
                        t.warn_text
                    },
                    FontWeight::SEMIBOLD,
                )),
        );
        if self.defined {
            panel = panel.child(
                row()
                    .gap(px(5.))
                    .items_center()
                    .child(tag(
                        &t,
                        if self.secret { t.warn_text } else { t.text_muted },
                        if self.secret { t.warn_soft } else { t.input },
                        if self.secret {
                            format!("Secret · {}", self.source)
                        } else {
                            format!("来源：{}", self.source)
                        },
                    ))
                    .child(normal(
                        if self.has_cycle {
                            "循环引用"
                        } else {
                            "已定义"
                        },
                        10.,
                        if self.has_cycle {
                            t.warn_text
                        } else {
                            t.text_faint
                        },
                    )),
            );
            panel = panel.child(normal("当前值", 10., t.text_faint));
            let display = if self.secret {
                "••••••••（Secret 变量，已掩码）".to_string()
            } else if self.value.is_empty() {
                "（未填写）".to_string()
            } else {
                self.value.clone()
            };
            panel = panel.child(
                div()
                    .max_w(px(272.))
                    .child(display)
                    .text_size(px(11.))
                    .text_color(t.text)
                    .font_family(mono_family())
                    .line_height(relative(1.45)),
            );
            if self.secret {
                panel = panel.child(paragraph(
                    "Secret 值在悬浮提示中始终掩码显示，可在环境页点击眼睛查看。",
                    10.,
                    t.text_faint,
                ));
            }
            if self.has_cycle {
                panel = panel.child(paragraph(
                    "该变量值存在循环引用，占位符会保留原文并在发送前警告。",
                    10.,
                    t.warn_text,
                ));
            }
        } else {
            panel = panel.child(paragraph(
                format!(
                    "未在当前环境、集合变量或全局变量中定义。发送请求时会保留 {token} 原文并给出未定义警告。"
                ),
                11.,
                t.text_muted,
            ));
        }
        panel
    }
}

/// Variable highlight strip under the URL bar (ENV-07 / ENV-16): defined
/// variables use accent chips, undefined ones use warning chips; hovering a
/// chip shows its current value / definition source.
fn variable_reference_strip(
    infos: &[VariableReferenceInfo],
    t: &Tokens,
) -> AnyElement {
    let t = *t;
    let mut strip = row()
        .id("request-variable-bar")
        .w_full()
        .min_w(px(0.))
        .mb(px(8.))
        .gap(px(6.))
        .items_center()
        .flex_wrap()
        .child(
            row()
                .flex_none()
                .gap(px(4.))
                .items_center()
                .child(icon(Ic::Braces, t.text_faint, 11.))
                .child(normal("变量", 10.5, t.text_faint)),
        );
    for (idx, info) in infos.iter().enumerate() {
        let defined = info.defined;
        let (fg, bg, border, ic) = if defined {
            (t.accent_text, t.accent_soft, t.accent_line, Ic::Check)
        } else {
            (t.warn_text, t.warn_soft, t.line, Ic::Alert)
        };
        let mut chip = row()
            .id(SharedString::from(format!("var-chip-{idx}")))
            .h(px(22.))
            .px(px(7.))
            .gap(px(4.))
            .items_center()
            .rounded(px(6.))
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(icon(ic, fg, 10.))
            .child(mono(
                format!("{{{{{}}}}}", info.name),
                10.5,
                fg,
                FontWeight::SEMIBOLD,
            ));
        if !defined {
            chip = chip.child(normal("未定义", 10., fg));
        } else if info.secret {
            chip = chip.child(icon(Ic::Lock, fg, 9.));
        }
        let tip = info.clone();
        chip = chip.tooltip(move |_window, cx| {
            let tip = tip.clone();
            let view = cx.new(|_| VariableTip {
                t,
                name: tip.name,
                defined: tip.defined,
                secret: tip.secret,
                source: tip.source,
                value: tip.value,
                has_cycle: tip.has_cycle,
            });
            view.into()
        });
        strip = strip.child(chip);
    }
    strip.into_any_element()
}

/// Floating variable autocomplete popup for `{{` input (ENV-06). Anchored near
/// the request editor; clicking an item or pressing Enter inserts `{{name}}`.
pub fn variable_completion_overlay(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(state) = &app.var_completion else {
        return div().into_any_element();
    };
    let api_mode = state.mode == crate::app::CompletionMode::ScriptApi;
    let selected = if state.items.is_empty() {
        0
    } else {
        state.selected.min(state.items.len() - 1)
    };
    let mut list = col()
        .id("var-completion-scroll")
        .w_full()
        .max_h(px(224.))
        .overflow_y_scroll()
        .track_scroll(&app.var_completion_scroll)
        .px(px(4.))
        .py(px(4.))
        .gap(px(1.));
    for (idx, item) in state.items.iter().enumerate() {
        let active = idx == selected;
        let display_value = if item.secret {
            "••••••••".to_string()
        } else if item.source == "动态" {
            "发送时自动生成".to_string()
        } else if item.value.is_empty() {
            "（未填写）".to_string()
        } else {
            item.value.clone()
        };
        let mut row_el = row()
            .id(SharedString::from(format!("var-completion-{idx}")))
            .h(px(30.))
            .px(px(8.))
            .gap(px(6.))
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                this.select_variable_completion(idx, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.select_and_accept_variable_completion(idx, window, cx);
                }),
            )
            .child(icon(
                if api_mode { Ic::Code } else { Ic::Braces },
                if active { t.accent_text } else { t.text_muted },
                11.,
            ))
            .child(mono(
                if api_mode {
                    item.name.clone()
                } else {
                    format!("{{{{{}}}}}", item.name)
                },
                11.,
                if active { t.accent_text } else { t.text },
                FontWeight::SEMIBOLD,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(mono(display_value, 10., t.text_faint, FontWeight::NORMAL).truncate()),
            );
        if item.secret {
            row_el = row_el.child(icon(Ic::Lock, t.warn_text, 9.));
        }
        row_el = row_el.child(tag(
            &t,
            if item.source == "动态" || item.source == "API" {
                t.accent_text
            } else if item.secret {
                t.warn_text
            } else {
                t.text_muted
            },
            if item.source == "动态" || item.source == "API" {
                t.accent_soft
            } else if item.secret {
                t.warn_soft
            } else {
                t.input
            },
            item.source,
        ));
        if active {
            row_el = row_el.bg(t.accent_soft);
        }
        list = list.child(row_el);
    }
    if state.items.is_empty() {
        list = list.child(
            row()
                .px(px(8.))
                .py(px(14.))
                .justify_center()
                .child(normal(
                    if api_mode {
                        format!("没有匹配「pm.{}」的 API", state.query)
                    } else {
                        format!("没有匹配「{}」的变量", state.query)
                    },
                    11.,
                    t.text_faint,
                )),
        );
    }

    let header = row()
        .justify_between()
        .items_center()
        .px(px(10.))
        .py(px(7.))
        .border_b_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(5.))
                .items_center()
                .child(icon(
                    if api_mode { Ic::Code } else { Ic::Braces },
                    t.accent_text,
                    12.,
                ))
                .child(semibold(
                    if api_mode { "脚本 API 补全" } else { "变量补全" },
                    11.,
                    t.text_2,
                )),
        )
        .child(normal(
            if api_mode {
                if state.query.is_empty() {
                    format!("{} 个 pm API", state.items.len())
                } else {
                    format!("「pm.{}」· {} 个匹配", state.query, state.items.len())
                }
            } else if state.query.is_empty() {
                format!("{} 个可用变量", state.items.len())
            } else {
                format!("「{}」· {} 个匹配", state.query, state.items.len())
            },
            10.,
            t.text_faint,
        ));
    let footer = row()
        .justify_between()
        .items_center()
        .px(px(10.))
        .py(px(6.))
        .border_t_1()
        .border_color(t.line)
        .child(normal("↑↓ 选择 · Enter 插入 · Esc 关闭", 9.5, t.text_faint))
        .child(normal(
            format!(
                "{}/{}",
                if state.items.is_empty() {
                    0
                } else {
                    selected + 1
                },
                state.items.len()
            ),
            9.5,
            t.text_faint,
        ));

    col()
        .id("var-completion-panel")
        .absolute()
        .top(px(252.))
        .left(px(330.))
        .w(px(360.))
        .rounded(px(10.))
        .bg(t.panel)
        .border_1()
        .border_color(t.accent_line)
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
        .child(list)
        .child(footer)
        .into_any_element()
}

const LINE_H: f32 = 23.5;
const MAX_BODY_CHARS: usize = 200_000;
/// Rows per response Body page (RES-11) and line limit for the Preview text.
pub(crate) const RESPONSE_PAGE_SIZE: usize = 400;
/// Hard cap on indexed response lines; keeps huge newline-heavy bodies bounded.
const MAX_TOTAL_LINES: usize = 20_000;
/// Maximum bytes rendered in the Hex body view (RES-12; 384 lines of 16 bytes,
/// leaving room for the truncation note inside the 400-line render limit).
const MAX_HEX_BYTES: usize = 6_144;
/// Width of the response code gutter (line numbers + JSON fold toggles).
const CODE_GUTTER_WIDTH: f32 = 50.0;

/// Pretty sample response shown before the first request is sent (design 01).
pub const SAMPLE_RESPONSE_TEXT: &str = "{\n  \"id\": \"usr_8f3a2c\",\n  \"name\": \"林知夏\",\n  \"email\": \"zhixia@example.com\",\n  \"role\": \"admin\",\n  \"status\": \"active\",\n  \"createdAt\": \"2026-12-26T08:14:22Z\"\n}";
const SAMPLE_RESPONSE_RAW: &str = r#"{"id":"usr_8f3a2c","name":"林知夏","email":"zhixia@example.com","role":"admin","status":"active","createdAt":"2026-12-26T08:14:22Z"}"#;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(tabstrip(app, &t, cx))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .flex()
                .flex_row()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .h_full()
                        .w(px(app.sidebar_width as f32))
                        .child(sidebar(app, &t, cx))
                        .child(sidebar_resize_handle(app, &t, cx)),
                )
                .child(main_panels(app, &t, cx)),
        )
        .into_any_element()
}

/// Drag handle on the right edge of the sidebar (COL-11).
fn sidebar_resize_handle(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let dragging = app.dragging_sidebar;
    div()
        .id("sidebar-resize-handle")
        .absolute()
        .top(px(0.))
        .bottom(px(0.))
        .right(px(0.))
        .w(px(6.))
        .flex()
        .justify_end()
        .cursor_col_resize()
        .hover(move |s| s.bg(t.panel_2))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.begin_sidebar_drag(f32::from(event.position.x), cx);
            }),
        )
        .child(
            div()
                .w(px(2.))
                .h_full()
                .bg(if dragging { t.accent } else { t.line }),
        )
        .into_any_element()
}

/* ----------------------------- tab strip ----------------------------- */

fn tabstrip(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let env_name = app.active_env_name();
    let mut tabs = row()
        .id("tab-strip-scroll")
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .overflow_x_scroll()
        .border_l_1()
        .border_color(t.line);
    for id in &app.open_tabs {
        if let Some(req) = app.find_request(id) {
            let active = app.active_request.as_deref() == Some(id.as_str());
            tabs = tabs.child(tab(&t, cx, req, active, active && app.dirty));
        }
    }
    tabs = tabs.child(
        div()
            .id("tab-add-request")
            .flex_none()
            .w(px(36.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, window, cx| {
                this.add_request_in_active_collection(window, cx)
            }))
            .child(icon(Ic::Plus, t.text_muted, 13.)),
    );
    row()
        .flex_none()
        .h(px(40.))
        .w_full()
        .bg(t.panel)
        .border_b_1()
        .border_color(t.line)
        .pl(px(10.))
        .child(tabs)
        .child(
            div()
                .id("tab-overflow-btn")
                .flex_none()
                .h_full()
                .w(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .border_l_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_tab_menu(cx)))
                .child(mono(
                    app.open_tabs.len().to_string(),
                    10.5,
                    if app.show_tab_menu { t.accent_text } else { t.text_muted },
                    FontWeight::SEMIBOLD,
                ))
                .child(icon(
                    Ic::ChevDown,
                    if app.show_tab_menu { t.accent_text } else { t.text_muted },
                    10.,
                )),
        )
        .child(
            div().pr(px(12.)).child(
                row()
                    .id("env-select")
                    .h(px(28.))
                    .px(px(9.))
                    .gap(px(7.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if app.show_env_menu { t.accent_line } else { t.line })
                    .bg(if app.show_env_menu { t.accent_soft } else { t.panel })
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_env_menu(cx)))
                    .child(dot(7., t.accent))
                    .child(normal("环境", 12., t.text_muted))
                    .child(semibold(
                        env_name,
                        12.,
                        if app.show_env_menu { t.accent_text } else { t.text },
                    ))
                    .child(icon(
                        Ic::ChevDown,
                        if app.show_env_menu { t.accent_text } else { t.text_muted },
                        10.,
                    )),
            ),
        )
        .into_any_element()
}

fn tab(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    entry: &RequestData,
    active: bool,
    dirty: bool,
) -> AnyElement {
    let core = CoreMethod::from_name(&entry.method).unwrap_or(CoreMethod::Get);
    let m = ui_method(core);
    let open_key = SharedString::from(format!("tab-open-{}", entry.id));
    let close_key = SharedString::from(format!("tab-close-{}", entry.id));
    let open_id = entry.id.clone();
    let close_id = entry.id.clone();
    let tab_menu_id = entry.id.clone();

    let label = if active {
        raw_semibold(entry.name.clone(), 12.5, t.text)
    } else {
        raw_normal(entry.name.clone(), 12.5, t.text_muted)
    };
    let mut main = row()
        .id(open_key)
        .role(Role::Tab)
        .aria_selected(active)
        .aria_label(format!("请求标签 {}，{}", entry.method, entry.name))
        .h_full()
        .pl(px(14.))
        .pr(px(7.))
        .gap(px(8.))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_request(open_id.clone(), window, cx);
        }))
        .child(method_tag(t, m, 17., 34., 9.))
        .child(label);
    if dirty {
        main = main.child(
            div()
                .id(SharedString::from(format!("tab-dirty-{}", entry.id)))
                .child(dot(6., t.warn)),
        );
    }
    let mut el = row()
        .id(SharedString::from(format!("tab-wrap-{}", entry.id)))
        .relative()
        .flex_none()
        .h_full()
        .border_r_1()
        .border_color(t.line)
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.open_context_menu(
                    ContextMenuTarget::Tab(tab_menu_id.clone()),
                    f32::from(event.position.x),
                    f32::from(event.position.y),
                    cx,
                );
            }),
        )
        .child(main)
        .child(
            div()
                .id(close_key)
                .role(Role::Button)
                .aria_label(format!("关闭标签 {}", entry.name))
                .h_full()
                .pl(px(2.))
                .pr(px(10.))
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_tab(&close_id, window, cx);
                }))
                .child(icon(Ic::Close, if active { t.text_muted } else { t.text_faint }, 10.)),
        );
    if active {
        el = el.bg(t.bg).child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .h(px(2.))
                .bg(t.accent),
        );
    }
    el.into_any_element()
}

/* ----------------------------- sidebar ----------------------------- */

fn sidebar(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let collections_active = app.sidebar_tab == SidebarTab::Collections;
    let history_active = app.sidebar_tab == SidebarTab::History;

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
            seg_btn(Ic::Layers, "集合", collections_active)
                .id("seg-collections")
                .role(Role::Tab)
                .aria_selected(collections_active)
                .aria_label(crate::i18n::tr("集合"))
                .accessibility_id("sidebar-tab-collections")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_sidebar_tab(SidebarTab::Collections, cx);
                })),
        )
        .child(
            seg_btn(Ic::Globe, "环境", false)
                .id("seg-env")
                .role(Role::Tab)
                .aria_selected(false)
                .aria_label(crate::i18n::tr("环境"))
                .accessibility_id("sidebar-tab-environment")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go(View::Main(MainScreen::Environment), cx)
                })),
        )
        .child(
            seg_btn(Ic::History, "历史", history_active)
                .id("seg-history")
                .role(Role::Tab)
                .aria_selected(history_active)
                .aria_label(crate::i18n::tr("历史"))
                .accessibility_id("sidebar-tab-history")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_sidebar_tab(SidebarTab::History, cx);
                })),
        );

    let body: AnyElement = if history_active {
        let head = row()
            .justify_between()
            .pt(px(10.))
            .pb(px(6.))
            .pl(px(16.))
            .pr(px(8.))
            .child(
                row()
                    .gap(px(6.))
                    .child(normal("历史", 11., t.text_faint))
                    .child(txt(app.history.len().to_string(), 11., t.text_muted, FontWeight::SEMIBOLD)),
            )
            .child(if app.history.is_empty() {
                div().into_any_element()
            } else {
                row()
                    .id("history-clear")
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(4.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_click(cx.listener(|this, _, _, cx| this.clear_history(cx)))
                    .child(icon(Ic::Trash, t.text_faint, 11.))
                    .child(normal("清空", 11., t.text_faint))
                    .into_any_element()
            });

        let query = app.history_search_input.read(cx).value().to_string();
        let search = row()
            .flex_none()
            .mx(px(10.))
            .mb(px(6.))
            .h(px(30.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(7.))
            .bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(icon(Ic::Search, t.text_faint, 11.))
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Input::new(&app.history_search_input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .h(px(26.))
                        .w_full()
                        .text_size(px(11.5))
                        .text_color(t.text),
                ),
            );

        let filtered: Vec<(usize, &HistoryEntry)> = app
            .history
            .iter()
            .enumerate()
            .filter(|(_, entry)| history_matches(entry, &query))
            .collect();
        let mut list = col().px(px(8.)).pb(px(8.)).gap(px(1.));
        if app.history.is_empty() {
            list = list.child(
                col()
                    .items_center()
                    .pt(px(90.))
                    .gap(px(6.))
                    .child(icon(Ic::History, t.text_faint, 20.))
                    .child(normal("暂无请求历史", 11.5, t.text_faint))
                    .child(normal("发送请求后会自动记录", 10.5, t.text_faint)),
            );
        } else if filtered.is_empty() {
            list = list.child(
                col()
                    .items_center()
                    .pt(px(70.))
                    .gap(px(6.))
                    .child(icon(Ic::Search, t.text_faint, 20.))
                    .child(normal("没有匹配的历史记录", 11.5, t.text_faint))
                    .child(normal("尝试修改关键词或清空搜索", 10.5, t.text_faint)),
            );
        } else {
            for (idx, entry) in filtered {
                let method = CoreMethod::from_name(&entry.method).unwrap_or(CoreMethod::Get);
                let m_ui = ui_method(method);
                let (status_txt, status_color) = match entry.status {
                    Some(code) => {
                        let (fg, _, _) = tone_colors(&t, status_tone(code));
                        (code.to_string(), fg)
                    }
                    None => ("失败".to_string(), t.danger_text),
                };
                let mut sub = row()
                    .gap(px(6.))
                    .child(txt(status_txt, 10.5, status_color, FontWeight::SEMIBOLD));
                if let Some(ms) = entry.elapsed_ms {
                    sub = sub.child(normal(format!("{ms} ms"), 10.5, t.text_faint));
                }
                sub = sub.child(normal(entry.time.clone(), 10.5, t.text_faint));
                let method_tag_el = method_tag(&t, m_ui, 17., 34., 9.);
                let main = row()
                    .id(("hist", idx))
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .gap(px(8.))
                    .items_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.restore_history(idx, window, cx);
                    }))
                    .child(method_tag_el)
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(3.))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .child(
                                        normal(redact_sensitive_url(&entry.url), 11.5, t.text_2)
                                            .truncate(),
                                    ),
                            )
                            .child(sub),
                    );
                let save_id = SharedString::from(format!("hist-save-{idx}"));
                let del_id = SharedString::from(format!("hist-del-{idx}"));
                list = list.child(
                    row()
                        .id(SharedString::from(format!("hist-wrap-{idx}")))
                        .h(px(52.))
                        .px(px(4.))
                        .gap(px(1.))
                        .rounded(px(7.))
                        .hover(move |s| s.bg(t.panel))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.open_context_menu(
                                    ContextMenuTarget::History(idx),
                                    f32::from(event.position.x),
                                    f32::from(event.position.y),
                                    cx,
                                );
                            }),
                        )
                        .child(main)
                        .child(tree_btn(
                            &t,
                            cx,
                            save_id,
                            Ic::Save,
                            t.text_faint,
                            move |this, window, cx| this.save_history_as_request(idx, window, cx),
                        ))
                        .child(tree_btn(
                            &t,
                            cx,
                            del_id,
                            Ic::Trash,
                            t.text_faint,
                            move |this, _window, cx| this.delete_history_entry(idx, cx),
                        )),
                );
            }
        }

        col()
            .flex_1()
            .min_h(px(0.))
            .child(head)
            .child(search)
            .child(
                div()
                    .id("history-list")
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .child(list),
            )
            .into_any_element()
    } else {
        let head = row()
            .justify_between()
            .pt(px(10.))
            .pb(px(6.))
            .pl(px(16.))
            .pr(px(8.))
            .child(
                row()
                    .gap(px(6.))
                    .child(normal("集合", 11., t.text_faint))
                    .child(txt(
                        app.collections.len().to_string(),
                        11.,
                        t.text_muted,
                        FontWeight::SEMIBOLD,
                    )),
            )
            .child(
                row()
                    .child(
                        div()
                            .id("runner-open")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go(View::Main(MainScreen::Runner), cx)
                            }))
                            .child(icon_btn(Ic::Play, t.text_muted, 12., 24., t.panel_2)),
                    )
                    .child(
                        div()
                            .id("import-open")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go(View::Main(MainScreen::Import), cx)
                            }))
                            .child(icon_btn(Ic::Upload, t.text_muted, 13., 24., t.panel_2)),
                    )
                    .child(
                        div()
                            .id("curl-import-open")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_curl_import(window, cx)
                            }))
                            .child(icon_btn(Ic::Terminal, t.text_muted, 13., 24., t.panel_2)),
                    )
                    .child(
                        div()
                            .id("smart-paste-open")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.smart_paste_new_request(window, cx)
                            }))
                            .child(icon_btn(Ic::Clipboard, t.text_muted, 13., 24., t.panel_2)),
                    )
                    .child({
                        let has_cookies = !app.cookies.is_empty();
                        let mut open = div()
                            .id("cookies-open")
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_cookies(window, cx)
                            }))
                            .child(icon_btn(
                                Ic::Cookie,
                                if has_cookies {
                                    t.accent_text
                                } else {
                                    t.text_muted
                                },
                                13.,
                                24.,
                                t.panel_2,
                            ));
                        if has_cookies {
                            open = open.child(count_badge(&t, &app.cookies.len().to_string()));
                        }
                        open
                    })
                    .child({
                        let trash_empty = app.trash.is_empty();
                        let mut open = div()
                            .id("trash-open")
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.open_trash(cx)))
                            .child(icon_btn(
                                Ic::Trash,
                                if trash_empty { t.text_muted } else { t.warn_text },
                                13.,
                                24.,
                                t.panel_2,
                            ));
                        if !trash_empty {
                            open = open.child(count_badge(&t, &app.trash.len().to_string()));
                        }
                        open
                    })
                    .child(
                        div()
                            .id("col-new")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.add_collection(cx)))
                            .child(icon_btn(Ic::Plus, t.text_muted, 13., 24., t.panel_2)),
                    ),
            );

        let filter_raw = app.tree_filter_input.read(cx).value().to_string();
        let filter = filter_raw.trim().to_lowercase();
        let filter_row = row()
            .mx(px(8.))
            .mb(px(6.))
            .h(px(30.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(8.))
            .bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(icon(Ic::Search, t.text_faint, 11.))
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Input::new(&app.tree_filter_input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .h(px(26.))
                        .w_full()
                        .text_size(px(11.5))
                        .text_color(t.text),
                ),
            );
        let filter_row = if filter_raw.trim().is_empty() {
            filter_row
        } else {
            filter_row.child(
                div()
                    .id("tree-filter-clear")
                    .cursor_pointer()
                    .rounded(px(5.))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.clear_tree_filter(window, cx)),
                    )
                    .child(icon_btn(Ic::Close, t.text_faint, 10., 20., t.panel_2)),
            )
        };
        let mut list = col().px(px(8.)).pb(px(8.)).gap(px(1.));
        if app.collections.is_empty() {
            list = list.child(
                col()
                    .items_center()
                    .pt(px(52.))
                    .gap(px(6.))
                    .child(icon(Ic::Layers, t.text_faint, 20.))
                    .child(normal("还没有集合", 11.5, t.text_faint))
                    .child(
                        div()
                            .id("col-empty-new")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.add_collection(cx)))
                            .child(semibold("新建集合", 11.5, t.accent_text)),
                    ),
            );
        } else {
            let visible_cols: Vec<usize> = app
                .collections
                .iter()
                .enumerate()
                .filter(|(_, c)| collection_matches_filter(c, &filter))
                .map(|(ci, _)| ci)
                .collect();
            if visible_cols.is_empty() {
                list = list.child(
                    col()
                        .items_center()
                        .pt(px(38.))
                        .gap(px(6.))
                        .child(icon(Ic::Search, t.text_faint, 18.))
                        .child(normal("没有匹配的集合或请求", 11.5, t.text_faint))
                        .child(
                            div()
                                .id("tree-filter-empty-clear")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.clear_tree_filter(window, cx)
                                }))
                                .child(semibold("清除筛选", 11.5, t.accent_text)),
                        ),
                );
            } else {
                let col_order =
                    favorite_first_order(&visible_cols, |&ci| app.collections[ci].favorite);
                let col_count = col_order.len();
                for (pos, oi) in col_order.into_iter().enumerate() {
                    let ci = visible_cols[oi];
                    let collection = &app.collections[ci];
                    let collection_hit =
                        filter.is_empty() || collection.name.to_lowercase().contains(&filter);
                    let collapsed =
                        filter.is_empty() && app.collapsed_collections.contains(&collection.id);
                    list = list.child(collection_group(app, &t, cx, collection, ci, collapsed));
                    if !collapsed {
                        let root_folders: Vec<&FolderData> = collection
                            .folders
                            .iter()
                            .filter(|f| {
                                f.parent_id
                                    .as_deref()
                                    .is_none_or(|pid| !collection.folders.iter().any(|p| p.id == pid))
                                    && (collection_hit || folder_matches_filter(collection, f, &filter))
                            })
                            .collect();
                        let folder_order = favorite_first_order(&root_folders, |f| f.favorite);
                        for fi in folder_order {
                            list = list.child(folder_node(
                                app,
                                &t,
                                cx,
                                collection,
                                root_folders[fi],
                                0,
                                ci,
                                &filter,
                            ));
                        }
                        let root_reqs: Vec<(usize, &RequestData)> = collection
                            .requests
                            .iter()
                            .enumerate()
                            .filter(|(_, req)| {
                                req.folder_id.as_deref().is_none_or(|fid| {
                                    !collection.folders.iter().any(|f| f.id == fid)
                                }) && (collection_hit || request_matches_filter(req, &filter))
                            })
                            .collect();
                        let req_order = favorite_first_order(&root_reqs, |(_, req)| req.favorite);
                        for ri_idx in req_order {
                            let (ri, req) = root_reqs[ri_idx];
                            let active = app.active_request.as_deref() == Some(req.id.as_str());
                            list = list.child(request_leaf(app, &t, cx, req, ci, ri, active, 27.));
                        }
                    }
                    if pos + 1 < col_count {
                        list = list.child(div().h(px(5.)));
                    }
                }
            }
        }
        col()
            .flex_1()
            .min_h(px(0.))
            .child(head)
            .child(filter_row)
            .child(
                div()
                    .id("collection-tree")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(list),
            )
            .into_any_element()
    };

    let (sync_title, sync_sub) = match &app.sync_status {
        SyncStatus::Idle => ("WebDAV 未同步", "点击配置服务器".to_string()),
        SyncStatus::Busy(msg) => ("WebDAV 同步中", msg.clone()),
        SyncStatus::Ok(msg) => ("WebDAV 已同步", msg.clone()),
        SyncStatus::Error(_) => ("WebDAV 同步失败", "点击查看详情".to_string()),
    };
    let footer = row()
        .flex_none()
        .id("side-webdav")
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
        .child(icon_box(Ic::Cloud, t.accent_text, 16., 32., 9., t.accent_soft))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold(sync_title, 12., t.text))
                .child(normal(sync_sub, 11., t.text_faint).truncate()),
        )
        .child(icon_btn(Ic::Refresh, t.text_muted, 13., 24., t.panel_2));

    col()
        .flex_none()
        .w_full()
        .h_full()
        .min_h(px(0.))
        .bg(t.sidebar)
        .border_r_1()
        .border_color(t.line)
        .child(seg)
        .child(body)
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

fn tree_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: SharedString,
    ic: Ic,
    color: Rgba,
    handler: impl Fn(&mut ApilogueApp, &mut Window, &mut Context<ApilogueApp>) + 'static,
) -> AnyElement {
    let a11y_label = crate::app::tree_button_a11y_label(id.as_ref());
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(a11y_label)
        .flex_none()
        .size(px(22.))
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel_3))
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
        .child(icon(ic, color, 11.))
        .into_any_element()
}

fn rename_inline(app: &ApilogueApp, t: &Tokens) -> Div {
    row()
        .flex_1()
        .min_w(px(0.))
        .h(px(24.))
        .px(px(6.))
        .rounded(px(5.))
        .bg(t.input)
        .border_1()
        .border_color(t.accent_line)
        .child(
            div().flex_1().min_w(px(0.)).child(
                Input::new(&app.rename_input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .h(px(22.))
                    .w_full()
                    .text_size(px(11.5))
                    .text_color(t.text),
            ),
        )
}

fn collection_group(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    collection: &CollectionData,
    ci: usize,
    collapsed: bool,
) -> AnyElement {
    let cid = collection.id.clone();
    let renaming = app.rename_target == Some(RenameTarget::Collection(cid.clone()));

    let mut base_main = row()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .gap(px(5.))
        .cursor_pointer()
        .child(icon(if collapsed { Ic::ChevRight } else { Ic::ChevDown }, t.text_faint, 11.))
        .child(icon(Ic::Folder, t.accent_text, 13.));
    if collection.favorite {
        base_main = base_main.child(icon(Ic::Star, t.warn_text, 11.));
    }
    let main: AnyElement = if renaming {
        base_main.child(rename_inline(app, t)).into_any_element()
    } else {
        let toggle_cid = cid.clone();
        base_main
            .id(SharedString::from(format!("col-toggle-{}", cid)))
            .role(Role::TreeItem)
            .aria_expanded(!collapsed)
            .aria_label(format!(
                "集合 {}，{} 个请求",
                collection.name,
                collection.requests.len()
            ))
            .on_click(
                cx.listener(move |this, _, _, cx| this.toggle_collection(&toggle_cid, cx)),
            )
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    raw_semibold(collection.name.clone(), 12.5, t.text).truncate(),
                ),
            )
            .into_any_element()
    };

    let drop_cid = cid.clone();
    let menu_cid = cid.clone();
    let over_t = *t;
    let mut head = row()
        .id(SharedString::from(format!("col-drop-{}", cid)))
        .h(px(30.))
        .pl(px(3.))
        .pr(px(2.))
        .gap(px(2.))
        .rounded(px(7.))
        .on_drop(cx.listener(move |this, item: &DragItem, _, cx| {
            if item.is_folder {
                this.move_folder_to(&item.id, &drop_cid, None, cx);
            } else {
                this.move_request_to(&item.id, &drop_cid, None, None, cx);
            }
        }))
        .drag_over::<DragItem>(move |style, _item, _, _| {
            style
                .bg(over_t.accent_soft)
                .rounded(px(7.))
                .border_1()
                .border_color(over_t.accent)
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.open_context_menu(
                    ContextMenuTarget::Collection(menu_cid.clone()),
                    f32::from(event.position.x),
                    f32::from(event.position.y),
                    cx,
                );
            }),
        )
        .child(main);
    if !renaming {
        let has_scripts = !collection.pre_request_script.trim().is_empty()
            || !collection.test_script.trim().is_empty();
        head = head
            .child(count_badge(t, &collection.requests.len().to_string()))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("col-scripts-{}", cid)),
                Ic::Terminal,
                if has_scripts { t.accent_text } else { t.text_faint },
                {
                    let cid = cid.clone();
                    move |this, window, cx| this.open_collection_scripts(&cid, window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("col-add-{}", cid)),
                Ic::Plus,
                t.text_faint,
                {
                    let cid = cid.clone();
                    move |this, window, cx| this.add_request(&cid, window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("col-add-folder-{}", cid)),
                Ic::Folder,
                t.text_faint,
                {
                    let cid = cid.clone();
                    move |this, _window, cx| this.add_folder(&cid, None, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("col-rename-{}", cid)),
                Ic::Pencil,
                t.text_faint,
                {
                    let target = RenameTarget::Collection(cid.clone());
                    move |this, window, cx| this.begin_rename(target.clone(), window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("col-del-{}", cid)),
                Ic::Trash,
                t.text_faint,
                {
                    let cid = cid.clone();
                    move |this, window, cx| this.delete_collection(&cid, window, cx)
                },
            ));
    }
    let _ = ci;
    head.into_any_element()
}

fn folder_node(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    collection: &CollectionData,
    folder: &FolderData,
    depth: usize,
    ci: usize,
    filter: &str,
) -> AnyElement {
    let q = filter.trim().to_lowercase();
    let collection_hit = q.is_empty() || collection.name.to_lowercase().contains(&q);
    let self_hit = collection_hit || folder.name.to_lowercase().contains(&q);
    let collapsed = q.is_empty() && app.collapsed_folders.contains(&folder.id);
    let renaming = app.rename_target == Some(RenameTarget::Folder(folder.id.clone()));
    let fid = folder.id.clone();
    let cid = collection.id.clone();
    let indent = 14.0 + depth as f32 * 14.0;

    let mut base_main = row()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .gap(px(5.))
        .cursor_pointer()
        .child(icon(
            if collapsed { Ic::ChevRight } else { Ic::ChevDown },
            t.text_faint,
            10.,
        ))
        .child(icon(Ic::Folder, t.accent_text, 12.));
    if folder.favorite {
        base_main = base_main.child(icon(Ic::Star, t.warn_text, 10.));
    }
    let main: AnyElement = if renaming {
        base_main.child(rename_inline(app, t)).into_any_element()
    } else {
        let toggle_fid = fid.clone();
        let drag_item = DragItem {
            is_folder: true,
            id: fid.clone(),
            name: folder.name.clone(),
        };
        let drag_t = *t;
        base_main
            .id(SharedString::from(format!("folder-toggle-{}", fid)))
            .role(Role::TreeItem)
            .aria_expanded(!collapsed)
            .aria_label(format!("文件夹 {}", folder.name))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_folder(&toggle_fid, cx)))
            .on_drag(
                drag_item,
                move |info: &DragItem, position, _, cx| {
                    cx.new(|_| DragGhost::new(info, position, &drag_t))
                },
            )
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    raw_semibold(folder.name.clone(), 12., t.text_2).truncate(),
                ),
            )
            .into_any_element()
    };

    let has_scripts = !folder.pre_request_script.trim().is_empty()
        || !folder.test_script.trim().is_empty();
    let drop_cid = cid.clone();
    let drop_fid = fid.clone();
    let over_fid = fid.clone();
    let menu_fid = fid.clone();
    let over_t = *t;
    let mut head = row()
        .id(SharedString::from(format!("folder-drop-{}", fid)))
        .h(px(29.))
        .pl(px(indent))
        .pr(px(2.))
        .gap(px(2.))
        .rounded(px(7.))
        .on_drop(cx.listener(move |this, item: &DragItem, _, cx| {
            if item.is_folder {
                this.move_folder_to(&item.id, &drop_cid, Some(&drop_fid), cx);
            } else {
                this.move_request_to(&item.id, &drop_cid, Some(&drop_fid), None, cx);
            }
        }))
        .drag_over::<DragItem>(move |style, item, _, _| {
            if item.is_folder && item.id == over_fid {
                style
            } else {
                style
                    .bg(over_t.accent_soft)
                    .rounded(px(7.))
                    .border_1()
                    .border_color(over_t.accent)
            }
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.open_context_menu(
                    ContextMenuTarget::Folder(menu_fid.clone()),
                    f32::from(event.position.x),
                    f32::from(event.position.y),
                    cx,
                );
            }),
        )
        .child(main);
    if !renaming {
        head = head
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("folder-scripts-{}", fid)),
                Ic::Terminal,
                if has_scripts { t.accent_text } else { t.text_faint },
                {
                    let fid = fid.clone();
                    move |this, window, cx| this.open_folder_scripts(&fid, window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("folder-add-{}", fid)),
                Ic::Plus,
                t.text_faint,
                {
                    let cid = cid.clone();
                    let fid = fid.clone();
                    move |this, window, cx| this.add_request_in_folder(&cid, &fid, window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("folder-add-sub-{}", fid)),
                Ic::Folder,
                t.text_faint,
                {
                    let cid = cid.clone();
                    let fid = fid.clone();
                    move |this, _window, cx| this.add_folder(&cid, Some(&fid), cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("folder-rename-{}", fid)),
                Ic::Pencil,
                t.text_faint,
                {
                    let target = RenameTarget::Folder(fid.clone());
                    move |this, window, cx| this.begin_rename(target.clone(), window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("folder-del-{}", fid)),
                Ic::Trash,
                t.text_faint,
                {
                    let fid = fid.clone();
                    move |this, window, cx| this.delete_folder(&fid, window, cx)
                },
            ));
    }

    let mut children = col().w_full();
    if !collapsed {
        let child_folders: Vec<&FolderData> = collection
            .folders
            .iter()
            .filter(|f| {
                f.parent_id.as_deref() == Some(folder.id.as_str())
                    && (self_hit || folder_matches_filter(collection, f, &q))
            })
            .collect();
        let folder_order = favorite_first_order(&child_folders, |f| f.favorite);
        for oi in folder_order {
            children = children.child(folder_node(
                app,
                t,
                cx,
                collection,
                child_folders[oi],
                depth + 1,
                ci,
                filter,
            ));
        }
        let child_indent = 27.0 + (depth as f32 + 1.0) * 14.0;
        let child_reqs: Vec<(usize, &RequestData)> = collection
            .requests
            .iter()
            .enumerate()
            .filter(|(_, req)| {
                req.folder_id.as_deref() == Some(folder.id.as_str())
                    && (self_hit || request_matches_filter(req, &q))
            })
            .collect();
        let req_order = favorite_first_order(&child_reqs, |(_, req)| req.favorite);
        for oi in req_order {
            let (ri, req) = child_reqs[oi];
            let active = app.active_request.as_deref() == Some(req.id.as_str());
            children = children.child(request_leaf(
                app,
                t,
                cx,
                req,
                ci,
                ri,
                active,
                child_indent,
            ));
        }
    }
    col()
        .w_full()
        .child(head)
        .child(children)
        .into_any_element()
}

fn request_leaf(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    req: &RequestData,
    ci: usize,
    ri: usize,
    active: bool,
    indent: f32,
) -> AnyElement {
    let renaming = app.rename_target == Some(RenameTarget::Request(req.id.clone()));
    let core = CoreMethod::from_name(&req.method).unwrap_or(CoreMethod::Get);
    let m = ui_method(core);
    let target_cid = app
        .collections
        .get(ci)
        .map(|c| c.id.clone())
        .unwrap_or_default();
    let target_folder = req.folder_id.clone();
    let drop_cid = target_cid.clone();
    let drop_folder = target_folder.clone();
    let target_rid = req.id.clone();
    let over_rid = req.id.clone();
    let menu_rid = req.id.clone();
    let over_t = *t;

    let mut outer = row()
        .id(SharedString::from(format!(
            "req-drop-{}-{}-{}",
            req.id, ci, ri
        )))
        .relative()
        .h(px(30.))
        .pl(px(indent))
        .pr(px(3.))
        .gap(px(2.))
        .rounded(px(7.))
        .on_drop(cx.listener(move |this, item: &DragItem, _, cx| {
            if item.is_folder {
                this.move_folder_to(&item.id, &drop_cid, drop_folder.as_deref(), cx);
            } else if item.id != target_rid {
                this.move_request_to(
                    &item.id,
                    &drop_cid,
                    drop_folder.as_deref(),
                    Some(&target_rid),
                    cx,
                );
            }
        }))
        .drag_over::<DragItem>(move |style, item, _, _| {
            if item.id == over_rid {
                style
            } else {
                style
                    .bg(over_t.accent_soft)
                    .rounded(px(7.))
                    .border_1()
                    .border_color(over_t.accent)
            }
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.open_context_menu(
                    ContextMenuTarget::Request(menu_rid.clone()),
                    f32::from(event.position.x),
                    f32::from(event.position.y),
                    cx,
                );
            }),
        );
    if active {
        outer = outer.bg(t.sel);
    } else {
        outer = outer.hover(move |s| s.bg(t.panel));
    }

    let base_main = row().flex_1().min_w(px(0.)).h_full().gap(px(6.)).items_center();
    let main: AnyElement = if renaming {
        base_main
            .child(method_tag(t, m, 17., 34., 9.))
            .child(rename_inline(app, t))
            .into_any_element()
    } else {
        let open_id = req.id.clone();
        let drag_item = DragItem {
            is_folder: false,
            id: req.id.clone(),
            name: req.name.clone(),
        };
        let drag_t = *t;
        let mut open_el = base_main
            .id(SharedString::from(format!("req-open-{}-{}-{}", req.id, ci, ri)))
            .role(Role::TreeItem)
            .aria_selected(active)
            .aria_label(format!("请求 {} {}", req.method, req.name))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_request(open_id.clone(), window, cx)
            }))
            .on_drag(
                drag_item,
                move |info: &DragItem, position, _, cx| {
                    cx.new(|_| DragGhost::new(info, position, &drag_t))
                },
            )
            .child(method_tag(t, m, 17., 34., 9.));
        if req.favorite {
            open_el = open_el.child(icon(Ic::Star, t.warn_text, 10.));
        }
        open_el
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    if active {
                        raw_semibold(req.name.clone(), 12.5, t.text)
                    } else {
                        raw_normal(req.name.clone(), 12.5, t.text_2)
                    }
                    .truncate(),
                ),
            )
            .into_any_element()
    };
    outer = outer.child(main);
    if active {
        outer = outer.child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(7.))
                .w(px(2.))
                .h(px(16.))
                .rounded(px(1.))
                .bg(t.accent),
        );
    }
    if !renaming {
        outer = outer
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("req-copy-{}", req.id)),
                Ic::Copy,
                t.text_faint,
                {
                    let id = req.id.clone();
                    move |this, window, cx| this.duplicate_request(&id, window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("req-rename-{}", req.id)),
                Ic::Pencil,
                t.text_faint,
                {
                    let target = RenameTarget::Request(req.id.clone());
                    move |this, window, cx| this.begin_rename(target.clone(), window, cx)
                },
            ))
            .child(tree_btn(
                t,
                cx,
                SharedString::from(format!("req-del-{}", req.id)),
                Ic::Trash,
                t.text_faint,
                {
                    let id = req.id.clone();
                    move |this, window, cx| this.delete_request(&id, window, cx)
                },
            ));
    }
    outer.into_any_element()
}

/* ----------------------------- main ----------------------------- */

fn main_panels(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let vertical = app.response_view.layout == ResponseLayout::Vertical;
    let size = if vertical {
        app.response_view.vertical_split as f32
    } else {
        app.response_view.horizontal_split as f32
    };
    let dragging = app.dragging_split;
    let divider: AnyElement = if vertical {
        div()
            .id("workspace-split-divider")
            .flex_none()
            .w_full()
            .h(px(8.))
            .cursor_row_resize()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(t.panel_2))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.begin_split_drag(cx);
                }),
            )
            .child(
                div()
                    .w(px(48.))
                    .h(px(3.))
                    .rounded(px(2.))
                    .bg(if dragging { t.accent } else { t.line_3 }),
            )
            .into_any_element()
    } else {
        div()
            .id("workspace-split-divider")
            .flex_none()
            .h_full()
            .w(px(8.))
            .cursor_col_resize()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(t.panel_2))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.begin_split_drag(cx);
                }),
            )
            .child(
                div()
                    .h(px(48.))
                    .w(px(3.))
                    .rounded(px(2.))
                    .bg(if dragging { t.accent } else { t.line_3 }),
            )
            .into_any_element()
    };
    let req = request_panel(app, &t, cx, app.response_view.layout, size);
    if vertical {
        col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(req)
            .child(divider)
            .child(response_panel(app, &t, cx))
            .into_any_element()
    } else {
        row()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(req)
            .child(divider)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .h_full()
                    .flex()
                    .child(response_panel(app, &t, cx)),
            )
            .into_any_element()
    }
}

fn crumbs(app: &ApilogueApp, t: &Tokens) -> Div {
    let mut el = row().gap(px(6.)).mb(px(9.));
    match app.active_request_names() {
        Some((collection, request)) => {
            el = el
                .child(txt(collection, 11.5, t.text_2, FontWeight::MEDIUM))
                .child(normal("/", 11.5, t.text_faint))
                .child(txt(request, 11.5, t.text_2, FontWeight::MEDIUM));
        }
        None => {
            el = el.child(normal("未保存的草稿", 11.5, t.text_2));
        }
    }
    if !app.warnings.is_empty() {
        el = el.child(
            row()
                .ml(px(8.))
                .gap(px(4.))
                .child(icon(Ic::Alert, t.warn, 11.))
                .child(txt(
                    format!("警告：{}", app.warnings.join("；")),
                    11.,
                    t.warn_text,
                    FontWeight::MEDIUM,
                )),
        );
    }
    el = el.child(div().flex_1());
    if app.active_request.is_some() {
        if app.dirty {
            el = el.child(
                row()
                    .gap(px(4.))
                    .child(dot(6., t.warn))
                    .child(txt("未保存", 11.5, t.warn_text, FontWeight::MEDIUM)),
            );
        } else {
            el = el.child(
                row()
                    .gap(px(4.))
                    .child(icon(Ic::Check, t.text_faint, 11.))
                    .child(normal("已保存", 11.5, t.text_faint)),
            );
        }
    }
    el
}

fn core_method_color(t: &Tokens, m: CoreMethod) -> Rgba {
    match m {
        CoreMethod::Get => t.m_get,
        CoreMethod::Post => t.m_post,
        CoreMethod::Put => t.m_put,
        CoreMethod::Patch => t.m_patch,
        CoreMethod::Delete => t.m_del,
        CoreMethod::Head | CoreMethod::Options => t.m_put,
    }
}

pub(crate) fn ui_method(m: CoreMethod) -> Method {
    match m {
        CoreMethod::Get => Method::Get,
        CoreMethod::Post => Method::Post,
        CoreMethod::Put => Method::Put,
        CoreMethod::Patch => Method::Patch,
        CoreMethod::Delete | CoreMethod::Head | CoreMethod::Options => Method::Del,
    }
}

fn request_panel(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    layout: ResponseLayout,
    size: f32,
) -> AnyElement {
    let t = *t;
    let method = app.method;
    let loading = matches!(app.response, ResponseState::Loading);

    let (send_bg, send_fg, send_ic) = if loading {
        (t.accent_soft, t.accent_text, Ic::Refresh)
    } else {
        (t.accent, t.on_accent, Ic::Send)
    };
    let send_hover = if t.is_dark { rgb(0x4ae2ae) } else { rgb(0x10a97a) };
    let send_height_bg = if loading { send_bg } else { send_hover };
    let send_label = if loading {
        if app.duplicate_send_policy == DuplicateSendPolicy::Parallel {
            "并行发送"
        } else {
            "重新发送"
        }
    } else {
        "发送"
    };

    let url_row = row()
        .h(px(40.))
        .gap(px(8.))
        .mb(px(12.))
        .child(
            row()
                .id("method-select")
                .flex_none()
                .w(px(108.))
                .h_full()
                .justify_center()
                .gap(px(5.))
                .rounded(px(9.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line_2)
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel_2))
                .on_click(cx.listener(|this, _, _, cx| this.cycle_method(cx)))
                .child(mono(method.as_str(), 12.5, core_method_color(&t, method), FontWeight::BOLD))
                .child(icon(Ic::ChevDown, t.text_muted, 11.)),
        )
        .child(
            row()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .px(px(9.))
                .rounded(px(9.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line_2)
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Input::new(&app.url_input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .h(px(38.))
                            .w_full()
                            .text_size(px(app.code_font_size as f32))
                            .font_family(mono_family())
                            .text_color(t.text),
                    ),
                ),
        )
        .child(
            row()
                .id("send-btn")
                .flex_none()
                .h(px(40.))
                .px(px(16.))
                .gap(px(7.))
                .rounded(px(9.))
                .bg(send_bg)
                .cursor_pointer()
                .hover(move |s| s.bg(send_height_bg))
                .on_click(cx.listener(|this, _, window, cx| this.send_request(window, cx)))
                .child(icon(send_ic, send_fg, 14.))
                .child(bold(send_label, 13., send_fg))
                .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(alpha_hex(if t.is_dark { 0x04261c } else { 0xffffff }, 0.28)))
                .child(icon(Ic::ChevDown, send_fg, 12.)),
        );

    let url_text = app.url_input.read(cx).value().to_string();
    let variable_infos = app.active_request_variable_infos(cx);
    let variable_bar = if variable_infos.is_empty() {
        None
    } else {
        Some(variable_reference_strip(&variable_infos, &t))
    };
    let headers_text = app.headers_input.read(cx).value().to_string();
    let body_text = app.body_input.read(cx).value().to_string();
    let params_count = query_param_count(&url_text) + app.path_rows.len();
    let headers_count = headers_text
        .lines()
        .filter(|line| {
            let line = line.trim();
            !line.is_empty() && !line.starts_with('#') && line.contains(':')
        })
        .count();
    let body_badge = match app.request_body_kind {
        RequestBodyKind::None => Some("none".to_string()),
        RequestBodyKind::Raw => {
            if body_text.trim().is_empty() {
                Some("raw".to_string())
            } else if serde_json::from_str::<serde_json::Value>(&body_text).is_ok() {
                Some("raw · JSON".to_string())
            } else {
                Some("raw · Text".to_string())
            }
        }
        RequestBodyKind::FormData => Some(format!(
            "form-data {}",
            app.form_rows
                .iter()
                .filter(|r| r.enabled && !r.key.read(cx).value().trim().is_empty())
                .count()
        )),
        RequestBodyKind::UrlEncoded => Some(format!(
            "urlencoded {}",
            app.form_rows
                .iter()
                .filter(|r| r.enabled && !r.key.read(cx).value().trim().is_empty())
                .count()
        )),
        RequestBodyKind::Binary => Some("binary".to_string()),
        RequestBodyKind::GraphQL => Some("graphql".to_string()),
    };

    let current_tab = app.request_tab;
    let auth_badge = app.auth_kind.badge().map(|s| s.to_string());
    let script_badge = {
        let pre = app.pre_script_input.read(cx).value();
        let test = app.test_script_input.read(cx).value();
        match (pre.trim().is_empty(), test.trim().is_empty()) {
            (true, true) => None,
            (false, true) => Some("pre".to_string()),
            (true, false) => Some("tests".to_string()),
            (false, false) => Some("2".to_string()),
        }
    };
    let description_badge = {
        let description = app.description_input.read(cx).value();
        if description.trim().is_empty() {
            None
        } else {
            Some("MD".to_string())
        }
    };
    let tabs = row()
        .h(px(34.))
        .border_b_1()
        .border_color(t.line)
        .mb(px(10.))
        .child(req_tab_btn(&t, cx, current_tab, RequestTab::Params, "参数", Some(params_count.to_string())))
        .child(req_tab_btn(&t, cx, current_tab, RequestTab::Auth, "授权", auth_badge))
        .child(req_tab_btn(&t, cx, current_tab, RequestTab::Headers, "Headers", Some(headers_count.to_string())))
        .child(req_tab_btn(&t, cx, current_tab, RequestTab::Body, "Body", body_badge))
        .child(req_tab_btn(&t, cx, current_tab, RequestTab::Script, "脚本", script_badge))
        .child(req_tab_btn(
            &t,
            cx,
            current_tab,
            RequestTab::Description,
            "描述",
            description_badge,
        ))
        .child(req_tab_btn(&t, cx, current_tab, RequestTab::Settings, "设置", None))
        .child(div().flex_1())
        .child(
            row()
                .gap(px(6.))
                .child(
                    row()
                        .id("req-undo")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("撤销"))
                        .h(px(24.))
                        .w(px(26.))
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .tooltip(move |_, cx| {
                            let view = cx.new(|_| TextTip {
                                text: "撤销（Ctrl+Z）".into(),
                                t,
                            });
                            view.into()
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.undo_request_editor(window, cx)
                        }))
                        .child(icon(Ic::Undo, t.text_muted, 12.)),
                )
                .child(
                    row()
                        .id("req-redo")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("重做"))
                        .h(px(24.))
                        .w(px(26.))
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .tooltip(move |_, cx| {
                            let view = cx.new(|_| TextTip {
                                text: "重做（Ctrl+Y / Ctrl+Shift+Z）".into(),
                                t,
                            });
                            view.into()
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.redo_request_editor(window, cx)
                        }))
                        .child(icon(Ic::Redo, t.text_muted, 12.)),
                )
                .child(
                    row()
                        .id("req-format-body")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("格式化请求体"))
                        .h(px(24.))
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(6.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.format_request_body(window, cx)
                        }))
                        .child(icon(Ic::Braces, t.text_muted, 12.))
                        .child(normal("格式化", 11., t.text_muted)),
                )
                .child(
                    row()
                        .id("req-minify-body")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("压缩 JSON 请求体"))
                        .h(px(24.))
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(6.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.minify_request_body(window, cx)
                        }))
                        .child(icon(Ic::Min, t.text_muted, 12.))
                        .child(normal("压缩", 11., t.text_muted)),
                )
                .child(
                    row()
                        .id("req-preview-final")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("查看最终请求预览"))
                        .h(px(24.))
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(6.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .on_click(cx.listener(|this, _, _, cx| this.open_request_preview(cx)))
                        .child(icon(Ic::Eye, t.text_muted, 12.))
                        .child(normal("最终请求", 11., t.text_muted)),
                )
                .child(
                    row()
                        .id("req-copy-curl")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("复制为 cURL"))
                        .h(px(24.))
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(6.))
                        .bg(if app.curl_copied { t.accent_soft } else { t.panel })
                        .border_1()
                        .border_color(if app.curl_copied { t.accent_line } else { t.line })
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .on_click(cx.listener(|this, _, _, cx| this.copy_curl(cx)))
                        .child(icon(
                            if app.curl_copied { Ic::Check } else { Ic::Copy },
                            if app.curl_copied { t.accent_text } else { t.text_muted },
                            12.,
                        ))
                        .child(normal(
                            if app.curl_copied { "已复制 cURL" } else { "复制为 cURL" },
                            11.,
                            if app.curl_copied { t.accent_text } else { t.text_muted },
                        )),
                )
                .child(
                    row()
                        .id("req-code-snippets")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("生成代码片段"))
                        .h(px(24.))
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(6.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .on_click(cx.listener(|this, _, _, cx| this.open_snippets(cx)))
                        .child(icon(Ic::Code, t.text_muted, 12.))
                        .child(normal("生成代码", 11., t.text_muted)),
                )
                .child(
                    div()
                        .id("req-save")
                        .role(Role::Button)
                        .aria_label(crate::i18n::tr("保存当前请求"))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.save_active_request(cx)))
                        .child(icon_btn(Ic::Save, t.text_muted, 13., 24., t.panel_2)),
                ),
        );

    let editor: AnyElement = match current_tab {
        RequestTab::Body => body_editor(app, &t, cx),
        RequestTab::Headers => headers_editor(app, &t, headers_count),
        RequestTab::Params => params_editor(app, &t, cx),
        RequestTab::Auth => auth_editor(app, &t, cx),
        RequestTab::Script => script_editor(app, &t, cx),
        RequestTab::Description => description_editor(app, &t, cx),
        RequestTab::Settings => settings_editor(app, &t, cx),
    };

    let base = col()
        .flex_none()
        .pt(px(12.))
        .px(px(20.))
        .overflow_hidden();
    let sized = match layout {
        ResponseLayout::Vertical => base.h(px(size)).w_full(),
        ResponseLayout::Horizontal => base.w(px(size)).h_full(),
    };
    let mut sized = sized.child(crumbs(app, &t)).child(url_row);
    if let Some(bar) = variable_bar {
        sized = sized.child(bar);
    }
    sized.child(tabs).child(editor).into_any_element()
}

fn request_tab_id(tab: RequestTab) -> &'static str {
    match tab {
        RequestTab::Params => "reqtab-params",
        RequestTab::Auth => "reqtab-auth",
        RequestTab::Headers => "reqtab-headers",
        RequestTab::Body => "reqtab-body",
        RequestTab::Script => "reqtab-script",
        RequestTab::Description => "reqtab-description",
        RequestTab::Settings => "reqtab-settings",
    }
}

fn req_tab_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    current: RequestTab,
    tab: RequestTab,
    label: &'static str,
    badge: Option<String>,
) -> AnyElement {
    let active = current == tab;
    let mut el = row()
        .relative()
        .h_full()
        .px(px(10.))
        .gap(px(6.))
        .cursor_pointer();
    if active {
        el = el.child(semibold(label, 12.5, t.text));
    } else {
        el = el.child(normal(label, 12.5, t.text_muted));
    }
    if let Some(badge) = badge {
        let (fg, bg, border) = if active {
            (t.accent_text, t.accent_soft, rgba(0x00000000))
        } else {
            (t.text_muted, t.panel, t.line)
        };
        el = el.child(
            div()
                .h(px(17.))
                .px(px(5.))
                .rounded(px(4.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .flex()
                .items_center()
                .child(mono(badge, 10., fg, FontWeight::SEMIBOLD)),
        );
    }
    if active {
        el = el.child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .bottom(px(-1.))
                .h(px(2.))
                .bg(t.accent),
        );
    }
    el.id(request_tab_id(tab))
        .role(Role::Tab)
        .aria_selected(active)
        .aria_label(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.request_tab = tab;
            cx.notify();
        }))
        .into_any_element()
}

fn query_param_count(url: &str) -> usize {
    let Some((_, rest)) = url.split_once('?') else {
        return 0;
    };
    let query = rest.split('#').next().unwrap_or(rest);
    query
        .split('&')
        .filter(|part| !part.trim().is_empty())
        .count()
}

fn editor_shell(t: &Tokens) -> Div {
    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_row()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
}

fn body_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let current = app.request_body_kind;
    let kind_btn = |kind: RequestBodyKind, label: &'static str, id: &'static str| -> AnyElement {
        let active = current == kind;
        let base = row()
            .h(px(24.))
            .px(px(9.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer();
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(semibold(label, 11., t.accent_text))
        } else {
            base.bg(t.panel)
                .border_color(t.line)
                .hover(move |s| s.bg(t.panel_2))
                .child(normal(label, 11., t.text_muted))
        };
        el.id(id)
            .on_click(cx.listener(move |this, _, _, cx| this.set_request_body_kind(kind, cx)))
            .into_any_element()
    };
    let switcher = row()
        .flex_none()
        .gap(px(4.))
        .mb(px(6.))
        .child(kind_btn(RequestBodyKind::None, "无", "body-kind-none"))
        .child(kind_btn(RequestBodyKind::Raw, "raw", "body-kind-raw"))
        .child(kind_btn(RequestBodyKind::FormData, "form-data", "body-kind-form"))
        .child(kind_btn(
            RequestBodyKind::UrlEncoded,
            "x-www-form-urlencoded",
            "body-kind-urlencoded",
        ))
        .child(kind_btn(RequestBodyKind::Binary, "binary", "body-kind-binary"))
        .child(kind_btn(RequestBodyKind::GraphQL, "GraphQL", "body-kind-graphql"));

    let content: AnyElement = match current {
        RequestBodyKind::None => editor_shell(&t)
            .items_center()
            .justify_center()
            .child(
                col()
                    .items_center()
                    .gap(px(5.))
                    .child(icon(Ic::Braces, t.text_faint, 18.))
                    .child(normal("无请求体", 11.5, t.text_muted))
                    .child(normal(
                        "选择 raw / form-data / x-www-form-urlencoded / binary / GraphQL 编辑请求体",
                        10.5,
                        t.text_faint,
                    )),
            )
            .into_any_element(),
        RequestBodyKind::Raw => raw_body_editor(app, &t, cx),
        RequestBodyKind::FormData => form_body_editor(app, &t, cx, true),
        RequestBodyKind::UrlEncoded => form_body_editor(app, &t, cx, false),
        RequestBodyKind::Binary => binary_body_editor(app, &t, cx),
        RequestBodyKind::GraphQL => graphql_body_editor(app, &t, cx),
    };

    let feedback: Option<AnyElement> = app.body_format_feedback.as_ref().map(|(ok, message)| {
        let (fg, bg, border, ic) = if *ok {
            (t.ok_text, t.ok_soft, alpha_hex(0x34d399, 0.28), Ic::Check)
        } else {
            (
                t.danger_text,
                t.danger_soft,
                alpha_hex(0xf87171, 0.28),
                Ic::Alert,
            )
        };
        row()
            .flex_none()
            .mb(px(6.))
            .px(px(9.))
            .py(px(6.))
            .gap(px(6.))
            .rounded(px(8.))
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(icon(ic, fg, 12.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(message.clone(), 10.5, fg)),
            )
            .into_any_element()
    });
    let mut container = col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(switcher);
    if let Some(feedback) = feedback {
        container = container.child(feedback);
    }
    container.child(content).into_any_element()
}

fn raw_body_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let line_count = app.body_input.read(cx).value().lines().count().max(1);
    editor_shell(t)
        .child(gutter(t, line_count.min(20)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .px(px(12.))
                .py(px(8.))
                .child(
                    Textarea::new(&app.body_input)
                        .appearance(false)
                        .bordered(false)
                        .h_full()
                        .w_full()
                        .text_size(px(app.code_font_size as f32))
                        .font_family(mono_family())
                        .text_color(t.code_fg),
                ),
        )
        .into_any_element()
}

/// PRO-07 / PRO-11 GraphQL body editor: query editor with live syntax
/// validation and schema-aware hints, variables JSON editor, and the schema
/// introspection browser (reusing the current request URL / auth / headers).
fn graphql_body_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let query = app.graphql_query_input.read(cx).value().to_string();
    let variables = app.graphql_variables_input.read(cx).value().to_string();
    let query_lines = query.lines().count().max(1);
    let query_chars = query.chars().count();
    let query_status: AnyElement = if app.graphql_query_error.is_some() {
        row()
            .gap(px(4.))
            .items_center()
            .px(px(7.))
            .h(px(20.))
            .rounded(px(5.))
            .bg(t.danger_soft)
            .child(icon(Ic::Alert, t.danger_text, 11.))
            .child(normal("语法错误", 10., t.danger_text))
            .into_any_element()
    } else if query.trim().is_empty() {
        row()
            .px(px(7.))
            .h(px(20.))
            .rounded(px(5.))
            .bg(t.panel_2)
            .flex()
            .items_center()
            .child(normal("待输入", 10., t.text_faint))
            .into_any_element()
    } else {
        row()
            .gap(px(4.))
            .items_center()
            .px(px(7.))
            .h(px(20.))
            .rounded(px(5.))
            .bg(t.ok_soft)
            .child(icon(Ic::Check, t.ok_text, 11.))
            .child(normal("语法有效", 10., t.ok_text))
            .into_any_element()
    };

    let mut left = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .gap(px(6.))
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .items_center()
                .child(semibold("GraphQL Query", 11., t.text_2))
                .child(normal(format!("{query_lines} 行 · {query_chars} 字符"), 10., t.text_faint))
                .child(query_status),
        )
        .child(
            editor_shell(&t)
                .child(gutter(&t, query_lines.min(20)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .px(px(12.))
                        .py(px(8.))
                        .child(
                            Textarea::new(&app.graphql_query_input)
                                .appearance(false)
                                .bordered(false)
                                .h_full()
                                .w_full()
                                .text_size(px(app.code_font_size as f32))
                                .font_family(mono_family())
                                .text_color(t.code_fg),
                        ),
                ),
        );

    if let Some(err) = &app.graphql_query_error {
        left = left.child(
            row()
                .flex_none()
                .gap(px(6.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(7.))
                .bg(t.danger_soft)
                .child(icon(Ic::Alert, t.danger_text, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(err.clone(), 10.5, t.danger_text)),
                ),
        );
    } else if let Some(schema) = &app.graphql_schema {
        let cursor = app.graphql_query_input.read(cx).cursor();
        let hints = apilogue_core::graphql_field_hints(schema, &query, cursor);
        if hints.is_empty() {
            left = left.child(normal(
                "当前光标位置没有可提示的字段（可发送请求或检查括号 / 光标位置）",
                10.,
                t.text_faint,
            ));
        } else {
            let mut strip = row().flex_none().gap(px(4.)).items_center().flex_wrap();
            strip = strip.child(normal("字段提示", 10., t.text_faint));
            for (idx, hint) in hints.iter().take(8).enumerate() {
                let type_name = hint.type_name.clone();
                let field_name = hint.field_name.clone();
                let has_args = hint.has_args;
                strip = strip.child(
                    row()
                        .id(("graphql-hint", idx))
                        .h(px(20.))
                        .px(px(7.))
                        .rounded(px(5.))
                        .bg(t.accent_soft)
                        .border_1()
                        .border_color(t.accent_line)
                        .cursor_pointer()
                        .gap(px(3.))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.insert_graphql_field(&type_name, &field_name, has_args, window, cx);
                        }))
                        .child(mono(hint.field_name.clone(), 10., t.accent_text, FontWeight::MEDIUM))
                        .child(normal(
                            format!(": {}", hint.signature.split(": ").last().unwrap_or("")),
                            9.5,
                            t.text_muted,
                        )),
                );
            }
            left = left.child(strip);
        }
    } else {
        left = left.child(normal(
            "拉取 Schema 后，输入字段时会按当前选择集类型给出提示",
            10.,
            t.text_faint,
        ));
    }

    // Right column: variables JSON + schema browser.
    let variables_error_label = app
        .graphql_variables_error
        .as_deref()
        .map(|err| if err.contains("JSON") { "JSON 错误" } else { "变量错误" })
        .unwrap_or("错误");
    let variables_status: AnyElement = if app.graphql_variables_error.is_some() {
        row()
            .gap(px(4.))
            .items_center()
            .child(icon(Ic::Alert, t.danger_text, 11.))
            .child(normal(variables_error_label, 10., t.danger_text))
            .into_any_element()
    } else if variables.trim().is_empty() {
        row()
            .child(normal("空对象", 10., t.text_faint))
            .into_any_element()
    } else {
        row()
            .gap(px(4.))
            .items_center()
            .child(icon(Ic::Check, t.ok_text, 11.))
            .child(normal("合法 JSON", 10., t.ok_text))
            .into_any_element()
    };
    let mut right = col()
        .id("graphql-right-scroll")
        .w(px(344.))
        .flex_none()
        .h_full()
        .min_h(px(0.))
        .gap(px(5.))
        .overflow_y_scroll()
        .child(
            row()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .child(semibold("Variables (JSON)", 11., t.text_2))
                .child(variables_status),
        )
        .child(
            div()
                .flex_none()
                .h(px(62.))
                .w_full()
                .rounded(px(8.))
                .bg(t.code_bg)
                .border_1()
                .border_color(if app.graphql_variables_error.is_some() {
                    alpha_hex(0xf87171, 0.55)
                } else {
                    t.line
                })
                .overflow_hidden()
                .child(
                    div()
                        .size_full()
                        .px(px(10.))
                        .py(px(6.))
                        .child(
                            Textarea::new(&app.graphql_variables_input)
                                .appearance(false)
                                .bordered(false)
                                .h_full()
                                .w_full()
                                .text_size(px((app.code_font_size as f32 - 1.).max(10.)))
                                .font_family(mono_family())
                                .text_color(t.code_fg),
                        ),
                ),
        );
    if let Some(err) = &app.graphql_variables_error {
        right = right.child(
            div()
                .flex_none()
                .min_w(px(0.))
                .child(paragraph(err.clone(), 10., t.danger_text)),
        );
    }

    let fetch_btn = row()
        .id("graphql-fetch-schema")
        .flex_none()
        .h(px(24.))
        .px(px(7.))
        .gap(px(4.))
        .rounded(px(6.))
        .bg(t.accent_soft)
        .border_1()
        .border_color(t.accent_line)
        .cursor_pointer()
        .on_click(cx.listener(|this, _, window, cx| {
            this.fetch_graphql_schema(window, cx);
        }))
        .child(icon(
            Ic::Refresh,
            if app.graphql_schema_loading {
                t.warn_text
            } else {
                t.accent_text
            },
            11.,
        ))
        .child(semibold(
            if app.graphql_schema_loading {
                "拉取中…"
            } else {
                "拉取 Schema"
            },
            10.,
            if app.graphql_schema_loading {
                t.warn_text
            } else {
                t.accent_text
            },
        ));
    let sdl_btn = row()
        .id("graphql-load-sdl")
        .flex_none()
        .h(px(24.))
        .px(px(6.))
        .gap(px(4.))
        .rounded(px(6.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, window, cx| {
            this.load_graphql_sdl_file(window, cx);
        }))
        .child(icon(Ic::File, t.text_muted, 11.))
        .child(semibold("加载 SDL", 10., t.text_muted));
    let sdl_url_btn = row()
        .id("graphql-load-sdl-url")
        .flex_none()
        .h(px(24.))
        .px(px(6.))
        .gap(px(4.))
        .rounded(px(6.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(move |s| s.border_color(t.accent_line))
        .on_click(cx.listener(|this, _, window, cx| {
            this.open_graphql_sdl_url_modal(window, cx);
        }))
        .child(icon(Ic::Globe, t.text_muted, 11.))
        .child(semibold("URL", 10., t.text_muted));
    let schema_head = row()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .child(semibold("Schema", 11., t.text_2))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h(px(24.))
                .rounded(px(6.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .px(px(7.))
                .flex()
                .items_center()
                .child(
                    Input::new(&app.graphql_schema_search_input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_size(px(10.5))
                        .font_family(mono_family())
                        .text_color(t.text),
                ),
        )
        .child(fetch_btn)
        .child(sdl_btn)
        .child(sdl_url_btn);
    let mut schema_panel = col().flex_none().w_full().gap(px(4.));
    schema_panel = schema_panel.child(schema_head);
    if let Some((ok, message)) = &app.graphql_schema_feedback {
        let (fg, bg) = if *ok {
            (t.ok_text, t.ok_soft)
        } else {
            (t.danger_text, t.danger_soft)
        };
        schema_panel = schema_panel.child(
            row()
                .flex_none()
                .px(px(7.))
                .py(px(4.))
                .rounded(px(6.))
                .bg(bg)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(message.clone(), 10., fg)),
                ),
        );
    }
    if let Some(schema) = &app.graphql_schema {
        let filter = app.graphql_schema_search_input.read(cx).value().to_string();
        let hints = apilogue_core::graphql_all_field_hints(schema, &filter);
        let mut list = col()
            .id("graphql-schema-scroll")
            .flex_none()
            .h(px(150.))
            .w_full()
            .gap(px(2.))
            .overflow_y_scroll();
        if hints.is_empty() {
            list = list.child(
                div()
                    .py(px(10.))
                    .child(normal("没有匹配的类型或字段", 10.5, t.text_faint)),
            );
        } else {
            for (idx, hint) in hints.iter().take(120).enumerate() {
                let type_name = hint.type_name.clone();
                let field_name = hint.field_name.clone();
                let has_args = hint.has_args;
                let signature = hint.signature.clone();
                list = list.child(
                    row()
                        .id(("graphql-schema-field", idx))
                        .h(px(24.))
                        .px(px(6.))
                        .gap(px(5.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(t.panel_2))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.insert_graphql_field(&type_name, &field_name, has_args, window, cx);
                        }))
                        .child(
                            div()
                                .max_w(px(92.))
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(mono(hint.type_name.clone(), 9.5, t.text_faint, FontWeight::NORMAL)),
                        )
                        .child(mono(signature.clone(), 10.5, t.accent_text, FontWeight::NORMAL)),
                );
            }
        }
        schema_panel = schema_panel.child(list);
    } else {
        schema_panel = schema_panel.child(
            div()
                .flex_none()
                .h(px(86.))
                .w_full()
                .rounded(px(8.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .child(icon(Ic::Braces, t.text_faint, 15.))
                .child(normal("尚未拉取 Schema", 11., t.text_muted))
                .child(
                    div()
                        .px(px(10.))
                        .child(paragraph(
                            "点击「拉取 Schema」复用当前 URL / 授权 / Headers / 代理，或「加载 SDL」读取本地 .graphql 文件",
                            9.5,
                            t.text_faint,
                        )),
                ),
        );
    }

    // PRO-11: GraphQL subscription over WebSocket.
    let sub_running = app.graphql_sub_running;
    let sub_btn = button(
        &t,
        if sub_running {
            BtnKind::DangerSoft
        } else {
            BtnKind::Soft
        },
        Some(if sub_running { Ic::Stop } else { Ic::Plug }),
        if sub_running { "停止订阅" } else { "开始订阅" },
        24.,
        true,
    )
    .id("graphql-subscribe-toggle")
    .on_click(cx.listener(|this, _, window, cx| {
        this.graphql_subscribe_toggle(window, cx);
    }));
    let sub_title = match &app.graphql_sub_protocol {
        Some(protocol) => format!("GraphQL 订阅 · {protocol}"),
        None => "GraphQL 订阅".to_string(),
    };
    let mut sub_panel = col()
        .flex_none()
        .w_full()
        .gap(px(4.))
        .child(
            row()
                .flex_none()
                .items_center()
                .gap(px(5.))
                .child(
                    div()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(semibold(sub_title, 11., t.text_2)),
                )
                .child(div().flex_1())
                .child(sub_btn),
        );
    let sub_reconnect = app.graphql_sub_auto_reconnect;
    sub_panel = sub_panel.child(
        row()
            .id("graphql-sub-reconnect-toggle")
            .flex_none()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_graphql_sub_auto_reconnect(cx);
            }))
            .child(checkbox_box(sub_reconnect, &t))
            .child(normal(
                if sub_reconnect {
                    "断线自动重连（已开启）· 1s → 2s → 4s → 8s 退避并重新订阅"
                } else {
                    "断线自动重连（已关闭）"
                },
                9.5,
                if sub_reconnect { t.text_muted } else { t.text_faint },
            )),
    );
    if let Some((ok, message)) = &app.graphql_sub_feedback {
        let (fg, bg) = if *ok {
            (t.ok_text, t.ok_soft)
        } else {
            (t.danger_text, t.danger_soft)
        };
        sub_panel = sub_panel.child(
            row()
                .flex_none()
                .px(px(7.))
                .py(px(4.))
                .rounded(px(6.))
                .bg(bg)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(message.clone(), 10., fg)),
                ),
        );
    }
    if !app.graphql_sub_logs.is_empty() {
        let mut list = col()
            .id("graphql-sub-logs")
            .w_full()
            .h(px(112.))
            .gap(px(3.))
            .p(px(6.))
            .rounded(px(6.))
            .bg(t.panel)
            .border_1()
            .border_color(t.line)
            .overflow_y_scroll();
        for entry in app.graphql_sub_logs.iter().rev().take(30) {
            let (fg, bg) = match entry.kind {
                "NEXT" => (t.accent_text, t.accent_soft),
                "ERROR" => (t.danger_text, t.danger_soft),
                "WARN" => (t.warn_text, t.warn_soft),
                "DONE" => (t.ok_text, t.ok_soft),
                _ => (t.text_muted, t.panel_2),
            };
            list = list.child(
                row()
                    .items_start()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex_none()
                            .px(px(4.))
                            .rounded(px(4.))
                            .bg(bg)
                            .child(mono(entry.kind, 8.5, fg, FontWeight::SEMIBOLD)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(paragraph(entry.text.clone(), 9.5, t.text_2)),
                    ),
            );
        }
        sub_panel = sub_panel.child(list);
    } else if app.graphql_sub_feedback.is_none() {
        sub_panel = sub_panel.child(paragraph(
            "点击「开始订阅」通过 WebSocket 接收 subscription 事件（自动协商 graphql-transport-ws / graphql-ws）",
            9.5,
            t.text_faint,
        ));
    }
    right = right.child(sub_panel).child(schema_panel);

    row()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .gap(px(10.))
        .child(left)
        .child(right)
        .into_any_element()
}

fn mini_box(t: &Tokens, enabled: bool) -> Div {
    if enabled {
        div()
            .flex_none()
            .size(px(15.))
            .rounded(px(4.))
            .bg(t.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Ic::Check, t.on_accent, 10.))
    } else {
        div()
            .flex_none()
            .size(px(15.))
            .rounded(px(4.))
            .bg(t.input)
            .border_1()
            .border_color(t.line_3)
    }
}

fn body_input_widget(entity: &Entity<gpui_kit::component::input::InputState>, color: Rgba) -> Input {
    Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(28.))
        .w_full()
        .text_size(px(12.))
        .font_family(mono_family())
        .text_color(color)
}

fn form_row(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    idx: usize,
    allow_files: bool,
) -> AnyElement {
    let Some(row_data) = app.form_rows.get(idx) else {
        return div().into_any_element();
    };
    let mut row_el = row()
        .id(SharedString::from(format!("form-row-{idx}")))
        .h(px(38.))
        .px(px(10.))
        .gap(px(8.))
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .id(("form-check", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.toggle_form_row_enabled(idx, window, cx);
                }))
                .child(mini_box(t, row_data.enabled)),
        );
    if allow_files {
        row_el = row_el.child(
            row()
                .id(("form-type", idx))
                .h(px(22.))
                .px(px(7.))
                .rounded(px(5.))
                .bg(if row_data.is_file { t.m_put_bg } else { t.panel_2 })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.toggle_form_row_file(idx, window, cx);
                }))
                .child(normal(
                    if row_data.is_file { "文件" } else { "文本" },
                    10.5,
                    if row_data.is_file { t.m_put } else { t.text_muted },
                )),
        );
    } else {
        row_el = row_el.child(
            div()
                .w(px(30.))
                .child(normal("字段", 10.5, t.text_faint)),
        );
    }
    row_el = row_el
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(body_input_widget(&row_data.key, t.text)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(body_input_widget(&row_data.value, t.text_2)),
        );
    if allow_files && row_data.is_file {
        row_el = row_el.child(
            row()
                .id(("form-pick", idx))
                .h(px(24.))
                .px(px(8.))
                .gap(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(t.line)
                .bg(t.panel)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.pick_form_file(idx, window, cx);
                }))
                .child(icon(Ic::Folder, t.text_muted, 11.))
                .child(normal("选择", 10.5, t.text_muted)),
        );
        let drop_t = *t;
        row_el = row_el
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
                this.drop_file_on_form_row(idx, paths.paths(), window, cx);
            }))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_t.accent_soft));
    }
    row_el = row_el.child(
        div()
            .id(("form-del", idx))
            .rounded(px(7.))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.delete_form_row(idx, window, cx);
            }))
            .child(icon_btn(Ic::Trash, t.text_faint, 12., 24., t.danger_soft)),
    );
    row_el.into_any_element()
}

fn form_body_editor(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    allow_files: bool,
) -> AnyElement {
    let t = *t;
    let mut rows = col().w_full();
    if app.form_rows.is_empty() {
        rows = rows.child(
            row()
                .h(px(58.))
                .px(px(12.))
                .justify_center()
                .child(normal(
                    if allow_files {
                        "暂无表单字段，点击下方「添加文本字段」或「添加文件字段」"
                    } else {
                        "暂无字段，点击下方「添加字段」"
                    },
                    11.5,
                    t.text_faint,
                )),
        );
    }
    for idx in 0..app.form_rows.len() {
        rows = rows.child(form_row(app, &t, cx, idx, allow_files));
    }

    let mut footer = row()
        .gap(px(8.))
        .px(px(12.))
        .py(px(8.))
        .border_t_1()
        .border_color(t.line)
        .child(
            row()
                .id("form-add-text")
                .h(px(24.))
                .px(px(8.))
                .gap(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(t.line)
                .bg(t.panel)
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.add_form_row(false, window, cx)))
                .child(icon(Ic::Plus, t.text_muted, 11.))
                .child(normal(
                    if allow_files { "添加文本字段" } else { "添加字段" },
                    11.,
                    t.text_muted,
                )),
        );
    if allow_files {
        footer = footer.child(
            row()
                .id("form-add-file")
                .h(px(24.))
                .px(px(8.))
                .gap(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(t.line)
                .bg(t.panel)
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.add_form_row(true, window, cx)))
                .child(icon(Ic::Plus, t.text_muted, 11.))
                .child(normal("添加文件字段", 11., t.text_muted)),
        );
    }
    footer = footer.child(div().flex_1()).child(normal(
        if allow_files {
            "multipart/form-data；发送时自动生成 boundary · 文件字段支持多选 / 多文件拖入（同名字段多行）· 超过 25 MB 会提示"
        } else {
            "application/x-www-form-urlencoded；发送时按键值对编码"
        },
        10.,
        t.text_faint,
    ));

    let drop_t = t;
    div()
        .id("form-data-drop-zone")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_col()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .on_drop(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
            if allow_files {
                this.drop_file_on_form_body(paths.paths(), window, cx);
            }
        }))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_t.accent_soft))
        .child(
            div()
                .id("form-table-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .on_drop(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
                    if allow_files {
                        this.drop_file_on_form_body(paths.paths(), window, cx);
                    }
                }))
                .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_t.accent_soft))
                .child(rows),
        )
        .child(footer)
        .into_any_element()
}

fn binary_body_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let path = app.binary_path_input.read(cx).value().trim().to_string();
    let hint = if path.is_empty() {
        "尚未选择文件；发送前请选择文件路径，或把文件直接拖入下方输入区域".to_string()
    } else {
        format!(
            "将以文件原始字节发送；Content-Type 自动推断为 {}",
            apilogue_core::guess_content_type(&path)
        )
    };
    editor_shell(&t)
        .flex_col()
        .p(px(14.))
        .gap(px(10.))
        .child(
            row()
                .id("binary-drop-zone")
                .gap(px(8.))
                .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                    this.drop_file_on_binary(paths.paths(), window, cx);
                }))
                .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(t.accent_soft))
                .child(
                    row()
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(34.))
                        .px(px(10.))
                        .gap(px(8.))
                        .rounded(px(8.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::File, t.text_muted, 13.))
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Input::new(&app.binary_path_input)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .h(px(32.))
                                    .w_full()
                                    .text_size(px(12.))
                                    .font_family(mono_family())
                                    .text_color(t.text),
                            ),
                        ),
                )
                .child(
                    row()
                        .id("binary-pick")
                        .h(px(34.))
                        .px(px(10.))
                        .gap(px(5.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(t.line)
                        .bg(t.panel_2)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| this.pick_binary_file(window, cx)))
                        .child(icon(Ic::Folder, t.text_muted, 12.))
                        .child(normal("选择文件…", 11.5, t.text_2)),
                ),
        )
        .child(paragraph(hint, 11., t.text_muted))
        .child(paragraph(
            "文件在发送时按绝对路径或相对路径读取；路径不存在会在发送前给出可读错误。",
            10.5,
            t.text_faint,
        ))
        .into_any_element()
}

fn script_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let code_size = app.code_font_size as f32;
    let pane = |title: &'static str,
                hint: &'static str,
                input: &Entity<gpui_kit::component::input::TextareaState>|
     -> AnyElement {
        col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .h_full()
            .gap(px(6.))
            .child(
                row()
                    .flex_none()
                    .gap(px(6.))
                    .child(icon(Ic::Terminal, t.text_muted, 12.))
                    .child(semibold(title, 11.5, t.text_2))
                    .child(div().flex_1())
                    .child(normal(hint, 10., t.text_faint)),
            )
            .child(
                editor_shell(&t)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .px(px(10.))
                            .py(px(8.))
                            .child(
                                Textarea::new(input)
                                    .appearance(false)
                                    .bordered(false)
                                    .h_full()
                                    .w_full()
                                    .text_size(px(code_size))
                                    .font_family(mono_family())
                                    .text_color(t.code_fg),
                            ),
                    )
                    .into_any_element(),
            )
            .into_any_element()
    };
    let check_box = |checked: bool| -> Div {
        if checked {
            div()
                .flex_none()
                .size(px(14.))
                .rounded(px(4.))
                .bg(t.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.on_accent, 9.))
        } else {
            div()
                .flex_none()
                .size(px(14.))
                .rounded(px(4.))
                .bg(t.input)
                .border_1()
                .border_color(t.line_3)
        }
    };
    let constraints = row()
        .flex_none()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(8.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .id("script-enabled-toggle")
                .flex_none()
                .gap(px(5.))
                .items_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_scripts_enabled(cx)))
                .child(check_box(app.scripts_enabled))
                .child(normal(
                    if app.scripts_enabled {
                        "启用脚本执行"
                    } else {
                        "脚本已全局禁用"
                    },
                    10.5,
                    if app.scripts_enabled {
                        t.text
                    } else {
                        t.warn_text
                    },
                )),
        )
        .child(
            row()
                .flex_none()
                .gap(px(5.))
                .items_center()
                .child(normal("单脚本超时(ms)", 10.5, t.text_muted))
                .child(
                    div()
                        .w(px(76.))
                        .child(form_input(&app.script_timeout_input, &t, true)),
                ),
        )
        .child(
            row()
                .flex_none()
                .gap(px(5.))
                .items_center()
                .child(normal("内存上限(MB)", 10.5, t.text_muted))
                .child(
                    div()
                        .w(px(68.))
                        .child(form_input(&app.script_memory_limit_input, &t, true)),
                )
                .child(normal("0=不限", 9.5, t.text_faint)),
        )
        .child(
            row()
                .id("runner-stop-script-toggle")
                .flex_none()
                .gap(px(5.))
                .items_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_runner_stop_on_script_error(cx)))
                .child(check_box(app.runner_stop_on_script_error))
                .child(normal("Runner 脚本错误时停止", 10.5, t.text_muted)),
        )
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .items_center()
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Play), "调试 Pre", 26., true)
                        .id("script-debug-open-pre")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_script_debug(
                                apilogue_script::ScriptPhase::PreRequest,
                                cx,
                            )
                        })),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Play), "调试 Tests", 26., true)
                        .id("script-debug-open-tests")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_script_debug(apilogue_script::ScriptPhase::Tests, cx)
                        })),
                ),
        );

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .gap(px(6.))
        .child(constraints)
        .child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .gap(px(10.))
                .child(pane(
                    "Pre-request Script",
                    "请求发送前执行（JavaScript）",
                    &app.pre_script_input,
                ))
                .child(pane(
                    "Tests · Post-response",
                    "收到响应后执行（JavaScript）",
                    &app.test_script_input,
                ))
                .child(script_snippets_panel(app, &t, cx)),
        )
        .into_any_element()
}

/// Right-hand snippets library for the script editors (SCR-11). Clicking a
/// snippet appends its code to the matching Pre-request / Tests editor.
fn script_snippets_panel(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let mut list = col().w_full().gap(px(1.));
    let mut current_target: Option<ScriptSnippetTarget> = None;
    for snippet in SCRIPT_SNIPPETS {
        if current_target != Some(snippet.target) {
            current_target = Some(snippet.target);
            list = list.child(
                row()
                    .pt(px(6.))
                    .pb(px(2.))
                    .px(px(6.))
                    .gap(px(5.))
                    .child(icon(Ic::Terminal, t.text_faint, 10.))
                    .child(normal(snippet.target.label(), 10., t.text_faint)),
            );
        }
        let target = snippet.target;
        let title = snippet.title;
        let code = snippet.code;
        list = list.child(
            row()
                .id(SharedString::from(format!("script-snippet-{}", snippet.id)))
                .h(px(28.))
                .px(px(7.))
                .gap(px(5.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(move |style| style.bg(t.panel_2))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.insert_script_snippet(target, title, code, window, cx)
                }))
                .child(icon(Ic::Plus, t.accent_text, 10.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(normal(title, 10.5, t.text_2).truncate()),
                ),
        );
    }
    let notice = app.script_snippet_notice.as_ref().map(|message| {
        row()
            .flex_none()
            .px(px(8.))
            .py(px(6.))
            .gap(px(4.))
            .border_t_1()
            .border_color(t.line)
            .child(icon(Ic::Check, t.ok_text, 10.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(normal(message.clone(), 9.5, t.ok_text).truncate()),
            )
            .into_any_element()
    });
    let mut panel = col()
        .flex_none()
        .w(px(190.))
        .h_full()
        .rounded(px(10.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(
            row()
                .flex_none()
                .h(px(32.))
                .px(px(8.))
                .gap(px(5.))
                .bg(t.bg_2)
                .border_b_1()
                .border_color(t.line)
                .child(icon(Ic::Code, t.text_faint, 11.))
                .child(semibold("代码片段", 10.5, t.text_2))
                .child(div().flex_1())
                .child(normal(
                    format!("{} 个", SCRIPT_SNIPPETS.len()),
                    9.5,
                    t.text_faint,
                )),
        )
        .child(
            div()
                .id("script-snippets-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .child(div().px(px(4.)).py(px(2.)).child(list)),
        );
    if let Some(notice) = notice {
        panel = panel.child(notice);
    }
    panel.into_any_element()
}

/// Inline Markdown spans rendered as a single `StyledText` with byte-range
/// highlights (bold / italic / inline code / link) and mono overrides.
fn markdown_inline_text(
    t: &Tokens,
    spans: &[InlineSpan],
    size: f32,
    weight: FontWeight,
    color: Rgba,
) -> AnyElement {
    let mut plain = String::new();
    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let mut mono_ranges: Vec<(std::ops::Range<usize>, SharedString)> = Vec::new();
    for span in spans {
        let start = plain.len();
        match span {
            InlineSpan::Text(text) => plain.push_str(text),
            InlineSpan::Bold(text) => {
                plain.push_str(text);
                if plain.len() > start {
                    highlights.push((
                        start..plain.len(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Italic(text) => {
                plain.push_str(text);
                if plain.len() > start {
                    highlights.push((
                        start..plain.len(),
                        HighlightStyle {
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::BoldItalic(text) => {
                plain.push_str(text);
                if plain.len() > start {
                    highlights.push((
                        start..plain.len(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Strike(text) => {
                plain.push_str(text);
                if plain.len() > start {
                    highlights.push((
                        start..plain.len(),
                        HighlightStyle {
                            color: Some(t.text_faint.into()),
                            strikethrough: Some(StrikethroughStyle {
                                thickness: px(1.),
                                color: Some(t.text_faint.into()),
                            }),
                            ..Default::default()
                        },
                    ));
                }
            }
            InlineSpan::Styled {
                text,
                bold,
                italic,
                strike,
            } => {
                plain.push_str(text);
                if plain.len() > start {
                    let mut style = HighlightStyle::default();
                    if *bold {
                        style.font_weight = Some(FontWeight::BOLD);
                    }
                    if *italic {
                        style.font_style = Some(FontStyle::Italic);
                    }
                    if *strike {
                        style.color = Some(t.text_faint.into());
                        style.strikethrough = Some(StrikethroughStyle {
                            thickness: px(1.),
                            color: Some(t.text_faint.into()),
                        });
                    }
                    highlights.push((start..plain.len(), style));
                }
            }
            InlineSpan::Code(text) => {
                plain.push_str(text);
                if plain.len() > start {
                    let range = start..plain.len();
                    highlights.push((
                        range.clone(),
                        HighlightStyle {
                            color: Some(t.accent_text.into()),
                            background_color: Some(t.panel_2.into()),
                            ..Default::default()
                        },
                    ));
                    mono_ranges.push((range, SharedString::from(mono_family())));
                }
            }
            InlineSpan::Link { text, url } => {
                plain.push_str(text);
                if plain.len() > start {
                    highlights.push((
                        start..plain.len(),
                        HighlightStyle {
                            color: Some(t.accent_text.into()),
                            ..Default::default()
                        },
                    ));
                }
                if !url.is_empty() && url != text {
                    plain.push_str(&format!(" ({url})"));
                }
            }
        }
    }
    let styled = StyledText::new(plain)
        .with_highlights(highlights)
        .with_font_family_overrides(mono_ranges);
    div()
        .w_full()
        .text_size(px(size))
        .line_height(relative(1.55))
        .font_weight(weight)
        .text_color(color)
        .child(styled)
        .into_any_element()
}

fn markdown_table_cell(align: TableAlign, content: AnyElement) -> AnyElement {
    let inner = match align {
        TableAlign::Center => row().w_full().justify_center(),
        TableAlign::Right => row().w_full().justify_end(),
        TableAlign::Left => row().w_full().justify_start(),
    }
    .child(div().min_w(px(0.)).child(content));
    div()
        .flex_1()
        .min_w(px(0.))
        .px(px(9.))
        .py(px(6.))
        .child(inner)
        .into_any_element()
}

pub(crate) fn markdown_preview(t: &Tokens, blocks: &[MarkdownBlock]) -> AnyElement {
    let mut body = col().w_full().gap(px(9.));
    for block in blocks {
        let el: AnyElement = match block {
            MarkdownBlock::Heading { level, spans } => {
                let (size, weight) = match level {
                    1 => (19.0, FontWeight::BOLD),
                    2 => (16.0, FontWeight::BOLD),
                    3 => (14.5, FontWeight::SEMIBOLD),
                    _ => (13.0, FontWeight::SEMIBOLD),
                };
                col().w_full().gap(px(2.)).child(markdown_inline_text(
                    t,
                    spans,
                    size,
                    weight,
                    t.text,
                ))
                .into_any_element()
            }
            MarkdownBlock::Paragraph { spans } => {
                markdown_inline_text(t, spans, 12.5, FontWeight::NORMAL, t.text_2)
            }
            MarkdownBlock::CodeBlock { language, code } => {
                let mut code_col = col().w_full().gap(px(2.));
                if let Some(language) = language {
                    code_col = code_col.child(normal(language.clone(), 9.5, t.text_faint));
                }
                if code.is_empty() {
                    code_col = code_col.child(normal(" ", 11.5, t.code_fg));
                } else {
                    let total_lines = code.lines().count();
                    for line in code.lines().take(200) {
                        code_col = code_col.child(mono(
                            line.to_string(),
                            11.5,
                            t.code_fg,
                            FontWeight::NORMAL,
                        ));
                    }
                    if total_lines > 200 {
                        code_col = code_col.child(normal(
                            "… 代码块过长，仅预览前 200 行",
                            10.,
                            t.text_faint,
                        ));
                    }
                }
                div()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(8.))
                    .bg(t.code_bg)
                    .border_1()
                    .border_color(t.line)
                    .child(code_col)
                    .into_any_element()
            }
            MarkdownBlock::Quote { spans } => row()
                .relative()
                .w_full()
                .pl(px(11.))
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .bottom(px(0.))
                        .w(px(3.))
                        .rounded(px(2.))
                        .bg(t.accent_line),
                )
                .child(
                    div().flex_1().min_w(px(0.)).child(markdown_inline_text(
                        t,
                        spans,
                        12.5,
                        FontWeight::NORMAL,
                        t.text_muted,
                    )),
                )
                .into_any_element(),
            MarkdownBlock::ListItem {
                ordered,
                index,
                indent,
                spans,
            } => {
                let marker = if *ordered {
                    format!("{}.", index.unwrap_or(1))
                } else {
                    "•".to_string()
                };
                row()
                    .w_full()
                    .pl(px((*indent as f32) * 16.0))
                    .gap(px(6.))
                    .child(
                        div()
                            .w(px(22.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .child(mono(marker, 11.5, t.accent_text, FontWeight::SEMIBOLD)),
                    )
                    .child(div().flex_1().min_w(px(0.)).child(markdown_inline_text(
                        t,
                        spans,
                        12.5,
                        FontWeight::NORMAL,
                        t.text_2,
                    )))
                    .into_any_element()
            }
            MarkdownBlock::TaskItem {
                checked,
                indent,
                spans,
            } => {
                let mut box_el = div()
                    .w(px(14.))
                    .h(px(14.))
                    .rounded(px(3.))
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center();
                box_el = if *checked {
                    box_el.bg(t.accent).border_color(t.accent).child(icon(
                        Ic::Check,
                        t.bg,
                        9.,
                    ))
                } else {
                    box_el.bg(t.input).border_color(t.line_2)
                };
                row()
                    .w_full()
                    .pl(px((*indent as f32) * 16.0))
                    .gap(px(8.))
                    .items_start()
                    .child(div().pt(px(2.)).child(box_el))
                    .child(div().flex_1().min_w(px(0.)).child(markdown_inline_text(
                        t,
                        spans,
                        12.5,
                        if *checked {
                            FontWeight::NORMAL
                        } else {
                            FontWeight::MEDIUM
                        },
                        if *checked { t.text_muted } else { t.text_2 },
                    )))
                    .into_any_element()
            }
            MarkdownBlock::Table {
                headers,
                aligns,
                rows,
            } => {
                let mut table = col()
                    .w_full()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(t.line)
                    .overflow_hidden();
                let mut head = row().w_full().bg(t.panel_2);
                for (idx, cell) in headers.iter().enumerate() {
                    let align = aligns.get(idx).copied().unwrap_or(TableAlign::Left);
                    let content = markdown_inline_text(
                        t,
                        &apilogue_core::parse_inline(cell),
                        11.5,
                        FontWeight::SEMIBOLD,
                        t.text,
                    );
                    head = head.child(markdown_table_cell(align, content));
                }
                table = table.child(head);
                for row_cells in rows {
                    let mut body_row = row().w_full().border_t_1().border_color(t.line);
                    for (idx, cell) in row_cells.iter().enumerate() {
                        let align = aligns.get(idx).copied().unwrap_or(TableAlign::Left);
                        let content = markdown_inline_text(
                            t,
                            &apilogue_core::parse_inline(cell),
                            12.,
                            FontWeight::NORMAL,
                            t.text_2,
                        );
                        body_row = body_row.child(markdown_table_cell(align, content));
                    }
                    table = table.child(body_row);
                }
                table.into_any_element()
            }
            MarkdownBlock::Rule => div().w_full().my(px(2.)).h(px(1.)).bg(t.line).into_any_element(),
        };
        body = body.child(el);
    }
    body.into_any_element()
}

/// Request description tab (REQ-17): Markdown source editor on the left and a
/// live preview on the right.
fn description_editor(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let source = app.description_input.read(cx).value().to_string();
    let blocks = apilogue_core::parse_markdown(&source);
    let char_count = source.chars().count();
    let source_pane = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .gap(px(6.))
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .child(icon(Ic::File, t.text_muted, 12.))
                .child(semibold("请求描述（Markdown）", 11.5, t.text_2))
                .child(div().flex_1())
                .child(normal(
                    "标题 / 列表 / 任务列表 / 表格 / 代码块 / 引用 / 粗体 / 斜体 / 删除线 / 行内代码 / 链接",
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            editor_shell(&t)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .px(px(10.))
                        .py(px(8.))
                        .child(
                            Textarea::new(&app.description_input)
                                .appearance(false)
                                .bordered(false)
                                .h_full()
                                .w_full()
                                .text_size(px(app.code_font_size as f32))
                                .font_family(mono_family())
                                .text_color(t.code_fg),
                        ),
                )
                .into_any_element(),
        );
    let preview_body: AnyElement = if source.trim().is_empty() {
        col()
            .items_center()
            .pt(px(44.))
            .gap(px(6.))
            .child(icon_box(
                Ic::File,
                t.text_faint,
                20.,
                40.,
                11.,
                t.panel_2,
            ))
            .child(semibold("暂无描述", 12., t.text_2))
            .child(normal(
                "在左侧输入 Markdown，右侧实时预览",
                10.5,
                t.text_faint,
            ))
            .into_any_element()
    } else {
        markdown_preview(&t, &blocks)
    };
    let preview_pane = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .gap(px(6.))
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .child(icon(Ic::Eye, t.text_muted, 12.))
                .child(semibold("预览", 11.5, t.text_2))
                .child(div().flex_1())
                .child(normal(
                    format!("{} 个块 · {} 字符", blocks.len(), char_count),
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .rounded(px(10.))
                .bg(t.bg_2)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(
                    div()
                        .id("description-preview-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .child(div().p(px(14.)).child(preview_body)),
                )
                .into_any_element(),
        );
    div()
        .flex()
        .flex_row()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .gap(px(10.))
        .child(source_pane)
        .child(preview_pane)
        .into_any_element()
}

fn path_variables_card(app: &ApilogueApp, t: &Tokens, _cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let mut rows = col().w_full();
    for row_data in &app.path_rows {
        let input = Input::new(&row_data.value)
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .h(px(30.))
            .w_full()
            .text_size(px(12.))
            .font_family(mono_family())
            .text_color(t.text);
        rows = rows.child(
            row()
                .h(px(42.))
                .px(px(12.))
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .w(px(180.))
                        .flex_none()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(
                            mono(
                                format!(":{}", row_data.name),
                                12.,
                                t.syn_key,
                                FontWeight::MEDIUM,
                            )
                            .truncate(),
                        ),
                )
                .child(div().flex_1().min_w(px(0.)).child(input)),
        );
    }
    col()
        .flex_none()
        .w_full()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(
            row()
                .h(px(32.))
                .px(px(12.))
                .gap(px(8.))
                .bg(t.bg_2)
                .border_b_1()
                .border_color(t.line)
                .child(icon(Ic::Link, t.accent_text, 12.))
                .child(semibold("Path Variables（路径变量）", 11.5, t.text_2))
                .child(tag(
                    &t,
                    t.accent_text,
                    t.accent_soft,
                    format!("{} 个", app.path_rows.len()),
                ))
                .child(div().flex_1())
                .child(normal(
                    "来自 URL 路径中的 :name 占位符 · 发送时按路径段 URL 编码替换",
                    10.5,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .h(px(28.))
                .px(px(12.))
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(div().w(px(180.)).flex_none().child(normal(
                    "变量名（来自 URL）",
                    10.5,
                    t.text_faint,
                )))
                .child(div().flex_1().child(normal(
                    "变量值（支持 {{变量}}）",
                    10.5,
                    t.text_faint,
                ))),
        )
        .child(
            div()
                .id("path-vars-scroll")
                .max_h(px(180.))
                .overflow_y_scroll()
                .child(rows),
        )
        .into_any_element()
}

fn params_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let path_card = if app.path_rows.is_empty() {
        None
    } else {
        Some(path_variables_card(app, &t, cx))
    };
    let mut rows = col().w_full();
    if app.param_rows.is_empty() {
        rows = rows.child(
            row()
                .h(px(64.))
                .px(px(12.))
                .justify_center()
                .child(normal(
                    "暂无查询参数，点击下方「添加参数」或直接在 URL 中输入 ?a=1&b=2",
                    11.5,
                    t.text_faint,
                )),
        );
    }
    for (idx, row_data) in app.param_rows.iter().enumerate() {
        let check_box = if row_data.enabled {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.on_accent, 10.))
        } else {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.input)
                .border_1()
                .border_color(t.line_3)
        };
        let key_input = Input::new(&row_data.key)
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .h(px(28.))
            .w_full()
            .text_size(px(12.))
            .font_family(mono_family())
            .text_color(t.text);
        let value_input = Input::new(&row_data.value)
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .h(px(28.))
            .w_full()
            .text_size(px(12.))
            .font_family(mono_family())
            .text_color(t.text_2);
        rows = rows.child(
            row()
                .h(px(42.))
                .px(px(12.))
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .w(px(30.))
                        .flex()
                        .child(
                            div()
                                .id(("param-check", idx))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.toggle_param_enabled(idx, window, cx);
                                }))
                                .child(check_box),
                        ),
                )
                .child(div().flex_1().min_w(px(0.)).child(key_input))
                .child(div().flex_1().min_w(px(0.)).child(value_input))
                .child(
                    div()
                        .id(("param-del", idx))
                        .rounded(px(7.))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.delete_param_row(idx, window, cx);
                        }))
                        .child(icon_btn(Ic::Trash, t.text_faint, 12., 24., t.danger_soft)),
                ),
        );
    }

    let query_card = div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_col()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(
            row()
                .flex_none()
                .h(px(34.))
                .px(px(12.))
                .gap(px(8.))
                .bg(t.bg_2)
                .border_b_1()
                .border_color(t.line)
                .child(div().w(px(30.)).child(normal("启用", 11., t.text_faint)))
                .child(div().flex_1().child(normal("参数名（Key）", 11., t.text_faint)))
                .child(div().flex_1().child(normal("参数值（Value）", 11., t.text_faint)))
                .child(div().w(px(24.))),
        )
        .child(
            div()
                .id("params-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(rows),
        )
        .child(
            row()
                .id("param-add")
                .flex_none()
                .h(px(38.))
                .px(px(12.))
                .gap(px(7.))
                .border_t_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(move |s| s.bg(t.panel))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.add_param_row(window, cx);
                }))
                .child(icon(Ic::Plus, t.text_muted, 12.))
                .child(normal("添加参数", 12., t.text_muted))
                .child(div().flex_1())
                .child(normal(
                    "表格与 URL 双向同步 · 支持 {{变量}}",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element();
    let mut layout = col().flex_1().min_h(px(0.)).w_full().gap(px(10.));
    if let Some(path_card) = path_card {
        layout = layout.child(path_card);
    }
    layout.child(query_card).into_any_element()
}

fn form_input(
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
        .text_size(px(12.))
        .text_color(t.text);
    let input = if mono_font {
        input.font_family(mono_family())
    } else {
        input
    };
    row()
        .h(px(34.))
        .px(px(9.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(div().flex_1().min_w(px(0.)).child(input))
}

fn field_label(t: &Tokens, label: &'static str) -> Div {
    normal(label, 11., t.text_muted)
}

fn hint_text(t: &Tokens, text: &'static str) -> AnyElement {
    row()
        .items_start()
        .gap(px(6.))
        .child(icon(Ic::Info, t.text_faint, 12.))
        .child(div().flex_1().min_w(px(0.)).child(paragraph(text, 11., t.text_faint)))
        .into_any_element()
}

fn auth_kind_chip(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    current: AuthKind,
    kind: AuthKind,
    label: &'static str,
) -> AnyElement {
    let active = current == kind;
    let id = match kind {
        AuthKind::None => "auth-none",
        AuthKind::Bearer => "auth-bearer",
        AuthKind::Basic => "auth-basic",
        AuthKind::ApiKey => "auth-apikey",
        AuthKind::OAuth2 => "auth-oauth2",
        AuthKind::Digest => "auth-digest",
        AuthKind::Hawk => "auth-hawk",
        AuthKind::Ntlm => "auth-ntlm",
        AuthKind::JwtBearer => "auth-jwt-bearer",
        AuthKind::OAuth1 => "auth-oauth1",
        AuthKind::AwsSigV4 => "auth-aws-sigv4",
        AuthKind::Inherit => "auth-inherit",
    };
    let base = row()
        .h(px(30.))
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(7.))
        .border_1()
        .cursor_pointer();
    let el = if active {
        base.bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(icon(Ic::Check, t.accent_text, 11.))
            .child(semibold(label, 12., t.text))
    } else {
        base.bg(t.input)
            .border_color(t.line)
            .child(normal(label, 12., t.text_muted))
    };
    el.id(id)
        .on_click(cx.listener(move |this, _, _, cx| this.set_auth_kind(kind, cx)))
        .into_any_element()
}

fn auth_location_chip(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    current: AuthLocation,
    location: AuthLocation,
    label: &'static str,
) -> AnyElement {
    let active = current == location;
    let id = match location {
        AuthLocation::Header => "auth-loc-header",
        AuthLocation::Query => "auth-loc-query",
    };
    let base = row()
        .h(px(34.))
        .px(px(10.))
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .cursor_pointer();
    let el = if active {
        base.bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(semibold(label, 11.5, t.accent_text))
    } else {
        base.bg(t.input)
            .border_color(t.line)
            .child(normal(label, 11.5, t.text_muted))
    };
    el.id(id)
        .on_click(cx.listener(move |this, _, _, cx| this.set_auth_location(location, cx)))
        .into_any_element()
}

fn auth_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let mut form = col()
        .w_full()
        .px(px(16.))
        .py(px(14.))
        .gap(px(12.))
        .child(
            row()
                .flex_wrap()
                .gap(px(8.))
                .child(auth_kind_chip(
                    &t,
                    cx,
                    app.auth_kind,
                    AuthKind::Inherit,
                    "继承文件夹 / 集合",
                ))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::None, "无授权"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::Bearer, "Bearer Token"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::Basic, "Basic Auth"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::ApiKey, "API Key"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::OAuth2, "OAuth 2.0"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::Digest, "Digest Auth"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::Hawk, "Hawk"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::Ntlm, "NTLM"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::JwtBearer, "JWT Bearer"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::OAuth1, "OAuth 1.0a"))
                .child(auth_kind_chip(&t, cx, app.auth_kind, AuthKind::AwsSigV4, "AWS SigV4")),
        );

    match app.auth_kind {
        AuthKind::Inherit => {
            let (source, resolved) = app.inherited_auth_info();
            let summary = describe_auth(&resolved);
            let (title, detail) = if summary == "无授权" {
                (
                    format!("继承{source}的授权（当前未配置）"),
                    "所属文件夹与集合均未配置授权，本次请求不会携带授权信息。可在文件夹或集合配置的「授权」标签中设置 Bearer / Basic / API Key / OAuth2；选择上方其他类型可为此请求单独覆盖。".to_string(),
                )
            } else {
                (
                    format!("继承{source}的授权：{summary}"),
                    "发送请求（以及集合运行器）按 最近文件夹 → 上级文件夹 → 集合 的顺序解析继承授权；如需为此请求单独设置，点击上方其他授权类型即可覆盖。".to_string(),
                )
            };
            form = form.child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(9.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.line)
                    .child(icon(Ic::Shield, t.accent_text, 15.))
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(semibold(title, 12., t.text_2))
                            .child(paragraph(detail, 11., t.text_faint)),
                    ),
            );
        }
        AuthKind::None => {
            form = form.child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(9.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.line)
                    .child(icon(Ic::Shield, t.text_faint, 15.))
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(semibold("当前请求不携带授权信息", 12., t.text_2))
                            .child(paragraph(
                                "可在 Headers 中手动填写 Authorization；选择上方授权类型后，发送请求时会自动注入。",
                                11.,
                                t.text_faint,
                            )),
                    ),
            );
        }
        AuthKind::Bearer => {
            form = form
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Token"))
                        .child(div().w(px(460.)).max_w(px(460.)).child(form_input(&app.auth_token_input, &t, true))),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；发送时自动添加 Authorization: Bearer <token>；若 Headers 中已包含 Authorization 则跳过授权配置并提示。",
                ));
        }
        AuthKind::Basic => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "用户名"))
                                .child(form_input(&app.auth_user_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "密码"))
                                .child(form_input(&app.auth_pass_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；发送时自动添加 Authorization: Basic <base64(用户名:密码)>；若 Headers 中已包含 Authorization 则跳过授权配置并提示。",
                ));
        }
        AuthKind::ApiKey => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Key 名称"))
                                .child(form_input(&app.auth_key_name_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Key 值"))
                                .child(form_input(&app.auth_key_value_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_none()
                                .gap(px(6.))
                                .child(field_label(&t, "添加到"))
                                .child(
                                    row()
                                        .gap(px(6.))
                                        .child(auth_location_chip(
                                            &t,
                                            cx,
                                            app.auth_location,
                                            AuthLocation::Header,
                                            "Header",
                                        ))
                                        .child(auth_location_chip(
                                            &t,
                                            cx,
                                            app.auth_location,
                                            AuthLocation::Query,
                                            "Query Param",
                                        )),
                                ),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；Header 方式追加到请求头，Query 方式追加到 URL 查询参数；若 Headers 中已存在同名头则跳过并提示。",
                ));
        }
        AuthKind::Ntlm => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "用户名（DOMAIN\\user 或 user@domain）"))
                                .child(form_input(&app.auth_user_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "密码"))
                                .child(form_input(&app.auth_pass_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；用户名可写 DOMAIN\\user 或 UPN user@domain；收到 401 WWW-Authenticate: NTLM 后自动完成 NTLMv2 握手（无凭据请求 → Type1 → Type2 质询 → Type3，最多 3 次请求），仅发送 Authorization: NTLM …；若 Headers 中已存在 Authorization 则跳过；流式文件上传暂不支持 NTLM。",
                ));
        }
        AuthKind::Hawk => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Auth ID"))
                                .child(form_input(&app.auth_hawk_id_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Auth Key"))
                                .child(form_input(&app.auth_hawk_key_input, &t, true)),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .w(px(180.))
                                .gap(px(6.))
                                .child(field_label(&t, "Algorithm"))
                                .child(form_input(&app.auth_hawk_algorithm_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "ext（可选）"))
                                .child(form_input(&app.auth_hawk_ext_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；按 Hawk 1.0（@hapi/hawk）对 method / resource(query) / host / port / ts / nonce / ext 与请求体载荷哈希（sha256 / sha1）签名，自动添加 Authorization: Hawk …；POST 等带请求体时包含 hash 属性，无请求体时不包含；若 Headers 中已存在 Authorization 则跳过并提示；流式文件上传暂不支持 Hawk。",
                ));
        }
        AuthKind::Digest => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "用户名"))
                                .child(form_input(&app.auth_user_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "密码"))
                                .child(form_input(&app.auth_pass_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；首个请求收到 401 Digest 质询后自动按 RFC 7616 计算 Authorization: Digest … 并重试（MD5 / MD5-sess / SHA-256 / SHA-256-sess，qop auth / auth-int，最多重试 2 次）；若 Headers 中已存在 Authorization 则跳过；流式文件上传暂不支持 Digest 重试。",
                ));
        }
        AuthKind::JwtBearer => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "JWT Token"))
                                .child(form_input(&app.auth_token_input, &t, true)),
                        )
                        .child(
                            col()
                                .w(px(180.))
                                .gap(px(6.))
                                .child(field_label(&t, "Header 前缀"))
                                .child(form_input(&app.auth_jwt_prefix_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；发送时自动添加 Authorization: <前缀> <JWT Token>（前缀默认 Bearer，可自定义如 JWT / Token）；不生成或校验 JWT 签名，如需动态令牌可用脚本写入环境变量后引用；若 Headers 中已包含 Authorization 则跳过并提示。",
                ));
        }
        AuthKind::OAuth1 => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Consumer Key"))
                                .child(form_input(&app.auth_oauth1_consumer_key_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Consumer Secret"))
                                .child(form_input(
                                    &app.auth_oauth1_consumer_secret_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Access Token"))
                                .child(form_input(&app.auth_oauth1_token_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Token Secret"))
                                .child(form_input(&app.auth_oauth1_token_secret_input, &t, true)),
                        ),
                )
                .child(
                    col()
                        .w(px(240.))
                        .gap(px(6.))
                        .child(field_label(&t, "Realm（可选）"))
                        .child(form_input(&app.auth_oauth1_realm_input, &t, true)),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；OAuth 1.0a HMAC-SHA1 签名（RFC 5849），自动添加 Authorization: OAuth …（含 oauth_signature）；Query 参数与 application/x-www-form-urlencoded 请求体参数参与签名；若 Headers 中已包含 Authorization 则跳过并提示。",
                ));
        }
        AuthKind::AwsSigV4 => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Access Key ID"))
                                .child(form_input(&app.auth_aws_access_key_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Secret Access Key"))
                                .child(form_input(&app.auth_aws_secret_key_input, &t, true)),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Region"))
                                .child(form_input(&app.auth_aws_region_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Service"))
                                .child(form_input(&app.auth_aws_service_input, &t, true)),
                        ),
                )
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Session Token（可选）"))
                        .child(form_input(&app.auth_aws_session_token_input, &t, true)),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；发送前按 AWS Signature Version 4 对方法 / URL / Headers / 请求体签名，自动添加 X-Amz-Date 与 Authorization（S3 追加 X-Amz-Content-Sha256，临时凭据追加 X-Amz-Security-Token）；流式文件上传暂不支持签名；若 Headers 中已包含 Authorization 则跳过并提示。",
                ));
        }
        AuthKind::OAuth2 => {
            let status = oauth_token_status_text(&app.oauth_access_token, app.oauth_expires_at_ms);
            form = form
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Token 端点 URL"))
                        .child(
                            div()
                                .w(px(520.))
                                .max_w(px(520.))
                                .child(form_input(&app.oauth_token_url_input, &t, true)),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Client ID"))
                                .child(form_input(&app.oauth_client_id_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Client Secret"))
                                .child(form_input(&app.oauth_client_secret_input, &t, true)),
                        ),
                )
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Scope（可选）"))
                        .child(form_input(&app.oauth_scope_input, &t, true)),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "授权端点 URL（授权码流程）"))
                                .child(form_input(&app.oauth_authorization_url_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "设备授权端点 URL（设备码流程）"))
                                .child(form_input(
                                    &app.oauth_device_authorization_url_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .w(px(210.))
                                .gap(px(6.))
                                .child(field_label(&t, "回调端口（授权码流程）"))
                                .child(form_input(&app.oauth_redirect_port_input, &t, false)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "交互式授权流程（REQ-29）"))
                                .child(
                                    row()
                                        .items_center()
                                        .flex_wrap()
                                        .gap(px(8.))
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Secondary,
                                                Some(Ic::Link),
                                                "授权码流程…",
                                                30.,
                                                true,
                                            )
                                            .id("req-oauth-authcode-open")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_oauth_flow(
                                                    OAuthFlowKind::AuthorizationCode,
                                                    OAuthFlowTarget::Request,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Secondary,
                                                Some(Ic::Globe),
                                                "设备码流程…",
                                                30.,
                                                true,
                                            )
                                            .id("req-oauth-device-open")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_oauth_flow(
                                                    OAuthFlowKind::DeviceCode,
                                                    OAuthFlowTarget::Request,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                        ),
                                ),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(9.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Lock, t.accent_text, 15.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(8.))
                                .child(semibold("令牌缓存（加密保存在 state.json）", 12., t.text_2))
                                .child(paragraph(status, 11., t.text_muted))
                                .child(
                                    row()
                                        .gap(px(8.))
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Soft,
                                                Some(Ic::Refresh),
                                                "获取 Token",
                                                30.,
                                                true,
                                            )
                                            .id("req-oauth-fetch")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.fetch_oauth_token(cx)
                                            })),
                                        )
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Secondary,
                                                Some(Ic::Trash),
                                                "清除令牌",
                                                30.,
                                                true,
                                            )
                                            .id("req-oauth-clear")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.clear_oauth_token(cx)
                                            })),
                                        ),
                                ),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；有刷新令牌且访问令牌为空 / 过期时使用 refresh_token 授权，否则使用 client_credentials；发送请求时发现访问令牌为空或将在 30 秒内过期会自动刷新（刷新失败会给出重新授权提示）；若 Headers 中已包含 Authorization 则跳过授权配置并提示。授权码流程在本机 127.0.0.1 临时回调监听（端口被占用自动换下一个），浏览器打不开时可手动粘贴回调 URL / 授权码；设备码流程无需本地回调端口。",
                ));
            if let Some((ok, msg)) = &app.oauth_feedback {
                let fg = if *ok { t.ok_text } else { t.danger_text };
                form = form.child(
                    row()
                        .items_start()
                        .gap(px(7.))
                        .p(px(9.))
                        .rounded(px(8.))
                        .bg(if *ok { t.ok_soft } else { t.danger_soft })
                        .child(icon(if *ok { Ic::Check } else { Ic::Alert }, fg, 12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(paragraph(msg.clone(), 11., fg)),
                        ),
                );
            }
        }
    }

    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(
            div()
                .id("auth-form-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(form),
        )
        .into_any_element()
}

fn settings_editor(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let check_box = |checked: bool| -> Div {
        if checked {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.on_accent, 10.))
        } else {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.input)
                .border_1()
                .border_color(t.line_3)
        }
    };
    let version_chip = |version: RequestHttpVersion, id: &'static str| -> AnyElement {
        let active = app.http_version == version;
        let base = row()
            .id(id)
            .h(px(26.))
            .px(px(10.))
            .gap(px(4.))
            .items_center()
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_http_version(version, cx)));
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 10.))
                .child(semibold(version.label(), 11., t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .hover(move |s| s.bg(t.panel_2))
                .child(normal(version.label(), 11., t.text_muted))
        };
        el.into_any_element()
    };
    let duplicate_chip = |policy: DuplicateSendPolicy, id: &'static str| -> AnyElement {
        let active = app.duplicate_send_policy == policy;
        let base = row()
            .id(id)
            .h(px(26.))
            .px(px(10.))
            .gap(px(4.))
            .items_center()
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_duplicate_send_policy(policy, cx)
            }));
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 10.))
                .child(semibold(policy.label(), 11., t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .hover(move |s| s.bg(t.panel_2))
                .child(normal(policy.label(), 11., t.text_muted))
        };
        el.into_any_element()
    };

    let form = col()
        .w_full()
        .px(px(16.))
        .py(px(14.))
        .gap(px(14.))
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::Settings, t.text_muted, 14.))
                .child(bold("请求设置", 12.5, t.text)),
        )
        .child(
            col()
                .gap(px(6.))
                .child(field_label(&t, "超时时间（毫秒）"))
                .child(div().w(px(220.)).child(form_input(&app.timeout_input, &t, true)))
                .child(hint_text(
                    &t,
                    "默认 30000 ms；请求总耗时超过该值判定为超时；非法值或 0 会回退上次有效值并提示。",
                )),
        )
        .child(
            col()
                .gap(px(6.))
                .child(field_label(&t, "最大重定向次数"))
                .child(div().w(px(140.)).child(form_input(&app.max_redirects_input, &t, true)))
                .child(hint_text(
                    &t,
                    "跟随 3xx 重定向时最多跳转次数（1–50，默认 10）；非法值回退上次有效值；关闭重定向时忽略。",
                )),
        )
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(
            row()
                .id("setting-follow-redirects")
                .gap(px(8.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_follow_redirects(cx)))
                .child(check_box(app.follow_redirects))
                .child(normal("跟随 3xx 重定向", 12., t.text)),
        )
        .child(hint_text(
            &t,
            "关闭后 3xx 响应将直接返回、不再自动跳转；开启时会跟随 Location 并返回最终响应。",
        ))
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(
            row()
                .id("setting-verify-tls")
                .gap(px(8.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_verify_tls(cx)))
                .child(check_box(app.verify_tls))
                .child(normal("校验 TLS / SSL 证书", 12., t.text)),
        )
        .child(hint_text(
            &t,
            "关闭后会接受自签名或过期证书，仅建议本地调试使用；默认开启校验。需同时开启「设置 → 代理与网络」中的全局 TLS 校验（默认开启）；全局关闭时本开关无法恢复校验。",
        ))
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(
            col()
                .gap(px(6.))
                .child(field_label(&t, "HTTP 代理"))
                .child(form_input(&app.proxy_input, &t, true))
                .child(hint_text(
                    &t,
                    "填写后优先于「设置 → 代理与网络」的全局代理与环境变量；留空时使用全局自定义代理（若启用），否则按 HTTPS_PROXY / HTTP_PROXY / ALL_PROXY 与 NO_PROXY 绕过规则解析，未设置则使用系统代理。自定义填写 http:// 或 https:// 代理地址，支持 http://user:pass@host:port，全局绕过列表始终生效。",
                )),
        )
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(
            col()
                .gap(px(6.))
                .child(field_label(&t, "HTTP 版本"))
                .child(
                    row()
                        .gap(px(6.))
                        .child(version_chip(RequestHttpVersion::Auto, "setting-http-auto"))
                        .child(version_chip(RequestHttpVersion::Http1, "setting-http-http1"))
                        .child(version_chip(RequestHttpVersion::Http2, "setting-http-http2"))
                        .child(version_chip(RequestHttpVersion::Http3, "setting-http-http3")),
                )
                .child(hint_text(
                    &t,
                    "自动由服务器协商；HTTP/1.1 强制 HTTP/1；HTTP/2 使用 h2 先验知识；HTTP/3 使用 QUIC（仅支持 https://，直连、暂不支持代理，支持流式文件 / 表单上传与取消，可复用自定义 CA / 证书校验 / PEM 客户端证书）。",
                )),
        )
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(
            col()
                .gap(px(6.))
                .child(field_label(&t, "重复发送（同一请求仍在等待响应时）"))
                .child(
                    row()
                        .gap(px(6.))
                        .child(duplicate_chip(
                            DuplicateSendPolicy::CancelPrevious,
                            "setting-duplicate-cancel",
                        ))
                        .child(duplicate_chip(
                            DuplicateSendPolicy::Parallel,
                            "setting-duplicate-parallel",
                        )),
                )
                .child(hint_text(
                    &t,
                    "取消前一次（默认）：点击「重新发送」会取消仍在等待的前一次请求并立即发送新请求；并行发送：可同时发送多次，仅最新一次发起的结果更新响应区，较早完成的结果仍写入历史。每个标签页独立保存响应与测试结果。",
                )),
        )
        .child(div().w_full().h(px(1.)).bg(t.line))
        .child(hint_text(
            &t,
            "自动解压 gzip / deflate / br / zstd（默认开启）。以上设置均按请求独立保存并随集合同步；重复发送策略保存在本机应用设置中。",
        ));

    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(
            div()
                .id("settings-form-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(form),
        )
        .into_any_element()
}

fn headers_editor(app: &ApilogueApp, t: &Tokens, header_count: usize) -> AnyElement {
    let t = *t;
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .gap(px(6.))
        .child(
            editor_shell(&t)
                .child(gutter(&t, header_count.max(1)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .px(px(12.))
                        .py(px(8.))
                        .child(
                            Textarea::new(&app.headers_input)
                                .appearance(false)
                                .bordered(false)
                                .h_full()
                                .w_full()
                                .text_size(px(app.code_font_size as f32))
                                .font_family(mono_family())
                                .text_color(t.code_fg),
                        ),
                ),
        )
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .child(icon(Ic::Info, t.text_faint, 12.))
                .child(normal(
                    "每行一个 Header：Name: Value；# 开头为注释；支持 {{变量}}；Content-Type 未填写时按 Body 自动补充",
                    11.,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn response_panel(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let panel = match &app.response {
        ResponseState::Sample => sample_panel(app, t, cx),
        ResponseState::Loading => loading_panel(app, t, cx),
        ResponseState::Success(data) => success_panel(app, t, data, cx),
        ResponseState::Error(message) => error_panel(app, t, message, cx),
    };
    div()
        .id("response-context-zone")
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .w_full()
        .flex()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.open_context_menu(
                    ContextMenuTarget::Response,
                    f32::from(event.position.x),
                    f32::from(event.position.y),
                    cx,
                );
            }),
        )
        .child(panel)
        .into_any_element()
}

fn status_tone(status: u16) -> Tone {
    if (200..300).contains(&status) {
        Tone::Ok
    } else if (300..400).contains(&status) {
        Tone::Warn
    } else {
        Tone::Danger
    }
}

/// UX-20: drag handle that exports the current response text as a real text
/// file via the OS drag session (can be dropped into Explorer / editors).
fn drag_out_response_text(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let t = *t;
    let ResponseState::Success(data) = &app.response else {
        return div()
            .id("res-drag-text")
            .rounded(px(7.))
            .child(icon_btn(Ic::Upload, t.text_faint, 13., 24., t.panel_2))
            .into_any_element();
    };
    let drag = DragOutText {
        text: data.body_text.clone(),
        path: std::env::temp_dir()
            .join("apilogue-drag-out")
            .join("response-body.txt"),
    };
    let ghost_t = t;
    let tip_t = t;
    div()
        .id("res-drag-text")
        .role(Role::Button)
        .aria_label(crate::i18n::tr("拖出响应文本"))
        .rounded(px(7.))
        .cursor_pointer()
        .tooltip(move |_, cx| {
            let view = cx.new(|_| TextTip {
                text: "按住拖动：把响应文本导出为文件，可拖到资源管理器或编辑器".into(),
                t: tip_t,
            });
            view.into()
        })
        .on_drag(drag, move |info: &DragOutText, position, _, cx| {
            if let Some(parent) = info.path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&info.path, info.text.as_bytes());
            cx.new(|_| DragGhost::label("拖出响应文本", position, &ghost_t))
        })
        .external_drag_payload(|info: &DragOutText, _, _| {
            Some(ExternalDragPayload::Files(FileDragPaths::new([(
                info.path.clone(),
                false,
            )])))
        })
        .child(icon_btn(Ic::Upload, t.text_muted, 13., 24., t.panel_2))
        .into_any_element()
}

fn response_actions(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let vertical = app.response_view.layout == ResponseLayout::Vertical;
    row()
        .gap(px(1.))
        .child(
            div()
                .id("response-layout-toggle")
                .role(Role::Button)
                .aria_label(if vertical { "切换为左右分栏" } else { "切换为上下分栏" })
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_response_layout(cx)))
                .child(icon_btn(
                    if vertical { Ic::SplitColumns } else { Ic::SplitRows },
                    t.text_muted,
                    13.,
                    24.,
                    t.panel_2,
                )),
        )
        .child(
            div()
                .id("res-copy")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("复制响应体"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.copy_response(cx)))
                .child(icon_btn(Ic::Copy, t.text_muted, 13., 24., t.panel_2)),
        )
        .child(
            div()
                .id("res-save")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("保存响应体到文件"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.save_response_file(window, cx)))
                .child(icon_btn(Ic::Save, t.text_muted, 13., 24., t.panel_2)),
        )
        .child(drag_out_response_text(app, t))
        .child(
            div()
                .id("res-snapshot")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("保存请求与响应快照"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.save_response_snapshot(cx)))
                .child(icon_btn(
                    Ic::Camera,
                    if matches!(app.response, ResponseState::Success(_)) {
                        t.text_muted
                    } else {
                        t.text_faint
                    },
                    13.,
                    24.,
                    t.panel_2,
                )),
        )
        .child(
            div()
                .id("res-snapshots")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("打开快照列表"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.open_snapshots(cx)))
                .child(icon_btn(
                    Ic::Layers,
                    if app.snapshots.is_empty() {
                        t.text_muted
                    } else {
                        t.accent_text
                    },
                    13.,
                    24.,
                    t.panel_2,
                )),
        )
        .child(
            div()
                .id("res-example-save")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("保存为响应示例"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.save_response_example(cx)))
                .child(icon_btn(
                    Ic::Package,
                    if matches!(app.response, ResponseState::Success(_)) {
                        t.text_muted
                    } else {
                        t.text_faint
                    },
                    13.,
                    24.,
                    t.panel_2,
                )),
        )
        .child(
            div()
                .id("res-examples-open")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("打开响应示例列表"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.open_examples(window, cx)))
                .child(icon_btn(
                    Ic::File,
                    if app.active_request_examples().is_empty() {
                        t.text_muted
                    } else {
                        t.accent_text
                    },
                    13.,
                    24.,
                    t.panel_2,
                )),
        )
        .child(
            div()
                .id("res-compare")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("响应对比"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.open_compare(cx)))
                .child(icon_btn(Ic::Diff, t.text_muted, 13., 24., t.panel_2)),
        )
        .into_any_element()
}

fn loading_panel(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(pill(&t, Tone::Neutral, Some(Ic::Refresh), "请求中…"))
        .child(
            button(&t, BtnKind::Secondary, Some(Ic::Stop), "取消请求", 26., true)
                .id("res-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.cancel_active_request(cx))),
        )
        .child(div().flex_1())
        .child(response_actions(app, &t, cx));
    let upload = app
        .upload_control
        .as_ref()
        .filter(|control| control.total() > 0);
    let uploading = upload
        .map(|control| control.uploaded() < control.total())
        .unwrap_or(false);
    let body = div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .child(if let Some(control) = upload {
            let total = control.total();
            let uploaded = control.uploaded();
            let pct = control.percent();
            let segments = 36usize;
            let filled = ((pct as usize * segments) + 50) / 100;
            let mut bar = row().w(px(360.)).gap(px(3.));
            for idx in 0..segments {
                bar = bar.child(
                    div()
                        .flex_1()
                        .h(px(5.))
                        .rounded(px(2.))
                        .bg(if idx < filled { t.accent } else { t.line }),
                );
            }
            col()
                .items_center()
                .gap(px(9.))
                .child(icon(Ic::Upload, t.accent_text, 20.))
                .child(semibold(
                    if uploading {
                        "正在流式上传文件…"
                    } else {
                        "上传完成，等待服务器响应…"
                    },
                    12.5,
                    t.text_2,
                ))
                .child(bar)
                .child(
                    row()
                        .gap(px(8.))
                        .child(mono(format!("{pct}%"), 12., t.accent_text, FontWeight::SEMIBOLD))
                        .child(normal(
                            format!(
                                "已上传 {} / {} · 分块读取，不占用整文件内存",
                                apilogue_core::human_size(uploaded as usize),
                                apilogue_core::human_size(total as usize)
                            ),
                            11.,
                            t.text_muted,
                        )),
                )
                .child(normal(
                    "可按 Esc 或点击「取消请求」中止上传",
                    11.,
                    t.text_faint,
                ))
        } else {
            col()
                .items_center()
                .gap(px(8.))
                .child(icon(Ic::Refresh, t.accent_text, 20.))
                .child(semibold("正在发送请求…", 12.5, t.text_2))
                .child(normal(
                    "等待服务器响应 · 可按 Esc 或点击「取消请求」停止等待",
                    11.,
                    t.text_faint,
                ))
        });
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(body)
        .into_any_element()
}

fn error_panel(app: &ApilogueApp, t: &Tokens, message: &str, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let cancelled = message.starts_with("已取消请求");
    let head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(if cancelled {
            pill(&t, Tone::Warn, Some(Ic::Stop), "已取消")
        } else {
            pill(&t, Tone::Danger, Some(Ic::Alert), "请求失败")
        })
        .child(div().flex_1())
        .child(response_actions(app, &t, cx));
    let body = div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .child(
            col()
                .w(px(560.))
                .gap(px(8.))
                .child(if cancelled {
                    icon_box(Ic::Stop, t.warn_text, 20., 42., 12., t.warn_soft)
                } else {
                    icon_box(Ic::Alert, t.danger_text, 20., 42., 12., t.danger_soft)
                })
                .child(bold(
                    if cancelled {
                        "请求已取消"
                    } else {
                        "请求发送失败"
                    },
                    13.5,
                    t.text,
                ))
                .child(
                    div()
                        .w(px(540.))
                        .child(div().child(paragraph(message.to_string(), 12., t.text_muted))),
                )
                .child(normal(
                    if cancelled {
                        "已停止等待响应；后台请求如果稍后完成，其结果会被忽略且不写入历史。"
                    } else {
                        "请检查 URL、网络连接与超时设置后重试"
                    },
                    11.,
                    t.text_faint,
                )),
        );
    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(body)
        .into_any_element()
}

fn res_tab_dyn(t: &Tokens, label: &'static str, badge: Option<String>, active: bool) -> Div {
    let mut el = row()
        .relative()
        .h(px(30.))
        .px(px(9.))
        .gap(px(6.))
        .cursor_pointer();
    if active {
        el = el.child(semibold(label, 12., t.text));
    } else {
        el = el.child(normal(label, 12., t.text_muted));
    }
    if let Some(badge) = badge {
        let fg = if active { t.accent_text } else { t.text_faint };
        el = el.child(txt(badge, 10.5, fg, FontWeight::SEMIBOLD));
    }
    if active {
        el = el.child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .h(px(2.))
                .bg(t.accent),
        );
    }
    el
}

fn res_tab_id(tab: ResponseTab) -> &'static str {
    match tab {
        ResponseTab::Body => "rtab-body",
        ResponseTab::Headers => "rtab-headers",
        ResponseTab::Cookies => "rtab-cookies",
        ResponseTab::Tests => "rtab-tests",
    }
}

fn tests_badge(app: &ApilogueApp) -> Option<String> {
    if app.test_results.is_empty() {
        None
    } else {
        let passed = app
            .test_results
            .iter()
            .filter(|t| t.passed && !t.skipped)
            .count();
        Some(format!("{}/{}", passed, app.test_results.len()))
    }
}

fn test_result_chip(t: &Tokens, name: &str, passed: bool, skipped: bool) -> AnyElement {
    let (fg, bg, ic) = if skipped {
        (t.text_muted, t.panel_2, Ic::ChevRight)
    } else if passed {
        (t.ok_text, t.ok_soft, Ic::Check)
    } else {
        (t.danger_text, t.danger_soft, Ic::Close)
    };
    row()
        .flex_none()
        .h(px(24.))
        .px(px(8.))
        .gap(px(5.))
        .rounded(px(6.))
        .bg(bg)
        .child(icon(ic, fg, 11.))
        .child(
            div()
                .max_w(px(190.))
                .overflow_hidden()
                .child(normal(name.to_string(), 11.5, fg).truncate()),
        )
        .into_any_element()
}

fn tests_panel(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let skipped = app.test_results.iter().filter(|r| r.skipped).count();
    let passed = app
        .test_results
        .iter()
        .filter(|r| r.passed && !r.skipped)
        .count();
    let failed = app.test_results.len().saturating_sub(passed + skipped);
    let mut content = col().w_full().px(px(12.)).py(px(10.)).gap(px(10.));

    if app.test_results.is_empty() && app.script_logs.is_empty() && app.script_error.is_none() {
        content = content.child(
            col()
                .items_center()
                .py(px(36.))
                .gap(px(6.))
                .child(icon(Ic::Shield, t.text_faint, 20.))
                .child(normal("尚无测试结果", 11.5, t.text_muted))
                .child(normal(
                    "在「脚本 › Tests」中编写 pm.test(...) 后发送请求即可查看断言结果",
                    10.5,
                    t.text_faint,
                )),
        );
    } else {
        if let Some(err) = &app.script_error {
            content = content.child(
                col()
                    .gap(px(4.))
                    .child(
                        row()
                            .gap(px(6.))
                            .child(icon(Ic::Alert, t.warn, 12.))
                            .child(semibold("脚本错误", 11.5, t.warn_text)),
                    )
                    .child(
                        div()
                            .p(px(8.))
                            .rounded(px(7.))
                            .bg(t.warn_soft)
                            .border_1()
                            .border_color(alpha_hex(0xfbbf24, 0.26))
                            .child(paragraph(err.clone(), 11., t.warn_text)),
                    ),
            );
        }
        if !app.test_results.is_empty() {
            let mut summary = row()
                .gap(px(8.))
                .pb(px(4.))
                .child(icon(Ic::Shield, t.text_muted, 13.))
                .child(semibold("测试结果", 11.5, t.text_2))
                .child(div().flex_1())
                .child(normal(format!("{passed} 通过"), 11., t.ok_text));
            if skipped > 0 {
                summary = summary.child(normal(format!("{skipped} 跳过"), 11., t.text_muted));
            }
            summary = summary.child(normal(
                format!("{failed} 失败"),
                11.,
                if failed > 0 { t.danger_text } else { t.text_faint },
            ));
            let mut tests = col().w_full().gap(px(2.)).child(summary);
            for result in &app.test_results {
                let skipped_test = result.skipped;
                let (fg, ic) = if skipped_test {
                    (t.text_muted, Ic::ChevRight)
                } else if result.passed {
                    (t.ok, Ic::Check)
                } else {
                    (t.danger, Ic::Close)
                };
                let name_color = if skipped_test {
                    t.text_muted
                } else if result.passed {
                    t.text_2
                } else {
                    t.danger_text
                };
                let mut title = row()
                    .gap(px(6.))
                    .child(raw_normal(result.name.clone(), 11.5, name_color));
                if !result.passed && !skipped_test {
                    if let Some(line) = result.line {
                        title = title.child(normal(format!("第 {line} 行"), 10., t.text_faint));
                    }
                }
                if skipped_test {
                    title = title.child(normal("跳过", 10., t.text_faint));
                }
                let mut body = col().flex_1().min_w(px(0.)).gap(px(2.)).child(title);
                if let Some(err) = &result.error {
                    if !skipped_test {
                        body = body.child(paragraph(err.clone(), 10.5, t.danger_text));
                    }
                }
                tests = tests.child(
                    row()
                        .items_start()
                        .gap(px(8.))
                        .py(px(4.))
                        .border_t_1()
                        .border_color(t.line)
                        .child(div().mt(px(2.)).child(icon(ic, fg, 12.)))
                        .child(body),
                );
            }
            content = content.child(tests);
        }
        if !app.script_logs.is_empty() {
            content = content
                .child(div().h(px(1.)).w_full().bg(t.line))
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon(Ic::Terminal, t.text_muted, 12.))
                        .child(semibold("Console", 11.5, t.text_2))
                        .child(div().flex_1())
                        .child(normal(format!("{} 条", app.script_logs.len()), 10.5, t.text_faint)),
                );
            let code_size = app.code_font_size as f32;
            let mut logs = col().w_full().gap(px(4.));
            for entry in &app.script_logs {
                let color = match entry.level.as_str() {
                    "error" => t.danger_text,
                    "warn" => t.warn_text,
                    "info" => t.accent_text,
                    _ => t.text_muted,
                };
                logs = logs.child(
                    row()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            div()
                                .w(px(42.))
                                .flex_none()
                                .child(mono(
                                    entry.level.clone(),
                                    (code_size - 2.5).max(9.),
                                    color,
                                    FontWeight::SEMIBOLD,
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(
                                    paragraph(entry.message.clone(), code_size, t.text_2)
                                        .font_family(mono_family()),
                                ),
                        ),
                );
            }
            content = content.child(logs);
        }
    }

    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(
            div()
                .id("tests-panel-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(content),
        )
        .into_any_element()
}

fn res_tab_btn(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    tab: ResponseTab,
    label: &'static str,
    badge: Option<String>,
) -> AnyElement {
    let active = app.response_tab == tab;
    res_tab_dyn(t, label, badge, active)
        .id(res_tab_id(tab))
        .role(Role::Tab)
        .aria_selected(active)
        .aria_label(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.response_tab = tab;
            cx.notify();
        }))
        .into_any_element()
}

fn body_mode_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    mode: BodyMode,
    label: &'static str,
    active: bool,
) -> AnyElement {
    let id = match mode {
        BodyMode::Pretty => "body-pretty",
        BodyMode::Raw => "body-raw",
        BodyMode::Preview => "body-preview",
        BodyMode::Hex => "body-hex",
    };
    let el = row()
        .id(id)
        .role(Role::Button)
        .aria_label(format!("响应视图 {label}"))
        .aria_selected(active)
        .h(px(22.))
        .px(px(9.))
        .rounded(px(5.))
        .justify_center()
        .cursor_pointer();
    let el = if active {
        el.bg(t.panel_3)
            .child(txt(label, 11., t.text, FontWeight::SEMIBOLD))
    } else {
        el.child(normal(label, 11., t.text_muted))
    };
    el.on_click(cx.listener(move |this, _, _, cx| {
        this.body_mode = mode;
        cx.notify();
    }))
    .into_any_element()
}

fn fold_action_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    label: &'static str,
    collapse: bool,
) -> AnyElement {
    let t = *t;
    div()
        .id(id)
        .flex_none()
        .h(px(24.))
        .px(px(7.))
        .gap(px(4.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel_2))
        .on_click(cx.listener(move |this, _, _, cx| {
            if collapse {
                this.collapse_all_response_folds(cx);
            } else {
                this.expand_all_response_folds(cx);
            }
        }))
        .child(icon(
            if collapse { Ic::ChevUp } else { Ic::ChevDown },
            t.text_muted,
            11.,
        ))
        .child(normal(label, 10.5, t.text_muted))
        .into_any_element()
}

fn response_tools(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    search: SearchSummary,
) -> AnyElement {
    let t = *t;
    let query = app.response_search_input.read(cx).value().trim().to_string();
    let can_fold = app.response_tab == ResponseTab::Body
        && app.body_mode == BodyMode::Pretty
        && matches!(app.response, ResponseState::Success(_));
    let mut cluster = row().gap(px(4.));
    if can_fold {
        cluster = cluster
            .child(fold_action_btn(&t, cx, "res-fold-all", "全部折叠", true))
            .child(fold_action_btn(&t, cx, "res-expand-all", "全部展开", false));
    }
    cluster = cluster
        .child(
            row()
                .w(px(if app.response_view.layout == ResponseLayout::Horizontal {
                    128.
                } else {
                    170.
                }))
                .h(px(26.))
                .px(px(8.))
                .gap(px(6.))
                .rounded(px(7.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .child(icon(Ic::Search, t.text_faint, 11.))
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Input::new(&app.response_search_input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .h(px(24.))
                            .w_full()
                            .text_size(px(11.5))
                            .text_color(t.text),
                    ),
                ),
        )
        .child(search_toggle_btn(
            &t,
            cx,
            "response-search-case",
            "Aa",
            app.response_search_case_sensitive,
            false,
        ))
        .child(search_toggle_btn(
            &t,
            cx,
            "response-search-regex",
            ".*",
            app.response_search_regex,
            true,
        ));
    if !query.is_empty() {
        let invalid = matches!(search, SearchSummary::Invalid);
        let total = match search {
            SearchSummary::Count(n) => n,
            _ => 0,
        };
        let has_matches = total > 0 && !invalid;
        let counter_text = if invalid {
            "正则错误".to_string()
        } else if total == 0 {
            "0/0".to_string()
        } else {
            format!("{}/{}", app.response_search_current % total + 1, total)
        };
        cluster = cluster
            .child(
                row().flex_none().justify_end().min_w(px(44.)).child(normal(
                    counter_text,
                    10.5,
                    if invalid {
                        t.danger_text
                    } else if has_matches {
                        t.text_2
                    } else {
                        t.text_faint
                    },
                )),
            )
            .child(search_nav_btn(
                &t,
                cx,
                "response-search-prev",
                Ic::ChevUp,
                false,
                has_matches,
            ))
            .child(search_nav_btn(
                &t,
                cx,
                "response-search-next",
                Ic::ChevDown,
                true,
                has_matches,
            ));
    }

    row()
        .gap(px(8.))
        .ml(px(8.))
        .child(
            row()
                .p(px(2.))
                .gap(px(2.))
                .rounded(px(7.))
                .border_1()
                .border_color(t.line)
                .bg(t.input)
                .child(body_mode_btn(&t, cx, BodyMode::Pretty, "Pretty", app.body_mode == BodyMode::Pretty))
                .child(body_mode_btn(&t, cx, BodyMode::Raw, "Raw", app.body_mode == BodyMode::Raw))
                .child(body_mode_btn(
                    &t,
                    cx,
                    BodyMode::Preview,
                    "Preview",
                    app.body_mode == BodyMode::Preview,
                ))
                .child(body_mode_btn(&t, cx, BodyMode::Hex, "Hex", app.body_mode == BodyMode::Hex)),
        )
        .child(cluster)
        .child(
            div()
                .id("response-view-settings")
                .role(Role::Button)
                .aria_label(crate::i18n::tr("响应视图设置"))
                .rounded(px(7.))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_response_view_panel(cx)))
                .child(icon_btn(
                    Ic::Settings,
                    if app.show_response_view {
                        t.accent_text
                    } else {
                        t.text_muted
                    },
                    13.,
                    24.,
                    if app.show_response_view {
                        t.accent_soft
                    } else {
                        t.panel_2
                    },
                )),
        )
        .into_any_element()
}

/// Compact text toggle (`Aa` case sensitivity / `.*` regex) for response search (RES-19).
fn search_toggle_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    label: &'static str,
    active: bool,
    regex: bool,
) -> AnyElement {
    let t = *t;
    div()
        .id(id)
        .flex_none()
        .h(px(26.))
        .px(px(6.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if active { t.accent_soft } else { t.input })
        .border_1()
        .border_color(if active { t.accent_line } else { t.line })
        .hover(move |s| s.border_color(t.line_3))
        .child(mono(
            label,
            11.,
            if active { t.accent_text } else { t.text_muted },
            if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            },
        ))
        .on_click(cx.listener(move |this, _, _, cx| {
            if regex {
                this.toggle_response_search_regex(cx);
            } else {
                this.toggle_response_search_case_sensitive(cx);
            }
        }))
        .into_any_element()
}

/// Previous / next response search match button (RES-19).
fn search_nav_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    ic: Ic,
    forward: bool,
    enabled: bool,
) -> AnyElement {
    let t = *t;
    let color = if enabled { t.text_2 } else { t.text_faint };
    div()
        .id(id)
        .flex_none()
        .size(px(24.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel_2))
        .child(icon(ic, color, 12.))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.jump_response_search(forward, cx);
        }))
        .into_any_element()
}

fn code_placeholder(t: &Tokens, text: &'static str) -> AnyElement {
    div()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .child(normal(text, 12., t.text_faint))
        .into_any_element()
}

fn headers_view_btn(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    raw: bool,
    label: &'static str,
    active: bool,
) -> AnyElement {
    let id = if raw {
        "headers-view-raw"
    } else {
        "headers-view-list"
    };
    let el = row()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(active)
        .h(px(22.))
        .px(px(9.))
        .rounded(px(5.))
        .justify_center()
        .cursor_pointer();
    let el = if active {
        el.bg(t.panel_3)
            .child(txt(label, 11., t.text, FontWeight::SEMIBOLD))
    } else {
        el.child(normal(label, 11., t.text_muted))
    };
    el.on_click(cx.listener(move |this, _, _, cx| {
        this.response_headers_raw = raw;
        cx.notify();
    }))
    .into_any_element()
}

fn hex_body_panel(
    t: &Tokens,
    bytes: &[u8],
    view: &ResponseViewData,
    sidebar_width: f32,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let dump = hex_dump(bytes, MAX_HEX_BYTES);
    let note = if bytes.len() > MAX_HEX_BYTES {
        Some(format!(
            "Hex 视图已截断：仅显示前 {} / {} 字节",
            MAX_HEX_BYTES,
            bytes.len()
        ))
    } else {
        None
    };
    let (lines, _) = body_to_lines(&dump, &t, dump.len(), false);
    code_scroll(
        &t,
        &lines,
        note.as_deref(),
        view,
        None,
        None,
        sidebar_width,
        None,
        None,
        cx,
    )
}

fn headers_panel(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    data: &HttpResponseData,
    raw_text: &str,
) -> AnyElement {
    let t = *t;
    let headers = &data.headers;
    let toolbar = row()
        .flex_none()
        .justify_between()
        .px(px(12.))
        .py(px(8.))
        .border_b_1()
        .border_color(t.line)
        .child(normal(
            if app.response_headers_raw {
                "原始响应头（状态行 + Headers）"
            } else {
                "响应头列表"
            },
            11.,
            t.text_muted,
        ))
        .child(
            row()
                .gap(px(6.))
                .items_center()
                .child(
                    div()
                        .id("headers-copy-raw")
                        .rounded(px(7.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.copy_response_headers(cx)))
                        .child(icon_btn(Ic::Copy, t.text_muted, 12., 24., t.panel_2)),
                )
                .child(
                    row()
                        .p(px(2.))
                        .gap(px(2.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(t.line)
                        .bg(t.input)
                        .child(headers_view_btn(&t, cx, false, "列表", !app.response_headers_raw))
                        .child(headers_view_btn(&t, cx, true, "原始", app.response_headers_raw)),
                ),
        );

    // RES-15: header / body / total size + approximate timing breakdown.
    let mut size_line = format!(
        "Header {} · Body {} · 总计 {}",
        human_size(data.headers_bytes_len),
        human_size(data.body_bytes_len),
        human_size(data.headers_bytes_len + data.body_bytes_len)
    );
    // RES-18: show compressed wire size vs decompressed size when applicable.
    if !data.encodings.is_empty() && data.wire_bytes_len != data.body_bytes_len {
        size_line.push_str(&format!(
            " · {} 传输 {} → 解压 {}",
            data.encodings.join("+").to_ascii_uppercase(),
            human_size(data.wire_bytes_len),
            human_size(data.body_bytes_len)
        ));
    }
    let timing_line = format!(
        "首字节 {} ms · 下载 {} ms · 总耗时 {} ms",
        data.ttfb_ms, data.download_ms, data.elapsed_ms
    );
    let meta = row()
        .flex_none()
        .px(px(12.))
        .py(px(6.))
        .gap(px(8.))
        .border_b_1()
        .border_color(t.line)
        .child(icon(Ic::Info, t.text_faint, 11.))
        .child(normal(size_line, 10.5, t.text_faint))
        .child(div().flex_1())
        .child(normal(timing_line, 10.5, t.text_faint));

    // RES-14: redirect history (every hop's status + Location).
    let redirects_block: Option<AnyElement> = if data.redirects.is_empty() {
        None
    } else {
        let mut rows = col().w_full();
        for (idx, hop) in data.redirects.iter().enumerate() {
            let status_text = if hop.status_text.trim().is_empty() {
                hop.status.to_string()
            } else {
                format!("{} {}", hop.status, hop.status_text.trim())
            };
            let mut entry = col().gap(px(2.)).min_w(px(0.));
            entry = entry.child(
                row()
                    .gap(px(8.))
                    .items_center()
                    .child(mono(
                        format!("#{}", idx + 1),
                        10.5,
                        t.text_faint,
                        FontWeight::SEMIBOLD,
                    ))
                    .child(pill(&t, status_tone(hop.status), None, status_text))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(
                                mono(
                                    format!("Location: {}", hop.location),
                                    11.,
                                    t.syn_str,
                                    FontWeight::NORMAL,
                                )
                                .text_ellipsis(),
                            ),
                    )
                    .child(mono(
                        format!("{} ms", hop.elapsed_ms),
                        10.5,
                        t.text_faint,
                        FontWeight::NORMAL,
                    )),
            );
            if hop.target_url != hop.location {
                entry = entry.child(
                    row().pl(px(26.)).min_w(px(0.)).child(
                        div().flex_1().min_w(px(0.)).overflow_hidden().child(
                            mono(
                                format!("→ {}", hop.target_url),
                                10.5,
                                t.text_faint,
                                FontWeight::NORMAL,
                            )
                            .text_ellipsis(),
                        ),
                    ),
                );
            }
            rows = rows.child(
                div()
                    .px(px(12.))
                    .py(px(6.))
                    .border_t_1()
                    .border_color(t.line)
                    .child(entry),
            );
        }
        Some(
            col()
                .flex_none()
                .w_full()
                .border_b_1()
                .border_color(t.line)
                .child(
                    row()
                        .px(px(12.))
                        .py(px(6.))
                        .gap(px(6.))
                        .child(icon(Ic::Refresh, t.warn_text, 11.))
                        .child(semibold(
                            format!("重定向历史（{} 跳）", data.redirects.len()),
                            11.,
                            t.text_2,
                        ))
                        .child(div().flex_1())
                        .child(normal("按请求顺序列出 3xx 状态码与 Location", 10., t.text_faint)),
                )
                .child(
                    div()
                        .id("response-redirects-scroll")
                        .max_h(px(148.))
                        .overflow_y_scroll()
                        .child(rows),
                )
                .into_any_element(),
        )
    };

    // RES-13: segmented DNS / TCP / TLS / wait / download timeline.
    let timeline_block: Option<AnyElement> = data
        .timeline
        .as_ref()
        .map(|timeline| network_timeline_card(&t, timeline));

    let content: AnyElement = if app.response_headers_raw {
        let mut body = col().px(px(12.)).py(px(10.)).w_full();
        for (idx, line) in raw_text.lines().enumerate() {
            body = body.child(
                row()
                    .flex_none()
                    .gap(px(12.))
                    .child(mono(
                        format!("{:>2}", idx + 1),
                        10.5,
                        t.text_faint,
                        FontWeight::MEDIUM,
                    ))
                    .child(mono(line.to_string(), 11.5, t.code_fg, FontWeight::NORMAL)),
            );
        }
        div()
            .id("response-headers-raw-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .child(body)
            .into_any_element()
    } else {
        let mut list = col().py(px(6.));
        if headers.is_empty() {
            list = list.child(
                row()
                    .h(px(34.))
                    .pl(px(14.))
                    .child(normal("（无响应头）", 12., t.text_faint)),
            );
        }
        for (name, value) in headers {
            list = list.child(
                row()
                    .px(px(12.))
                    .py(px(6.))
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(div().w(px(210.)).flex_none().child(mono(
                        name.clone(),
                        11.5,
                        t.syn_key,
                        FontWeight::MEDIUM,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(
                                mono(value.clone(), 11.5, t.code_fg, FontWeight::NORMAL)
                                    .text_ellipsis(),
                            ),
                    ),
            );
        }
        div()
            .id("response-headers-scroll")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .child(list)
            .into_any_element()
    };
    let mut panel = div()
        .id("response-headers")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(toolbar)
        .child(meta);
    if let Some(timeline) = timeline_block {
        panel = panel.child(timeline);
    }
    if let Some(redirects) = redirects_block {
        panel = panel.child(redirects);
    }
    panel.child(content).into_any_element()
}

/// RES-13: horizontal segmented timing bar for DNS / TCP / TLS / wait / download.
fn network_timeline_card(t: &Tokens, timeline: &apilogue_http::NetworkTimeline) -> AnyElement {
    let t = *t;
    let phases: Vec<(&'static str, Option<u64>, Rgba, &'static str)> = vec![
        ("DNS 解析", timeline.dns_ms, t.syn_key, "dns"),
        ("TCP 连接", timeline.tcp_ms, t.accent, "tcp"),
        ("TLS 握手", timeline.tls_ms, t.syn_str, "tls"),
        ("等待响应", Some(timeline.wait_ms), t.warn, "wait"),
        ("下载响应", Some(timeline.download_ms), t.syn_num, "download"),
    ];
    let total = timeline
        .ttfb_ms
        .saturating_add(timeline.download_ms)
        .max(1);
    let bar_width = 420.0_f32;
    // Local connections often take <1 ms per phase; use a floor weight so the
    // bar still shows every measured segment. Unmeasured phases (e.g. TLS on
    // plain HTTP) are omitted from the bar and legend shows a dash.
    let weight_total: f32 = phases
        .iter()
        .filter_map(|(_, ms, _, _)| ms.map(|v| v.max(1) as f32))
        .sum::<f32>()
        .max(1.0);
    let measured: Vec<_> = phases.iter().filter(|(_, ms, _, _)| ms.is_some()).collect();
    let mut bar = row()
        .w(px(bar_width))
        .h(px(8.))
        .rounded(px(4.))
        .overflow_hidden()
        .bg(t.panel_2);
    for (idx, (_, ms, color, _)) in measured.iter().enumerate() {
        let weight = ms.unwrap_or(0).max(1) as f32;
        let width = (bar_width * weight / weight_total).max(1.0);
        if idx + 1 == measured.len() {
            bar = bar.child(div().flex_1().h_full().bg(*color));
        } else {
            bar = bar.child(div().w(px(width)).h_full().bg(*color));
        }
    }
    let mut legend = row().flex_wrap().gap(px(10.)).w_full();
    for (label, ms, color, id) in &phases {
        let (value, pct) = match ms {
            Some(ms) => (
                format!("{label} {ms} ms"),
                format!("{:.0}%", (*ms as f64 / total as f64) * 100.0),
            ),
            None => (format!("{label} —"), "未探测".to_string()),
        };
        legend = legend.child(
            row()
                .id(format!("timeline-phase-{id}"))
                .gap(px(5.))
                .items_center()
                .child(div().w(px(7.)).h(px(7.)).rounded(px(2.)).bg(*color))
                .child(mono(value, 10.5, t.text_2, FontWeight::MEDIUM))
                .child(normal(pct, 10., t.text_faint)),
        );
    }
    let mut card = col()
        .flex_none()
        .w_full()
        .px(px(12.))
        .py(px(8.))
        .gap(px(6.))
        .border_b_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(6.))
                .items_center()
                .child(icon(Ic::Clock, t.accent_text, 11.))
                .child(semibold("网络时间线", 11., t.text_2))
                .child(normal("DNS / TCP / TLS / TTFB / 下载", 10., t.text_faint))
                .child(div().flex_1())
                .child(mono(
                    format!(
                        "总 {} ms · 首字节 {} ms · 下载 {} ms",
                        timeline.total_ms, timeline.ttfb_ms, timeline.download_ms
                    ),
                    10.5,
                    t.text_faint,
                    FontWeight::NORMAL,
                )),
        )
        .child(bar)
        .child(legend);
    if let Some(note) = timeline.note.as_deref().filter(|n| !n.trim().is_empty()) {
        card = card.child(
            row()
                .gap(px(6.))
                .items_center()
                .child(icon(Ic::Alert, t.warn_text, 11.))
                .child(normal(note.to_string(), 10., t.warn_text)),
        );
    }
    card.into_any_element()
}

fn preview_note(t: &Tokens, text: &str) -> AnyElement {
    row()
        .flex_none()
        .items_start()
        .gap(px(6.))
        .px(px(10.))
        .py(px(7.))
        .rounded(px(8.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Shield, t.accent_text, 12.))
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(text.to_string(), 10.5, t.text_muted)),
        )
        .into_any_element()
}

fn preview_panel(
    app: &ApilogueApp,
    t: &Tokens,
    data: &HttpResponseData,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let content_type = data
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.to_ascii_lowercase())
        .unwrap_or_default();

    if content_type.starts_with("text/html") || content_type.starts_with("application/xhtml") {
        let text = html_preview_text(&data.body_text);
        if text.trim().is_empty() {
            return code_placeholder(&t, "HTML 内容为空，或仅包含 script / style / 注释");
        }
        let preview: String = text.chars().take(40_000).collect();
        let mut body = col().w_full().gap(px(6.));
        for line in preview.lines() {
            body = body.child(
                div()
                    .w_full()
                    .min_w(px(0.))
                    .child(paragraph(line.to_string(), 12.5, t.code_fg)),
            );
        }
        return col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .gap(px(8.))
            .child(preview_note(
                &t,
                "HTML 安全预览：仅提取文本排版，已跳过 script / style，不执行脚本、不加载外部资源",
            ))
            .child(
                div()
                    .id("response-preview-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .rounded(px(10.))
                    .bg(t.code_bg)
                    .border_1()
                    .border_color(t.line)
                    .overflow_y_scroll()
                    .child(div().p(px(14.)).child(body)),
            )
            .into_any_element();
    }

    if content_type.starts_with("image/") && !content_type.contains("svg") {
        let supported = content_type.starts_with("image/png")
            || content_type.starts_with("image/jpeg")
            || content_type.starts_with("image/jpg")
            || content_type.starts_with("image/gif")
            || content_type.starts_with("image/webp");
        if !supported {
            return code_placeholder(
                &t,
                "该图片格式暂不支持内嵌预览，请切换到 Raw 查看字节或保存响应体",
            );
        }
        let Some(path) = &app.response_preview_image else {
            return code_placeholder(&t, "图片响应未能准备预览文件（可能为空响应体）");
        };
        return col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .gap(px(8.))
            .child(preview_note(
                &t,
                &format!(
                    "图片预览 · {} · {} 字节（本地临时副本，仅用于预览）",
                    content_type.split(';').next().unwrap_or(&content_type).trim(),
                    data.body_bytes_len
                ),
            ))
            .child(
                div()
                    .id("response-preview-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .rounded(px(10.))
                    .bg(t.code_bg)
                    .border_1()
                    .border_color(t.line)
                    .overflow_y_scroll()
                    .child(
                        div()
                            .size_full()
                            .p(px(14.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                img(path.clone())
                                    .id("response-preview-img")
                                    .max_w(px(960.))
                                    .max_h(px(460.))
                                    .object_fit(ObjectFit::Contain),
                            ),
                    ),
            )
            .into_any_element();
    }

    if content_type.contains("svg") {
        return code_placeholder(
            &t,
            "SVG 预览暂不支持（出于安全不执行脚本 / 外部引用），请切换到 Raw 查看源码",
        );
    }
    if content_type.contains("pdf") {
        return code_placeholder(&t, "PDF 预览暂不支持，可保存响应体后使用系统阅读器打开");
    }
    if content_type.is_empty()
        || content_type.starts_with("text/")
        || content_type.contains("json")
        || content_type.contains("xml")
    {
        let (lines, note) = body_to_lines(&data.body_text, &t, data.body_bytes_len, true);
        let mut parts: Vec<String> = Vec::new();
        match note {
            Some(existing) => parts.push(existing),
            None => parts.push("预览：文本 / JSON 按 Pretty 展示".to_string()),
        }
        if data.body_truncated {
            parts.push(format!(
                "达到 {} 上限，已截断（防解压炸弹保护）",
                human_size(apilogue_http::MAX_RESPONSE_BYTES)
            ));
        }
        let note = parts.join("；");
        let collapsed = &app.response_collapsed_folds;
        let visible = visible_source_indices(&lines, Some(collapsed));
        let display = display_code_lines(&lines, &visible);
        return code_scroll(
            &t,
            &display.lines,
            Some(note.as_str()),
            &app.response_view,
            None,
            None,
            app.sidebar_width as f32,
            Some(collapsed),
            Some(&display.sources),
            cx,
        );
    }
    code_placeholder(
        &t,
        "该 Content-Type 暂不支持内嵌预览，请切换到 Pretty / Raw 或保存响应体",
    )
}

fn cookies_panel(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    headers: &[(String, String)],
) -> AnyElement {
    let t = *t;
    let cookies: Vec<(String, String)> = headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, v)| match v.split_once(';') {
            Some((pair, attrs)) => (pair.trim().to_string(), attrs.trim().to_string()),
            None => (v.trim().to_string(), String::new()),
        })
        .collect();
    let cookie_count = cookies.len();
    let jar_count = app.cookies.len();

    let mut list = col().py(px(6.));
    if cookies.is_empty() {
        list = list.child(
            row()
                .h(px(34.))
                .pl(px(14.))
                .child(normal("无 Cookie（响应未包含 Set-Cookie）", 12., t.text_faint)),
        );
    }
    for (pair, attrs) in cookies {
        let (name, value) = pair.split_once('=').unwrap_or((pair.as_str(), ""));
        list = list.child(
            row()
                .px(px(12.))
                .py(px(7.))
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(mono(name.to_string(), 11.5, t.syn_key, FontWeight::SEMIBOLD))
                .child(mono("=", 11.5, t.code_fg, FontWeight::NORMAL))
                .child(
                    div()
                        .min_w(px(0.))
                        .flex_none()
                        .child(mono(value.to_string(), 11.5, t.code_fg, FontWeight::NORMAL)),
                )
                .child(div().flex_1())
                .child(normal(attrs, 10.5, t.text_faint)),
        );
    }
    let manage_label = format!("Cookie 管理器（{jar_count}）");
    let header = row()
        .flex_none()
        .h(px(38.))
        .px(px(12.))
        .gap(px(8.))
        .bg(t.bg_2)
        .border_b_1()
        .border_color(t.line)
        .child(icon(Ic::Cookie, t.accent_text, 13.))
        .child(semibold("响应 Set-Cookie", 11.5, t.text_2))
        .child(tag(
            &t,
            t.accent_text,
            t.accent_soft,
            format!("{cookie_count} 个"),
        ))
        .child(div().flex_1())
        .child(
            button(
                &t,
                BtnKind::Secondary,
                Some(Ic::Cookie),
                &manage_label,
                28.,
                true,
            )
            .id("cookie-manager-open")
            .on_click(cx.listener(|this, _, window, cx| this.open_cookies(window, cx))),
        );
    div()
        .id("response-cookies")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .flex()
        .flex_col()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(header)
        .child(
            div()
                .id("response-cookies-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .child(list),
        )
        .into_any_element()
}

fn info_chip(t: &Tokens, label: String) -> AnyElement {
    row()
        .flex_none()
        .h(px(24.))
        .px(px(8.))
        .rounded(px(6.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(normal(label, 11.5, t.text_2))
        .into_any_element()
}

#[derive(Clone)]
struct CodeTok {
    text: String,
    color: Rgba,
}

/// Copy metadata for one Pretty JSON line (RES-21).
#[derive(Clone)]
struct JsonLineMeta {
    path: String,
    value: String,
    fragment: String,
}

impl JsonLineMeta {
    fn from_value(path: &str, value: &serde_json::Value) -> Self {
        let fragment = serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".into());
        let value_text = match value {
            serde_json::Value::String(s) => s.clone(),
            _ => fragment.clone(),
        };
        Self {
            path: path.to_string(),
            value: value_text,
            fragment,
        }
    }
}

#[derive(Clone)]
struct CodeLine {
    indent: usize,
    toks: Vec<CodeTok>,
    /// JSONPath / copy metadata when this line comes from Pretty JSON (RES-21).
    json: Option<JsonLineMeta>,
    /// For the opening line of a foldable block: index of the matching closing
    /// line, enabling collapsible Pretty JSON / XML / HTML (RES-02).
    fold_end: Option<usize>,
    /// Stable key identifying this foldable block in `response_collapsed_folds`
    /// (JSONPath for JSON, element path for XML / HTML).
    fold_path: Option<String>,
}

fn json_quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{}\"", s.replace('"', "\\\"")))
}

fn primitive_tok(value: &serde_json::Value, t: &Tokens) -> Option<CodeTok> {
    match value {
        serde_json::Value::Null => Some(CodeTok {
            text: "null".into(),
            color: t.syn_bool,
        }),
        serde_json::Value::Bool(b) => Some(CodeTok {
            text: b.to_string(),
            color: t.syn_bool,
        }),
        serde_json::Value::Number(n) => Some(CodeTok {
            text: n.to_string(),
            color: t.syn_num,
        }),
        serde_json::Value::String(s) => Some(CodeTok {
            text: json_quote(s),
            color: t.syn_str,
        }),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn json_lines(
    value: &serde_json::Value,
    indent: usize,
    key: Option<&str>,
    comma: bool,
    t: &Tokens,
    path: &str,
    out: &mut Vec<CodeLine>,
) {
    match value {
        serde_json::Value::Object(map) if !map.is_empty() => {
            let meta = JsonLineMeta::from_value(path, value);
            let mut toks = Vec::new();
            if let Some(k) = key {
                toks.push(CodeTok {
                    text: json_quote(k),
                    color: t.syn_key,
                });
                toks.push(CodeTok {
                    text: ": ".into(),
                    color: t.syn_punc,
                });
            }
            toks.push(CodeTok {
                text: "{".into(),
                color: t.syn_punc,
            });
            let open_idx = out.len();
            out.push(CodeLine {
                indent,
                toks,
                json: Some(meta.clone()),
                fold_end: None,
                fold_path: Some(path.to_string()),
            });
            let len = map.len();
            for (i, (k, v)) in map.iter().enumerate() {
                let child = json_path_child(path, k);
                json_lines(v, indent + 1, Some(k), i + 1 < len, t, &child, out);
            }
            let mut end = vec![CodeTok {
                text: "}".into(),
                color: t.syn_punc,
            }];
            if comma {
                end.push(CodeTok {
                    text: ",".into(),
                    color: t.syn_punc,
                });
            }
            let close_idx = out.len();
            out.push(CodeLine {
                indent,
                toks: end,
                json: Some(meta),
                fold_end: None,
                fold_path: None,
            });
            out[open_idx].fold_end = Some(close_idx);
        }
        serde_json::Value::Array(arr) if !arr.is_empty() => {
            let meta = JsonLineMeta::from_value(path, value);
            let mut toks = Vec::new();
            if let Some(k) = key {
                toks.push(CodeTok {
                    text: json_quote(k),
                    color: t.syn_key,
                });
                toks.push(CodeTok {
                    text: ": ".into(),
                    color: t.syn_punc,
                });
            }
            toks.push(CodeTok {
                text: "[".into(),
                color: t.syn_punc,
            });
            let open_idx = out.len();
            out.push(CodeLine {
                indent,
                toks,
                json: Some(meta.clone()),
                fold_end: None,
                fold_path: Some(path.to_string()),
            });
            let len = arr.len();
            for (i, v) in arr.iter().enumerate() {
                let child = format!("{path}[{i}]");
                json_lines(v, indent + 1, None, i + 1 < len, t, &child, out);
            }
            let mut end = vec![CodeTok {
                text: "]".into(),
                color: t.syn_punc,
            }];
            if comma {
                end.push(CodeTok {
                    text: ",".into(),
                    color: t.syn_punc,
                });
            }
            let close_idx = out.len();
            out.push(CodeLine {
                indent,
                toks: end,
                json: Some(meta),
                fold_end: None,
                fold_path: None,
            });
            out[open_idx].fold_end = Some(close_idx);
        }
        other => {
            let meta = JsonLineMeta::from_value(path, other);
            let mut toks = Vec::new();
            if let Some(k) = key {
                toks.push(CodeTok {
                    text: json_quote(k),
                    color: t.syn_key,
                });
                toks.push(CodeTok {
                    text: ": ".into(),
                    color: t.syn_punc,
                });
            }
            match other {
                serde_json::Value::Object(_) => toks.push(CodeTok {
                    text: "{}".into(),
                    color: t.syn_punc,
                }),
                serde_json::Value::Array(_) => toks.push(CodeTok {
                    text: "[]".into(),
                    color: t.syn_punc,
                }),
                _ => {
                    if let Some(tok) = primitive_tok(other, t) {
                        toks.push(tok);
                    }
                }
            }
            if comma {
                toks.push(CodeTok {
                    text: ",".into(),
                    color: t.syn_punc,
                });
            }
            out.push(CodeLine {
                indent,
                toks,
                json: Some(meta),
                fold_end: None,
                fold_path: None,
            });
        }
    }
}

fn normalize_xml_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_tag_close(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    let mut quote = 0u8;
    while i < bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn is_html_void(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn push_xml_attr_tokens(rest: &str, t: &Tokens, toks: &mut Vec<CodeTok>) {
    let mut s = rest.trim();
    while !s.is_empty() {
        let name_end = s
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(s.len());
        if name_end == 0 {
            let Some(ch) = s.chars().next() else {
                break;
            };
            toks.push(CodeTok {
                text: ch.to_string(),
                color: t.text_muted,
            });
            s = &s[ch.len_utf8()..];
            continue;
        }
        let name = &s[..name_end];
        toks.push(CodeTok {
            text: " ".to_string(),
            color: t.syn_punc,
        });
        toks.push(CodeTok {
            text: name.to_string(),
            color: t.syn_num,
        });
        s = s[name_end..].trim_start();
        if let Some(after_eq) = s.strip_prefix('=') {
            toks.push(CodeTok {
                text: "=".to_string(),
                color: t.syn_punc,
            });
            s = after_eq.trim_start();
            if let Some(q) = s.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let q_len = q.len_utf8();
                let after_open = &s[q_len..];
                if let Some(end_rel) = after_open.find(q) {
                    let value_end = q_len + end_rel + q_len;
                    toks.push(CodeTok {
                        text: s[..value_end].to_string(),
                        color: t.syn_str,
                    });
                    s = &s[value_end..];
                } else {
                    toks.push(CodeTok {
                        text: s.to_string(),
                        color: t.syn_str,
                    });
                    s = "";
                }
            } else {
                let val_end = s.find(char::is_whitespace).unwrap_or(s.len());
                if val_end == 0 {
                    break;
                }
                toks.push(CodeTok {
                    text: s[..val_end].to_string(),
                    color: t.syn_str,
                });
                s = &s[val_end..];
            }
        }
        s = s.trim_start();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum XmlTagKind {
    Open,
    Close,
    SelfClose,
}

#[derive(Clone)]
enum XmlItem {
    Tag {
        kind: XmlTagKind,
        name: String,
        toks: Vec<CodeTok>,
    },
    Line(Vec<CodeTok>),
}

fn parse_xml_tag(tag: &str, t: &Tokens) -> Option<XmlItem> {
    if !tag.starts_with('<') || !tag.ends_with('>') || tag.len() < 3 {
        return None;
    }
    let mut inner = tag[1..tag.len() - 1].trim();
    if inner.is_empty() {
        return None;
    }
    if let Some(rest) = inner.strip_prefix('/') {
        let name = rest.split_whitespace().next().unwrap_or("");
        if name.is_empty() {
            return None;
        }
        let toks = vec![
            CodeTok {
                text: "<".into(),
                color: t.syn_punc,
            },
            CodeTok {
                text: "/".into(),
                color: t.syn_punc,
            },
            CodeTok {
                text: name.to_string(),
                color: t.syn_key,
            },
            CodeTok {
                text: ">".into(),
                color: t.syn_punc,
            },
        ];
        return Some(XmlItem::Tag {
            kind: XmlTagKind::Close,
            name: name.to_string(),
            toks,
        });
    }
    let mut self_close = false;
    if inner.ends_with('/') {
        self_close = true;
        inner = inner[..inner.len() - 1].trim_end();
    }
    let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
    let name = &inner[..name_end];
    if name.is_empty() {
        return None;
    }
    let rest = &inner[name_end..];
    let mut toks = vec![
        CodeTok {
            text: "<".into(),
            color: t.syn_punc,
        },
        CodeTok {
            text: name.to_string(),
            color: t.syn_key,
        },
    ];
    push_xml_attr_tokens(rest, t, &mut toks);
    toks.push(CodeTok {
        text: if self_close { "/>" } else { ">" }.into(),
        color: t.syn_punc,
    });
    Some(XmlItem::Tag {
        kind: if self_close {
            XmlTagKind::SelfClose
        } else {
            XmlTagKind::Open
        },
        name: name.to_string(),
        toks,
    })
}

fn parse_xml_pi(raw: &str, t: &Tokens) -> Vec<CodeTok> {
    let inner = raw
        .strip_prefix("<?")
        .and_then(|s| s.strip_suffix("?>"))
        .unwrap_or("")
        .trim();
    let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
    let name = &inner[..name_end];
    let rest = &inner[name_end..];
    let mut toks = vec![CodeTok {
        text: "<?".into(),
        color: t.syn_punc,
    }];
    if !name.is_empty() {
        toks.push(CodeTok {
            text: name.to_string(),
            color: t.syn_key,
        });
    }
    push_xml_attr_tokens(rest, t, &mut toks);
    toks.push(CodeTok {
        text: "?>".into(),
        color: t.syn_punc,
    });
    toks
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let hay = haystack.as_bytes();
    let ndl = needle.as_bytes();
    if ndl.is_empty() {
        return Some(0);
    }
    if ndl.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - ndl.len()).find(|&i| {
        hay[i..i + ndl.len()]
            .iter()
            .zip(ndl.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

fn tokenize_xml(input: &str, t: &Tokens) -> Vec<XmlItem> {
    let mut items = Vec::new();
    let len = input.len();
    let mut i = 0usize;
    let mut raw_tag: Option<String> = None;
    while i < len {
        if let Some(tag) = raw_tag.take() {
            let closing = format!("</{tag}");
            let rest = &input[i..];
            if let Some(rel_end) = find_ascii_ci(rest, &closing) {
                let raw = normalize_xml_ws(&rest[..rel_end]);
                if !raw.is_empty() {
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: raw,
                        color: t.code_fg,
                    }]));
                }
                i += rel_end;
            } else {
                let raw = normalize_xml_ws(rest);
                if !raw.is_empty() {
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: raw,
                        color: t.code_fg,
                    }]));
                }
                i = len;
            }
            continue;
        }
        if input.as_bytes()[i] == b'<' {
            let rest = &input[i..];
            if let Some(rel) = rest.strip_prefix("<!--") {
                if let Some(end_rel) = rel.find("-->") {
                    let end = i + 4 + end_rel + 3;
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: normalize_xml_ws(&input[i..end]),
                        color: t.text_muted,
                    }]));
                    i = end;
                } else {
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: normalize_xml_ws(rest),
                        color: t.text_muted,
                    }]));
                    i = len;
                }
                continue;
            }
            if let Some(rel) = rest.strip_prefix("<![CDATA[") {
                if let Some(end_rel) = rel.find("]]>") {
                    let end = i + 9 + end_rel + 3;
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: normalize_xml_ws(&input[i..end]),
                        color: t.syn_str,
                    }]));
                    i = end;
                } else {
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: normalize_xml_ws(rest),
                        color: t.syn_str,
                    }]));
                    i = len;
                }
                continue;
            }
            if rest.starts_with("<?") {
                if let Some(end_rel) = rest[2..].find("?>") {
                    let end = i + 2 + end_rel + 2;
                    items.push(XmlItem::Line(parse_xml_pi(&input[i..end], t)));
                    i = end;
                } else {
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: normalize_xml_ws(rest),
                        color: t.text_muted,
                    }]));
                    i = len;
                }
                continue;
            }
            if rest.starts_with("<!") {
                if let Some(end_idx) = find_tag_close(input, i) {
                    let end = end_idx + 1;
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: normalize_xml_ws(&input[i..end]),
                        color: t.text_muted,
                    }]));
                    i = end;
                } else {
                    items.push(XmlItem::Line(vec![CodeTok {
                        text: normalize_xml_ws(rest),
                        color: t.text_muted,
                    }]));
                    i = len;
                }
                continue;
            }
            if let Some(end_idx) = find_tag_close(input, i) {
                if let Some(tag) = parse_xml_tag(&input[i..=end_idx], t) {
                    if let XmlItem::Tag {
                        kind: XmlTagKind::Open,
                        name,
                        ..
                    } = &tag
                    {
                        let lower = name.to_ascii_lowercase();
                        if lower == "script" || lower == "style" {
                            raw_tag = Some(lower);
                        }
                    }
                    items.push(tag);
                    i = end_idx + 1;
                    continue;
                }
            }
            let next_lt = input[i + 1..]
                .find('<')
                .map(|p| i + 1 + p)
                .unwrap_or(len);
            let raw = normalize_xml_ws(&input[i..next_lt]);
            if !raw.is_empty() {
                items.push(XmlItem::Line(vec![CodeTok {
                    text: raw,
                    color: t.code_fg,
                }]));
            }
            i = next_lt;
        } else {
            let next_lt = input[i..].find('<').map(|p| i + p).unwrap_or(len);
            let raw = normalize_xml_ws(&input[i..next_lt]);
            if !raw.is_empty() {
                items.push(XmlItem::Line(vec![CodeTok {
                    text: raw,
                    color: t.code_fg,
                }]));
            }
            i = next_lt;
        }
    }
    items
}

/// Auto-format and syntax-highlight XML / HTML text into code lines with
/// foldable element ranges (RES-02). Returns `None` when the input does not
/// contain any markup tags (caller falls back to raw text lines).
fn format_xml_lines(input: &str, t: &Tokens) -> Option<Vec<CodeLine>> {
    let items = tokenize_xml(input, t);
    if !items
        .iter()
        .any(|item| matches!(item, XmlItem::Tag { .. }))
    {
        return None;
    }
    let head: String = input.chars().take(2048).collect::<String>().to_ascii_lowercase();
    let html_mode = head.contains("<!doctype html") || head.contains("<html");

    struct Frame {
        name: String,
        open_idx: usize,
        indent: usize,
    }
    let mut frames: Vec<Frame> = Vec::new();
    let mut out: Vec<CodeLine> = Vec::new();
    for item in items {
        match item {
            XmlItem::Tag {
                kind: XmlTagKind::Open,
                name,
                toks,
            } => {
                let indent = frames.len();
                let is_void = html_mode && is_html_void(&name);
                let open_idx = out.len();
                let fold_path = if is_void {
                    None
                } else {
                    Some(format!("/{name}[{open_idx}]"))
                };
                out.push(CodeLine {
                    indent,
                    toks,
                    json: None,
                    fold_end: None,
                    fold_path,
                });
                if !is_void {
                    frames.push(Frame {
                        name,
                        open_idx,
                        indent,
                    });
                }
            }
            XmlItem::Tag {
                kind: XmlTagKind::SelfClose,
                name: _,
                toks,
            } => {
                out.push(CodeLine {
                    indent: frames.len(),
                    toks,
                    json: None,
                    fold_end: None,
                    fold_path: None,
                });
            }
            XmlItem::Tag {
                kind: XmlTagKind::Close,
                name,
                toks,
            } => {
                let matching = frames
                    .iter()
                    .rposition(|frame| frame.name.eq_ignore_ascii_case(&name));
                let (indent, open_idx) = match matching {
                    Some(pos) => {
                        let frame = frames.remove(pos);
                        frames.truncate(pos);
                        (frame.indent, Some(frame.open_idx))
                    }
                    None => (frames.len().saturating_sub(1), None),
                };
                let close_idx = out.len();
                out.push(CodeLine {
                    indent,
                    toks,
                    json: None,
                    fold_end: None,
                    fold_path: None,
                });
                if let Some(open_idx) = open_idx {
                    if close_idx > open_idx + 1 {
                        out[open_idx].fold_end = Some(close_idx);
                    }
                }
            }
            XmlItem::Line(toks) => {
                out.push(CodeLine {
                    indent: frames.len(),
                    toks,
                    json: None,
                    fold_end: None,
                    fold_path: None,
                });
            }
        }
    }
    Some(out)
}

fn build_body_lines(
    body: &str,
    t: &Tokens,
    original_len: usize,
    pretty: bool,
) -> (Vec<CodeLine>, Option<String>) {
    let mut note: Option<String> = None;
    let mut text = body.to_string();
    if text.len() > MAX_BODY_CHARS {
        let mut end = MAX_BODY_CHARS;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        note = Some(format!(
            "响应体较大，仅显示前 {}（原始 {}）",
            human_size(MAX_BODY_CHARS),
            human_size(original_len)
        ));
    }

    let mut lines: Vec<CodeLine> = if text.trim().is_empty() {
        Vec::new()
    } else if pretty {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            let mut ls = Vec::new();
            json_lines(&value, 0, None, false, t, "$", &mut ls);
            ls
        } else if text.trim_start().starts_with('<') {
            format_xml_lines(&text, t).unwrap_or_else(|| raw_lines(&text, t))
        } else {
            raw_lines(&text, t)
        }
    } else {
        raw_lines(&text, t)
    };

    if lines.len() > MAX_TOTAL_LINES {
        lines.truncate(MAX_TOTAL_LINES);
        note = Some(match note {
            Some(existing) => format!("{existing}；仅索引前 {MAX_TOTAL_LINES} 行"),
            None => format!("仅索引前 {MAX_TOTAL_LINES} 行"),
        });
    }
    (lines, note)
}

/// Full (bounded) response lines used by the paged Body viewer and response
/// search (RES-11 / RES-19).
fn build_body_lines_full(
    body: &str,
    t: &Tokens,
    original_len: usize,
    pretty: bool,
) -> (Vec<CodeLine>, Option<String>) {
    build_body_lines(body, t, original_len, pretty)
}

/// Legacy helper for non-paginated views (Preview text / sample / Hex):
/// renders only the first page of lines and appends a truncation note.
fn body_to_lines(
    body: &str,
    t: &Tokens,
    original_len: usize,
    pretty: bool,
) -> (Vec<CodeLine>, Option<String>) {
    let (mut lines, mut note) = build_body_lines(body, t, original_len, pretty);
    if lines.len() > RESPONSE_PAGE_SIZE {
        lines.truncate(RESPONSE_PAGE_SIZE);
        note = Some(match note {
            Some(existing) => format!("{existing}；仅显示前 {RESPONSE_PAGE_SIZE} 行"),
            None => format!("仅显示前 {RESPONSE_PAGE_SIZE} 行"),
        });
    }
    (lines, note)
}

/// Clamp `page` and compute `(current_page, page_count, start, end)` over the
/// visible rows of the paged response Body viewer (RES-11).
fn page_window(total_rows: usize, page: usize) -> (usize, usize, usize, usize) {
    let page_count = total_rows.div_ceil(RESPONSE_PAGE_SIZE).max(1);
    let current = page.min(page_count - 1);
    let start = (current * RESPONSE_PAGE_SIZE).min(total_rows);
    let end = (start + RESPONSE_PAGE_SIZE).min(total_rows);
    (current, page_count, start, end)
}

/// Lines hidden by the active JSON object / array folds. The opening and
/// matching closing bracket lines stay visible; only lines strictly between
/// them are hidden (RES-02).
fn fold_hidden_lines(lines: &[CodeLine], collapsed: &BTreeSet<String>) -> Vec<bool> {
    let mut hidden = vec![false; lines.len()];
    if collapsed.is_empty() {
        return hidden;
    }
    for (idx, line) in lines.iter().enumerate() {
        let Some(end) = line.fold_end else {
            continue;
        };
        let Some(path) = line.fold_path.as_deref() else {
            continue;
        };
        if !collapsed.contains(path) {
            continue;
        }
        let stop = end.min(lines.len());
        for flag in hidden.iter_mut().take(stop).skip(idx + 1) {
            *flag = true;
        }
    }
    hidden
}

fn code_line_text(line: &CodeLine) -> String {
    let mut out = String::new();
    for tok in &line.toks {
        out.push_str(&tok.text);
    }
    out
}

fn raw_lines(text: &str, t: &Tokens) -> Vec<CodeLine> {
    text.lines()
        .map(|line| CodeLine {
            indent: 0,
            toks: vec![CodeTok {
                text: line.replace('\t', "    ").chars().take(800).collect(),
                color: t.code_fg,
            }],
            json: None,
            fold_end: None,
            fold_path: None,
        })
        .collect()
}

struct VisualCodeLine {
    line_no: Option<usize>,
    /// Source `CodeLine` index this visual line belongs to.
    source_line: usize,
    /// Byte range of the source line covered by this visual line.
    byte_start: usize,
    byte_end: usize,
    continuation: bool,
    line: CodeLine,
}

fn push_pending_tok(toks: &mut Vec<CodeTok>, text: &mut String, color: Option<Rgba>) {
    if let Some(color) = color {
        if !text.is_empty() {
            toks.push(CodeTok {
                text: std::mem::take(text),
                color,
            });
        }
    }
}

/// Soft-wrap code lines to `max_cols` display columns (ASCII = 1, CJK = 2),
/// preserving token colors and indentation width (RES-17).
fn wrap_code_lines(
    lines: &[CodeLine],
    max_cols: usize,
    indent_width: usize,
) -> Vec<VisualCodeLine> {
    let max_cols = max_cols.max(16);
    let mut out = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let cont_indent = line.indent + 1;
        let mut cur_indent = line.indent;
        let mut cur_cols = (cur_indent * indent_width).min(max_cols.saturating_sub(8));
        let mut cur_toks: Vec<CodeTok> = Vec::new();
        let mut pending_text = String::new();
        let mut pending_color: Option<Rgba> = None;
        let mut visual: Vec<(CodeLine, bool, usize, usize)> = Vec::new();
        let mut src_pos = 0usize;
        let mut visual_start = 0usize;
        for tok in &line.toks {
            for ch in tok.text.chars() {
                let w = if ch.is_ascii() { 1 } else { 2 };
                if cur_cols + w > max_cols && cur_cols > 0 {
                    push_pending_tok(&mut cur_toks, &mut pending_text, pending_color);
                    pending_color = None;
                    if !cur_toks.is_empty() {
                        let continuation = !visual.is_empty();
                        visual.push((
                            CodeLine {
                                indent: cur_indent,
                                toks: std::mem::take(&mut cur_toks),
                                json: None,
                                fold_end: None,
                                fold_path: None,
                            },
                            continuation,
                            visual_start,
                            src_pos,
                        ));
                        cur_indent = cont_indent;
                        cur_cols = (cur_indent * indent_width).min(max_cols.saturating_sub(8));
                        visual_start = src_pos;
                    }
                }
                if pending_color != Some(tok.color) {
                    push_pending_tok(&mut cur_toks, &mut pending_text, pending_color);
                    pending_color = Some(tok.color);
                }
                pending_text.push(ch);
                cur_cols += w;
                src_pos += ch.len_utf8();
            }
        }
        push_pending_tok(&mut cur_toks, &mut pending_text, pending_color);
        if !cur_toks.is_empty() || visual.is_empty() {
            let continuation = !visual.is_empty();
            visual.push((
                CodeLine {
                    indent: cur_indent,
                    toks: cur_toks,
                    json: None,
                    fold_end: None,
                    fold_path: None,
                },
                continuation,
                visual_start,
                src_pos,
            ));
        }
        for (j, (code_line, continuation, byte_start, byte_end)) in
            visual.into_iter().enumerate()
        {
            out.push(VisualCodeLine {
                line_no: if j == 0 { Some(idx + 1) } else { None },
                source_line: idx,
                byte_start,
                byte_end,
                continuation,
                line: code_line,
            });
        }
    }
    out
}

/// Display columns available for response code soft wrapping (RES-17 / COL-11).
fn wrap_columns(view: &ResponseViewData, sidebar_width: f32) -> usize {
    let font_size = view.font_size.clamp(10, 18) as f32;
    let char_w = (font_size * 0.62).max(6.0);
    // Effective logical window at the active UI zoom (UX-10): subtract the
    // sidebar width, response padding (40), code gutter and inner breathing
    // room (28). Horizontal layout also takes away the request pane and the
    // split divider (8). All figures are in design pixels.
    let window_w = crate::scale::logical_viewport_width();
    let avail = if view.layout == ResponseLayout::Horizontal {
        (
            window_w
                - sidebar_width
                - 8.0
                - view.horizontal_split as f32
                - 40.0
                - CODE_GUTTER_WIDTH
                - 28.0
        )
        .max(260.0)
    } else {
        (window_w - sidebar_width - 40.0 - CODE_GUTTER_WIDTH - 28.0).max(420.0)
    };
    ((avail / char_w).floor() as usize).max(24)
}

fn visual_lines_for(
    lines: &[CodeLine],
    view: &ResponseViewData,
    sidebar_width: f32,
) -> Vec<VisualCodeLine> {
    let indent_width = if view.indent_width >= 4 { 4 } else { 2 };
    if view.wrap_lines {
        wrap_code_lines(lines, wrap_columns(view, sidebar_width), indent_width as usize)
    } else {
        lines
            .iter()
            .enumerate()
            .map(|(idx, line)| VisualCodeLine {
                line_no: Some(idx + 1),
                source_line: idx,
                byte_start: 0,
                byte_end: line.toks.iter().map(|tok| tok.text.len()).sum(),
                continuation: false,
                line: line.clone(),
            })
            .collect()
    }
}

/// Source `CodeLine`s used by response search (Body Pretty / Raw views only).
fn response_search_lines(app: &ApilogueApp) -> Option<Vec<CodeLine>> {
    let ResponseState::Success(data) = &app.response else {
        return None;
    };
    let pretty = match app.body_mode {
        BodyMode::Pretty => true,
        BodyMode::Raw => false,
        _ => return None,
    };
    let t = app.t();
    let (lines, _) = build_body_lines_full(&data.body_text, &t, data.body_bytes_len, pretty);
    Some(lines)
}

/// Plain text of each searchable response line (RES-19).
pub(crate) fn response_search_line_texts(app: &ApilogueApp) -> Option<Vec<String>> {
    response_search_lines(app).map(|lines| lines.iter().map(code_line_text).collect())
}

fn collect_fold_paths(lines: &[CodeLine]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.fold_end.is_some())
        .filter_map(|line| line.fold_path.clone())
        .collect()
}

/// All foldable JSONPath / XML element keys in the current Pretty response
/// (used by the toolbar's collapse-all / expand-all actions).
pub(crate) fn response_fold_paths(app: &ApilogueApp) -> Vec<String> {
    response_search_lines(app)
        .map(|lines| collect_fold_paths(&lines))
        .unwrap_or_default()
}

/// Scroll the response body view so the visual row containing
/// `(source_line, byte_offset)` sits at the top of the viewport (RES-19).
pub(crate) fn scroll_response_to_match(app: &ApilogueApp, source_line: usize, byte_offset: usize) {
    let page_start = app.response_page.saturating_mul(RESPONSE_PAGE_SIZE);
    let target = if app.response_view.wrap_lines {
        response_search_lines(app)
            .map(|lines| {
                let start = page_start.min(lines.len());
                let end = (start + RESPONSE_PAGE_SIZE).min(lines.len());
                let page_slice = &lines[start..end];
                let visual =
                    visual_lines_for(page_slice, &app.response_view, app.sidebar_width as f32);
                let rel = source_line.saturating_sub(start);
                visual
                    .iter()
                    .position(|v| {
                        v.source_line == rel
                            && v.byte_start <= byte_offset
                            && byte_offset < v.byte_end
                    })
                    .or_else(|| {
                        visual
                            .iter()
                            .position(|v| v.source_line == rel && v.line_no.is_some())
                    })
                    .unwrap_or(rel)
            })
            .unwrap_or_else(|| source_line.saturating_sub(page_start))
    } else {
        source_line.saturating_sub(page_start)
    };
    app.response_scroll_handle.scroll_to_top_of_item(target);
}

/// Source indices of lines that are visible after applying the active folds.
fn visible_source_indices(
    lines: &[CodeLine],
    collapsed: Option<&BTreeSet<String>>,
) -> Vec<usize> {
    let hidden = collapsed
        .map(|set| fold_hidden_lines(lines, set))
        .unwrap_or_else(|| vec![false; lines.len()]);
    (0..lines.len())
        .filter(|idx| !hidden.get(*idx).copied().unwrap_or(false))
        .collect()
}

struct DisplayCodeLines {
    lines: Vec<CodeLine>,
    sources: Vec<usize>,
}

/// Materialize a subset (a page, or all visible lines in Preview) of source
/// lines while keeping their original absolute source indices for line
/// numbers, search marks and fold metadata (RES-11 / RES-02).
fn display_code_lines(lines: &[CodeLine], sources: &[usize]) -> DisplayCodeLines {
    let mut out = Vec::with_capacity(sources.len());
    let mut map = Vec::with_capacity(sources.len());
    for &source in sources {
        if let Some(line) = lines.get(source) {
            out.push(line.clone());
            map.push(source);
        }
    }
    DisplayCodeLines {
        lines: out,
        sources: map,
    }
}

fn code_scroll(
    t: &Tokens,
    lines: &[CodeLine],
    note: Option<&str>,
    view: &ResponseViewData,
    marks: Option<&[Vec<(usize, usize, bool)>]>,
    scroll: Option<&ScrollHandle>,
    sidebar_width: f32,
    collapsed: Option<&BTreeSet<String>>,
    sources: Option<&[usize]>,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    // Response-specific mono font override (RES-17): elements capture their
    // font when built, so temporarily switch the thread-local mono font.
    let previous_font = crate::fonts::active_mono_font();
    let response_font = if view.font_family == "default" {
        previous_font
    } else {
        crate::fonts::MonoFont::from_id(&view.font_family)
    };
    if response_font != previous_font {
        crate::fonts::set_mono_font(response_font);
    }
    let font_size = view.font_size.clamp(10, 18) as f32;
    let indent_width = if view.indent_width >= 4 { 4 } else { 2 };
    let indent_px = indent_width as f32 * 7.5;
    let line_height_percent = view.line_height_percent.clamp(120, 260) as f32;
    let line_h = (font_size * line_height_percent / 100.0).max(font_size + 4.0);
    let gutter_font = (font_size - 1.0).max(10.0);
    let mut list = col()
        .id("response-body-scroll")
        .size_full()
        .overflow_y_scroll()
        .py(px(12.));
    if let Some(handle) = scroll {
        list = list.track_scroll(handle);
    }
    if lines.is_empty() {
        list = list.child(
            row()
                .h(px(line_h))
                .pl(px(16.))
                .child(normal("（响应体为空）", 12., t.text_faint)),
        );
    }
    let visual_lines = visual_lines_for(lines, view, sidebar_width);
    for (vis_idx, visual) in visual_lines.iter().enumerate() {
        let display_idx = visual.source_line;
        let abs_idx = sources
            .and_then(|map| map.get(display_idx))
            .copied()
            .unwrap_or(display_idx);
        let line = &visual.line;
        let fold_info = collapsed.and_then(|set| {
            if visual.line_no.is_none() {
                return None;
            }
            let source = lines.get(display_idx)?;
            let end = source.fold_end?;
            let path = source.fold_path.clone()?;
            let folded = set.contains(&path);
            Some((path, folded, end))
        });
        let visible_ranges: Vec<(usize, usize, bool)> = marks
            .and_then(|all| all.get(abs_idx))
            .map(|ranges| {
                ranges
                    .iter()
                    .copied()
                    .filter(|&(s, e, _)| s < e && e > visual.byte_start && s < visual.byte_end)
                    .collect()
            })
            .unwrap_or_default();
        let source_ranges = visible_ranges.as_slice();
        let mut code_row = row().h_full().items_center();
        if line.indent > 0 {
            code_row = code_row.pl(px(indent_px * line.indent as f32));
        }
        let mut pos = visual.byte_start;
        for tok in &line.toks {
            let tok_start = pos;
            let tok_end = pos + tok.text.len();
            pos = tok_end;
            if source_ranges.is_empty() {
                if let Some(trimmed) = tok.text.strip_suffix(' ') {
                    if !trimmed.is_empty() {
                        code_row = code_row.child(mono(
                            trimmed.to_string(),
                            font_size,
                            tok.color,
                            FontWeight::NORMAL,
                        ));
                    }
                    code_row = code_row.child(spacer(4., 0.));
                } else if !tok.text.is_empty() {
                    code_row = code_row.child(mono(
                        tok.text.clone(),
                        font_size,
                        tok.color,
                        FontWeight::NORMAL,
                    ));
                }
                continue;
            }
            // Split the token at search match boundaries and paint matches
            // with an amber background; the current match is solid (RES-19).
            let mut cuts: Vec<usize> = vec![tok_start, tok_end];
            for &(s, e, _) in source_ranges {
                if s > tok_start && s < tok_end {
                    cuts.push(s);
                }
                if e > tok_start && e < tok_end {
                    cuts.push(e);
                }
            }
            cuts.sort_unstable();
            cuts.dedup();
            for pair in cuts.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if a >= b {
                    continue;
                }
                let Some(piece) = tok.text.get((a - tok_start)..(b - tok_start)) else {
                    continue;
                };
                let mark = source_ranges
                    .iter()
                    .find(|&&(s, e, _)| s <= a && b <= e)
                    .map(|&(_, _, current)| current);
                match mark {
                    Some(current) => {
                        let bg = if current { t.warn } else { t.warn_soft };
                        let fg = if current { t.bg } else { tok.color };
                        let trimmed = piece.trim_end_matches(' ');
                        if !trimmed.is_empty() {
                            code_row = code_row.child(
                                div()
                                    .h(px(line_h))
                                    .flex()
                                    .items_center()
                                    .rounded(px(2.))
                                    .bg(bg)
                                    .child(mono(
                                        trimmed.to_string(),
                                        font_size,
                                        fg,
                                        FontWeight::NORMAL,
                                    )),
                            );
                        }
                        let spaces = piece.len() - trimmed.len();
                        if spaces > 0 {
                            code_row = code_row.child(spacer(4.0 * spaces as f32, 0.));
                        }
                    }
                    None => {
                        if let Some(trimmed) = piece.strip_suffix(' ') {
                            if !trimmed.is_empty() {
                                code_row = code_row.child(mono(
                                    trimmed.to_string(),
                                    font_size,
                                    tok.color,
                                    FontWeight::NORMAL,
                                ));
                            }
                            code_row = code_row.child(spacer(4., 0.));
                        } else if !piece.is_empty() {
                            code_row = code_row.child(mono(
                                piece.to_string(),
                                font_size,
                                tok.color,
                                FontWeight::NORMAL,
                            ));
                        }
                    }
                }
            }
        }
        if let Some((_, true, end)) = &fold_info {
            let hidden_count = end.saturating_sub(abs_idx + 1);
            code_row = code_row.child(
                div()
                    .flex_none()
                    .ml(px(8.))
                    .px(px(6.))
                    .h(px((line_h - 6.0).max(16.)))
                    .flex()
                    .items_center()
                    .rounded(px(5.))
                    .bg(t.panel_2)
                    .child(normal(format!("… {hidden_count} 行"), 10., t.text_faint)),
            );
        }
        let gutter_text = if visual.continuation {
            "↪".to_string()
        } else {
            (abs_idx + 1).to_string()
        };
        let mut line_row = row()
            .id(SharedString::from(format!("response-line-{vis_idx}")))
            .h(px(line_h))
            .items_center();
        if let Some(meta) = lines
            .get(visual.source_line)
            .and_then(|source| source.json.as_ref())
        {
            let meta = meta.clone();
            line_row = line_row.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.open_response_field_menu(
                        meta.path.clone(),
                        meta.value.clone(),
                        meta.fragment.clone(),
                        f32::from(event.position.x),
                        f32::from(event.position.y),
                        cx,
                    );
                }),
            );
        }
        let mut gutter = div()
            .relative()
            .flex_none()
            .w(px(CODE_GUTTER_WIDTH))
            .h_full()
            .flex()
            .items_center()
            .justify_end()
            .pr(px(9.))
            .bg(t.code_gutter)
            .border_r_1()
            .border_color(t.line);
        if let Some((path, folded, _)) = fold_info {
            gutter = gutter.child(
                div()
                    .id(SharedString::from(format!("response-fold-{}", abs_idx)))
                    .absolute()
                    .left(px(3.))
                    .top(px(0.))
                    .w(px(16.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_response_fold(&path, cx);
                    }))
                    .child(icon(
                        if folded {
                            Ic::ChevRight
                        } else {
                            Ic::ChevDown
                        },
                        if folded {
                            t.accent_text
                        } else {
                            t.text_faint
                        },
                        11.,
                    )),
            );
        }
        gutter = gutter.child(mono(
            gutter_text,
            gutter_font,
            t.text_faint,
            FontWeight::NORMAL,
        ));
        list = list.child(line_row.child(gutter).child(code_row));
    }
    if let Some(note) = note {
        list = list.child(
            row()
                .h(px(line_h))
                .pl(px(16.))
                .child(txt(note.to_string(), 11., t.warn_text, FontWeight::MEDIUM)),
        );
    }
    if response_font != previous_font {
        crate::fonts::set_mono_font(previous_font);
    }

    div()
        .id("response-body")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .rounded(px(10.))
        .overflow_hidden()
        .child(list)
        .into_any_element()
}

/// Compact result counter shown next to the response search box (RES-19).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchSummary {
    Idle,
    Invalid,
    Count(usize),
}

/// Compute the search summary and per-line highlight ranges (start, end,
/// is_current) for the current response body (RES-19).
fn compute_response_search(
    app: &ApilogueApp,
    query: &str,
) -> (SearchSummary, Vec<Vec<(usize, usize, bool)>>) {
    if query.is_empty() {
        return (SearchSummary::Idle, Vec::new());
    }
    let Some(texts) = response_search_line_texts(app) else {
        return (SearchSummary::Idle, Vec::new());
    };
    match response_search_analysis(
        query,
        &texts,
        app.response_search_case_sensitive,
        app.response_search_regex,
    ) {
        Ok(Some((ranges, total))) => {
            let current_pos = if total == 0 {
                None
            } else {
                locate_response_match(&ranges, app.response_search_current % total)
            };
            let marks = ranges
                .iter()
                .enumerate()
                .map(|(line_idx, line_ranges)| {
                    line_ranges
                        .iter()
                        .enumerate()
                        .map(|(match_idx, &(start, end))| {
                            (start, end, current_pos == Some((line_idx, match_idx)))
                        })
                        .collect()
                })
                .collect();
            (SearchSummary::Count(total), marks)
        }
        Ok(None) => (SearchSummary::Idle, Vec::new()),
        Err(_) => (SearchSummary::Invalid, Vec::new()),
    }
}

fn pager_button(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    label: &'static str,
    target: usize,
    enabled: bool,
) -> AnyElement {
    if enabled {
        div()
            .id(id)
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(t.panel)
            .border_1()
            .border_color(t.line)
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(move |this, _, _, cx| this.set_response_page(target, cx)))
            .child(normal(label, 11., t.text_2))
            .into_any_element()
    } else {
        div()
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .border_1()
            .border_color(t.line)
            .child(normal(label, 11., t.text_faint))
            .into_any_element()
    }
}

/// Pager bar shown under the paged response Body viewer (RES-11).
fn response_pager(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    current_page: usize,
    page_count: usize,
    start: usize,
    end: usize,
    total_rows: usize,
) -> AnyElement {
    let t = *t;
    row()
        .id("res-pager")
        .flex_none()
        .h(px(32.))
        .w_full()
        .px(px(4.))
        .gap(px(8.))
        .items_center()
        .child(icon(Ic::Layers, t.text_faint, 12.))
        .child(normal(
            format!(
                "分页预览 · 第 {}-{} 行 / 共 {} 行（每页 {} 行）",
                start + 1,
                end,
                total_rows,
                RESPONSE_PAGE_SIZE
            ),
            10.5,
            t.text_muted,
        ))
        .child(div().flex_1())
        .child(pager_button(
            &t,
            cx,
            "res-page-prev",
            "上一页",
            current_page.saturating_sub(1),
            current_page > 0,
        ))
        .child(normal(
            format!("{}/{}", current_page + 1, page_count),
            11.,
            t.text_2,
        ))
        .child(pager_button(
            &t,
            cx,
            "res-page-next",
            "下一页",
            (current_page + 1).min(page_count - 1),
            current_page + 1 < page_count,
        ))
        .into_any_element()
}

fn success_panel(
    app: &ApilogueApp,
    t: &Tokens,
    data: &HttpResponseData,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let copied = app.copied;
    let tone = status_tone(data.status);
    let mut status_label = data.status.to_string();
    if !data.status_text.trim().is_empty() {
        status_label.push(' ');
        status_label.push_str(data.status_text.trim());
    }
    let status_icon = match tone {
        Tone::Ok => Ic::Check,
        Tone::Warn => Ic::Alert,
        _ => Ic::Close,
    };

    let mut head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(pill(&t, tone, Some(status_icon), status_label))
        .child(meta(&t, Some(Ic::Zap), format!("{} ms", data.elapsed_ms), true))
        .child(meta(&t, None, human_size(data.body_bytes_len), true))
        .child(meta(&t, None, data.http_version.clone(), true));
    if !data.redirects.is_empty() {
        head = head.child(pill(
            &t,
            Tone::Warn,
            Some(Ic::Refresh),
            format!("{} 跳重定向", data.redirects.len()),
        ));
    }
    if data.is_binary {
        head = head.child(pill(&t, Tone::Neutral, Some(Ic::File), "二进制"));
    }
    if data.body_truncated {
        head = head.child(pill(&t, Tone::Warn, Some(Ic::Alert), "响应体已截断"));
    }
    head = head.child(div().flex_1()).child(response_actions(app, &t, cx));

    let search_query = app.response_search_input.read(cx).value().trim().to_string();
    let (search_summary, search_marks) = compute_response_search(app, &search_query);

    let cookie_count = data
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .count();
    let sub = row()
        .min_h(px(32.))
        .mb(px(8.))
        .gap(px(2.))
        .flex_wrap()
        .child(res_tab_btn(app, &t, cx, ResponseTab::Body, "Body", None))
        .child(res_tab_btn(
            app,
            &t,
            cx,
            ResponseTab::Headers,
            "Headers",
            Some(data.headers.len().to_string()),
        ))
        .child(res_tab_btn(
            app,
            &t,
            cx,
            ResponseTab::Cookies,
            "Cookies",
            Some(cookie_count.to_string()),
        ))
        .child(res_tab_btn(
            app,
            &t,
            cx,
            ResponseTab::Tests,
            "测试",
            tests_badge(app),
        ))
        .child(response_tools(app, &t, cx, search_summary));

    let security_banner: Option<AnyElement> = data.redirect_security_note.as_ref().map(|note| {
        row()
            .flex_none()
            .mb(px(8.))
            .px(px(10.))
            .py(px(7.))
            .gap(px(7.))
            .items_start()
            .rounded(px(8.))
            .bg(t.warn_soft)
            .border_1()
            .border_color(t.warn)
            .child(icon(Ic::Alert, t.warn_text, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(note.clone(), 11., t.warn_text)),
            )
            .into_any_element()
    });

    let raw_headers = format_raw_headers(
        &data.http_version,
        data.status,
        &data.status_text,
        &data.headers,
    );
    let editor: AnyElement = match app.response_tab {
        ResponseTab::Headers => headers_panel(app, &t, cx, &data, &raw_headers),
        ResponseTab::Cookies => cookies_panel(app, &t, cx, &data.headers),
        ResponseTab::Tests => tests_panel(app, &t),
        ResponseTab::Body => {
            if app.body_mode == BodyMode::Preview {
                preview_panel(app, &t, &data, cx)
            } else if app.body_mode == BodyMode::Hex {
                hex_body_panel(
                    &t,
                    &data.body_bytes,
                    &app.response_view,
                    app.sidebar_width as f32,
                    cx,
                )
            } else {
                let pretty = app.body_mode == BodyMode::Pretty;
                let (lines, mut note) =
                    build_body_lines_full(&data.body_text, &t, data.body_bytes_len, pretty);
                let mut extra: Vec<String> = Vec::new();
                if data.is_binary {
                    extra.push("检测到二进制响应，建议切换到 Hex 查看原始字节".to_string());
                }
                if data.body_truncated {
                    extra.push(format!(
                        "达到 {} 上限，已截断（防解压炸弹保护）",
                        human_size(apilogue_http::MAX_RESPONSE_BYTES)
                    ));
                }
                if let Some(enc_note) = &data.encoding_note {
                    extra.push(enc_note.clone());
                }
                if data.decode_error {
                    extra.push(format!(
                        "按 {} 解码存在非法字节，已用替换字符回退；可点击底部解码标签切换字符集或查看 Hex",
                        data.charset
                    ));
                }
                if !extra.is_empty() {
                    note = Some(match note {
                        Some(existing) => format!("{existing}；{}", extra.join("；")),
                        None => extra.join("；"),
                    });
                }
                let folded = if search_query.is_empty() {
                    Some(&app.response_collapsed_folds)
                } else {
                    None
                };
                let visible_sources = visible_source_indices(&lines, folded);
                let (current_page, page_count, page_start, page_end) =
                    page_window(visible_sources.len(), app.response_page);
                let display = display_code_lines(&lines, &visible_sources[page_start..page_end]);
                let code_view = code_scroll(
                    &t,
                    &display.lines,
                    note.as_deref(),
                    &app.response_view,
                    if search_marks.is_empty() {
                        None
                    } else {
                        Some(search_marks.as_slice())
                    },
                    Some(&app.response_scroll_handle),
                    app.sidebar_width as f32,
                    folded,
                    Some(&display.sources),
                    cx,
                );
                if page_count > 1 {
                    col()
                        .flex_1()
                        .min_h(px(0.))
                        .w_full()
                        .child(code_view)
                        .child(response_pager(
                            &t,
                            cx,
                            current_page,
                            page_count,
                            page_start,
                            page_end,
                            visible_sources.len(),
                        ))
                        .into_any_element()
                } else {
                    code_view
                }
            }
        }
    };

    let content_type = data
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone());
    let ct_short = content_type
        .as_deref()
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_string())
        .unwrap_or_else(|| "—".to_string());

    let strip_left = if copied {
        row()
            .gap(px(5.))
            .child(icon(Ic::Check, t.ok, 13.))
            .child(txt("已复制到剪贴板", 11., t.ok_text, FontWeight::SEMIBOLD))
    } else if let Some(notice) = &app.response_field_notice {
        row()
            .gap(px(5.))
            .child(icon(Ic::Check, t.ok, 13.))
            .child(txt(notice.clone(), 11., t.ok_text, FontWeight::SEMIBOLD))
    } else if let Some(path) = &app.response_saved {
        let name = std::path::Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        row()
            .gap(px(5.))
            .child(icon(Ic::Check, t.ok, 13.))
            .child(
                div()
                    .max_w(px(260.))
                    .overflow_hidden()
                    .child(txt(format!("已保存到 {name}"), 11., t.ok_text, FontWeight::SEMIBOLD).truncate()),
            )
    } else if let Some(name) = &app.example_saved {
        row()
            .gap(px(5.))
            .child(icon(Ic::Package, t.ok, 13.))
            .child(
                div()
                    .max_w(px(280.))
                    .overflow_hidden()
                    .child(
                        txt(
                            format!("已保存响应示例「{name}」"),
                            11.,
                            t.ok_text,
                            FontWeight::SEMIBOLD,
                        )
                        .truncate(),
                    ),
            )
    } else if app.snapshot_saved {
        row()
            .gap(px(5.))
            .child(icon(Ic::Camera, t.ok, 13.))
            .child(txt(
                "已保存请求/响应快照",
                11.,
                t.ok_text,
                FontWeight::SEMIBOLD,
            ))
    } else {
        row()
            .gap(px(5.))
            .child(icon(Ic::Shield, t.ok, 13.))
            .child(txt("响应", 11., t.text_faint, FontWeight::SEMIBOLD))
    };

    let mut strip = row()
        .h(px(30.))
        .mt(px(8.))
        .gap(px(8.))
        .child(strip_left);
    if data.body_truncated {
        strip = strip.child(info_chip(
            &t,
            format!(
                "已截断（上限 {}）",
                human_size(apilogue_http::MAX_RESPONSE_BYTES)
            ),
        ));
    }
    if data.is_binary {
        strip = strip.child(info_chip(&t, "二进制响应 · 可切换 Hex".to_string()));
    }
    // RES-18: compressed wire size vs decompressed body size.
    if !data.encodings.is_empty() && data.wire_bytes_len != data.body_bytes_len {
        strip = strip.child(info_chip(
            &t,
            format!(
                "{} · {} → {}",
                data.encodings.join("+").to_ascii_uppercase(),
                human_size(data.wire_bytes_len),
                human_size(data.body_bytes_len)
            ),
        ));
    }
    if data.encoding_note.is_some() {
        strip = strip.child(pill(&t, Tone::Warn, Some(Ic::Alert), "解压失败 · 回退原始字节"));
    }
    // RES-18: clickable decode chip opens the manual charset selector.
    let charset_override = app.response_charset_override.as_deref();
    let charset_label = match charset_override {
        Some(key) => charset_key_label(key).to_string(),
        None => format!("自动 · {}", data.charset),
    };
    let charset_tone = if data.decode_error {
        (t.warn_soft, alpha_hex(0xfbbf24, 0.34), t.warn_text)
    } else if charset_override.is_some() {
        (t.accent_soft, t.accent_line, t.accent_text)
    } else {
        (t.panel, t.line, t.text_2)
    };
    strip = strip.child(
        row()
            .id("res-charset-open")
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .gap(px(4.))
            .rounded(px(6.))
            .bg(charset_tone.0)
            .border_1()
            .border_color(charset_tone.1)
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_charset_menu(cx)))
            .child(txt(
                format!("解码 · {charset_label}"),
                11.5,
                charset_tone.2,
                FontWeight::MEDIUM,
            ))
            .child(icon(Ic::ChevDown, t.text_faint, 10.)),
    );
    if data.decode_error {
        strip = strip.child(pill(
            &t,
            Tone::Warn,
            Some(Ic::Alert),
            "解码含非法字节 · 已回退",
        ));
    }
    if app.test_results.is_empty() {
        strip = strip.child(info_chip(&t, format!("Content-Type: {ct_short}")));
    } else {
        let skipped = app.test_results.iter().filter(|r| r.skipped).count();
        let passed = app
            .test_results
            .iter()
            .filter(|r| r.passed && !r.skipped)
            .count();
        let failed = app.test_results.len().saturating_sub(passed + skipped);
        for result in app.test_results.iter().take(3) {
            strip = strip.child(test_result_chip(
                &t,
                &result.name,
                result.passed,
                result.skipped,
            ));
        }
        if app.test_results.len() > 3 {
            strip = strip.child(normal(
                format!("+{}", app.test_results.len() - 3),
                11.,
                t.text_faint,
            ));
        }
        let mut counts = row()
            .gap(px(10.))
            .child(normal(format!("{passed} 通过"), 11., t.text_faint));
        if skipped > 0 {
            counts = counts.child(normal(format!("{skipped} 跳过"), 11., t.text_muted));
        }
        counts = counts.child(normal(
            format!("{failed} 失败"),
            11.,
            if failed > 0 { t.danger_text } else { t.text_faint },
        ));
        strip = strip.child(counts);
    }
    strip = strip
        .child(div().flex_1())
        .child(normal(format!("{} 个响应头", data.headers.len()), 11., t.text_faint));

    let mut panel = col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(sub);
    if let Some(banner) = security_banner {
        panel = panel.child(banner);
    }
    panel
        .child(editor)
        .child(strip)
        .into_any_element()
}

fn sample_panel(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let head = row()
        .h(px(28.))
        .mb(px(8.))
        .gap(px(9.))
        .child(bold("响应", 13., t.text))
        .child(pill(&t, Tone::Ok, Some(Ic::Check), "201 Created"))
        .child(meta(&t, Some(Ic::Zap), "128 ms", true))
        .child(meta(&t, None, "1.24 KB", true))
        .child(meta(&t, None, "HTTP/1.1", true))
        .child(div().flex_1())
        .child(response_actions(app, &t, cx));

    let sub = row()
        .min_h(px(32.))
        .mb(px(8.))
        .gap(px(2.))
        .flex_wrap()
        .child(res_tab_btn(app, &t, cx, ResponseTab::Body, "Body", None))
        .child(res_tab_btn(app, &t, cx, ResponseTab::Headers, "Headers", Some("8".to_string())))
        .child(res_tab_btn(app, &t, cx, ResponseTab::Cookies, "Cookies", Some("2".to_string())))
        .child(res_tab_btn(app, &t, cx, ResponseTab::Tests, "测试", None))
        .child(res_tab_dyn(&t, "耗时", None, false))
        .child(response_tools(app, &t, cx, SearchSummary::Idle));

    let editor: AnyElement = match app.response_tab {
        ResponseTab::Body => {
            if app.body_mode == BodyMode::Preview {
                code_placeholder(&t, "发送请求后可在此预览 HTML / 图片响应")
            } else if app.body_mode == BodyMode::Hex {
                hex_body_panel(
                    &t,
                    SAMPLE_RESPONSE_RAW.as_bytes(),
                    &app.response_view,
                    app.sidebar_width as f32,
                    cx,
                )
            } else if app.body_mode == BodyMode::Raw {
                let (lines, note) =
                    body_to_lines(SAMPLE_RESPONSE_RAW, &t, SAMPLE_RESPONSE_RAW.len(), false);
                code_scroll(
                    &t,
                    &lines,
                    note.as_deref(),
                    &app.response_view,
                    None,
                    None,
                    app.sidebar_width as f32,
                    None,
                    None,
                    cx,
                )
            } else {
                // response JSON (static design sample)
                let mut code = col().flex_1().min_w(px(0.)).pt(px(12.));
                code = code
                    .child(brace_line(&t, "{"))
                    .child(kv_line(&t, 16., "\"id\"", "\"usr_8f3a2c\"", t.syn_str, true))
                    .child(kv_line(&t, 16., "\"name\"", "\"林知夏\"", t.syn_str, true))
                    .child(kv_line(&t, 16., "\"email\"", "\"zhixia@example.com\"", t.syn_str, true))
                    .child(kv_line(&t, 16., "\"role\"", "\"admin\"", t.syn_str, true))
                    .child(kv_line(&t, 16., "\"status\"", "\"active\"", t.syn_str, true))
                    .child(kv_line(&t, 16., "\"createdAt\"", "\"2026-12-26T08:14:22Z\"", t.syn_str, false))
                    .child(brace_line(&t, "}"));
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .flex()
                    .flex_row()
                    .bg(t.code_bg)
                    .border_1()
                    .border_color(t.line)
                    .rounded(px(10.))
                    .overflow_hidden()
                    .child(gutter(&t, 8))
                    .child(code)
                    .into_any_element()
            }
        }
        ResponseTab::Headers => code_placeholder(&t, "发送请求后在此查看真实响应 Headers"),
        ResponseTab::Cookies => code_placeholder(&t, "发送请求后在此查看响应 Set-Cookie"),
        ResponseTab::Tests => tests_panel(app, &t),
    };

    let mut tests = row()
        .id("test-strip")
        .h(px(30.))
        .mt(px(8.))
        .gap(px(8.))
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.go(View::Main(MainScreen::Runner), cx)
        }))
        .child(
            row()
                .gap(px(5.))
                .child(icon(Ic::Shield, t.ok, 13.))
                .child(txt("测试", 11., t.text_faint, FontWeight::SEMIBOLD)),
        )
        .child(test_chip(&t, "状态码为 201"))
        .child(test_chip(&t, "响应包含 id"))
        .child(test_chip(&t, "响应时间 < 500 ms"))
        .child(
            row()
                .gap(px(10.))
                .child(normal("3 通过", 11., t.text_faint))
                .child(normal("0 失败", 11., t.text_faint))
                .child(normal("14 ms", 11., t.text_faint)),
        );
    if app.copied {
        tests = tests.child(txt("已复制到剪贴板", 11., t.ok_text, FontWeight::SEMIBOLD));
    }

    col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .pt(px(12.))
        .px(px(20.))
        .pb(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(head)
        .child(sub)
        .child(editor)
        .child(tests)
        .into_any_element()
}

fn meta(t: &Tokens, ic: Option<Ic>, label: impl Into<SharedString>, divider: bool) -> AnyElement {
    let label: SharedString = label.into();
    let mut el = row().gap(px(5.)).pl(px(if divider { 8. } else { 0. }));
    if divider {
        el = el
            .border_l_1()
            .border_color(t.line_2)
            .child(div().ml(px(0.)));
    }
    if let Some(ic) = ic {
        el = el.child(icon(ic, t.text_muted, 11.));
    }
    el.child(mono(label, 11.5, t.text_muted, FontWeight::MEDIUM))
        .into_any_element()
}

fn test_chip(t: &Tokens, label: &'static str) -> AnyElement {
    row()
        .h(px(24.))
        .px(px(8.))
        .gap(px(5.))
        .rounded(px(6.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Check, t.ok, 11.))
        .child(normal(label, 11.5, t.text_2))
        .into_any_element()
}

/* ----------------------------- code editor pieces ----------------------------- */

fn gutter(t: &Tokens, lines: usize) -> Div {
    let mut g = col()
        .flex_none()
        .w(px(40.))
        .h_full()
        .pt(px(12.))
        .pr(px(9.))
        .bg(t.code_gutter)
        .border_r_1()
        .border_color(t.line)
        .items_end();
    for i in 1..=lines {
        g = g.child(
            div()
                .h(px(LINE_H))
                .flex()
                .items_center()
                .child(mono(i.to_string(), 11.5, t.text_faint, FontWeight::NORMAL)),
        );
    }
    g
}

fn brace_line(t: &Tokens, brace: &'static str) -> Div {
    row()
        .h(px(LINE_H))
        .child(mono(brace, 12.5, t.syn_punc, FontWeight::NORMAL))
}

fn kv_line(
    t: &Tokens,
    indent: f32,
    key: &'static str,
    value: &'static str,
    value_color: Rgba,
    comma: bool,
) -> Div {
    let mut r = row()
        .h(px(LINE_H))
        .pl(px(indent))
        .child(mono(key, 12.5, t.syn_key, FontWeight::NORMAL))
        .child(mono(":", 12.5, t.syn_punc, FontWeight::NORMAL))
        .child(spacer(4., 0.))
        .child(mono(value, 12.5, value_color, FontWeight::NORMAL));
    if comma {
        r = r.child(mono(",", 12.5, t.syn_punc, FontWeight::NORMAL));
    }
    r
}

/// Modal overlay for pasting a cURL command (REQ-18).
/// Final request preview modal (REQ-21): resolved URL, headers, body and
/// warnings without sending the request or running Pre-request scripts.
pub fn request_preview_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(preview) = &app.request_preview else {
        return div().into_any_element();
    };
    let wrap_mono = |text: String, color: Rgba| -> Div {
        div()
            .child(text)
            .text_size(px(11.5))
            .text_color(color)
            .font_family(mono_family())
            .line_height(relative(1.5))
    };
    let header = row()
        .justify_between()
        .items_center()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .items_center()
                .child(icon_box(Ic::Eye, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("最终请求预览", 14., t.text))
                        .child(normal(
                            "变量、路径变量、授权与 Cookie Jar 已应用；不会发送请求，也不执行 Pre-request 脚本",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("req-preview-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_request_preview(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let mut content = col().px(px(16.)).pt(px(4.)).gap(px(12.));
    if let Some(err) = &preview.error {
        content = content.child(
            col()
                .gap(px(4.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(9.))
                .bg(t.danger_soft)
                .border_1()
                .border_color(alpha_hex(0xf87171, 0.28))
                .child(
                    row()
                        .gap(px(6.))
                        .items_center()
                        .child(icon(Ic::Alert, t.danger_text, 13.))
                        .child(semibold("请求无法准备", 11.5, t.danger_text)),
                )
                .child(paragraph(err.clone(), 11.5, t.danger_text)),
        );
    } else {
        content = content.child(
            col()
                .gap(px(5.))
                .child(section_label("URL", t.text_faint))
                .child(
                    row()
                        .items_start()
                        .gap(px(8.))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(9.))
                        .bg(t.code_bg)
                        .border_1()
                        .border_color(t.line)
                        .child(tag(
                            &t,
                            core_method_color(&t, CoreMethod::from_name(&preview.method).unwrap_or(CoreMethod::Get)),
                            t.panel,
                            preview.method.clone(),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(wrap_mono(preview.url.clone(), t.text)),
                        ),
                ),
        );
        let mut headers_box = col()
            .id("req-preview-headers")
            .max_h(px(176.))
            .overflow_y_scroll()
            .px(px(10.))
            .py(px(6.))
            .gap(px(2.))
            .rounded(px(9.))
            .bg(t.code_bg)
            .border_1()
            .border_color(t.line);
        if preview.headers.is_empty() {
            headers_box = headers_box.child(normal("无请求头", 11., t.text_faint));
        } else {
            for (name, value) in &preview.headers {
                headers_box = headers_box.child(
                    row()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_none()
                                .w(px(150.))
                                .child(wrap_mono(format!("{name}:"), t.accent_text)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(wrap_mono(value.clone(), t.text_2)),
                        ),
                );
            }
        }
        content = content.child(
            col()
                .gap(px(5.))
                .child(section_label(
                    &format!("Headers · {}", preview.headers.len()),
                    t.text_faint,
                ))
                .child(headers_box),
        );
        let body_label = if preview.body_bytes_len == 0 {
            "Body · 无请求体".to_string()
        } else if preview.body_is_binary {
            format!("Body · {} 字节 · 二进制 Hex 预览", preview.body_bytes_len)
        } else {
            format!("Body · {} 字节 · 文本", preview.body_bytes_len)
        };
        let mut body_box = div()
            .id("req-preview-body")
            .max_h(px(220.))
            .overflow_y_scroll()
            .px(px(10.))
            .py(px(8.))
            .rounded(px(9.))
            .bg(t.code_bg)
            .border_1()
            .border_color(t.line);
        if preview.body_display.is_empty() {
            body_box = body_box.child(normal("无请求体", 11., t.text_faint));
        } else {
            body_box = body_box.child(wrap_mono(preview.body_display.clone(), t.text));
        }
        content = content.child(
            col()
                .gap(px(5.))
                .child(section_label(&body_label, t.text_faint))
                .child(body_box),
        );
    }
    if !preview.warnings.is_empty() {
        let mut warn_box = col()
            .gap(px(3.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(9.))
            .bg(t.warn_soft)
            .border_1()
            .border_color(t.line)
            .child(
                row()
                    .gap(px(6.))
                    .items_center()
                    .child(icon(Ic::Alert, t.warn_text, 12.))
                    .child(semibold(
                        format!("警告 · {}", preview.warnings.len()),
                        11.,
                        t.warn_text,
                    )),
            );
        for warning in &preview.warnings {
            warn_box = warn_box.child(paragraph(format!("· {warning}"), 10.5, t.warn_text));
        }
        content = content.child(warn_box);
    }

    let footer = row()
        .justify_between()
        .items_center()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .gap(px(8.))
        .child(normal(
            "预览不会写入历史记录，也不会改变当前响应。",
            10.5,
            t.text_faint,
        ))
        .child(
            row()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Copy), "复制预览", 32., false)
                        .id("req-preview-copy")
                        .on_click(cx.listener(|this, _, _, cx| this.copy_request_preview(cx))),
                )
                .child(
                    button(&t, BtnKind::Primary, None, "关闭", 32., false)
                        .id("req-preview-close")
                        .on_click(cx.listener(|this, _, _, cx| this.close_request_preview(cx))),
                ),
        );

    let panel = col()
        .id("req-preview-panel")
        .role(Role::Dialog)
        .aria_label(crate::i18n::tr("最终请求预览"))
        .w(px(760.))
        .max_h(px(720.))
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
        .child(
            div()
                .id("req-preview-scroll")
                .max_h(px(560.))
                .overflow_y_scroll()
                .child(content.pb(px(12.))),
        )
        .child(footer);

    div()
        .id("req-preview-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_request_preview(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_request_preview(cx)),
        )
        .child(panel)
        .into_any_element()
}

pub fn curl_import_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Terminal, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("导入 / 粘贴请求", 14., t.text))
                        .child(normal(
                            "粘贴 cURL 命令、HTTP 报文或完整 URL，自动解析为请求",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("curl-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_curl_import(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let editor = div()
        .mx(px(16.))
        .h(px(220.))
        .rounded(px(9.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(
            div().size_full().px(px(12.)).py(px(10.)).child(
                Textarea::new(&app.curl_input)
                    .appearance(false)
                    .bordered(false)
                    .h(px(198.))
                    .w_full()
                    .text_size(px(app.code_font_size as f32))
                    .font_family(mono_family())
                    .text_color(t.text),
            ),
        );

    let feedback: AnyElement = match &app.curl_error {
        Some(err) => row()
            .mx(px(16.))
            .mt(px(10.))
            .px(px(10.))
            .py(px(8.))
            .gap(px(7.))
            .rounded(px(8.))
            .bg(t.danger_soft)
            .border_1()
            .border_color(alpha_hex(0xf87171, 0.28))
            .child(icon(Ic::Alert, t.danger_text, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(err.clone(), 11., t.danger_text)),
            )
            .into_any_element(),
        None => row()
            .items_start()
            .mx(px(16.))
            .mt(px(10.))
            .gap(px(6.))
            .child(icon(Ic::Info, t.text_faint, 12.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "智能识别（IO-17）：cURL（-X / -H / --data-raw / --data / --data-urlencode / --data-binary / -F / --url / -u / -L / --max-time / -G / --json，续行符 \\、`、^ 均可）、原始 HTTP 报文（请求行 + 头 + 空行 + 体，Host 非 :443 默认 http）或完整 http/https URL；导入后会作为新请求保存到当前集合。也可点击侧栏剪贴板按钮直接粘贴新建，或把内容粘到地址栏自动识别。",
                    10.5,
                    t.text_faint,
                )),
            )
            .into_any_element(),
    };

    let footer = row()
        .justify_end()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(14.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("curl-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close_curl_import(cx))),
        )
        .child(
            button(&t, BtnKind::Primary, Some(Ic::Check), "导入为请求", 32., false)
                .id("curl-submit")
                .on_click(cx.listener(|this, _, window, cx| this.submit_curl_import(window, cx))),
        );

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .child(
            col()
                .w(px(640.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(editor)
                .child(feedback)
                .child(footer),
        )
        .into_any_element()
}

/// PRO-11: load GraphQL SDL from an HTTP(S) URL using the current request's
/// headers / auth / variables / proxy / TLS / cookie settings.
pub fn graphql_sdl_url_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Globe, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("从 URL 加载 SDL", 14., t.text))
                        .child(normal(
                            "使用 HTTP(S) GET 拉取 GraphQL SDL，复用当前请求的 Headers / 授权 / 变量 / 代理 / TLS / Cookie",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("graphql-sdl-url-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_graphql_sdl_url_modal(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let input = row()
        .h(px(34.))
        .px(px(9.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(
                Input::new(&app.graphql_sdl_url_input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .h(px(24.))
                    .w_full()
                    .text_size(px(12.))
                    .font_family(mono_family())
                    .text_color(t.text),
            ),
        );

    let mut body = col()
        .px(px(16.))
        .gap(px(10.))
        .child(
            col()
                .gap(px(5.))
                .child(normal("SDL URL（支持 {{变量}}）", 11., t.text_muted))
                .child(input),
        )
        .child(
            row()
                .items_start()
                .gap(px(6.))
                .child(icon(Ic::Info, t.text_faint, 11.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "仅支持 http:// 与 https://；响应体需为 GraphQL SDL 文本。加载成功后会替换当前 Schema，并使在途的 introspection 结果失效；失败时保留原有 Schema。",
                        10.5,
                        t.text_faint,
                    )),
                ),
        );
    if let Some(error) = &app.graphql_sdl_url_error {
        body = body.child(
            row()
                .w_full()
                .px(px(9.))
                .py(px(6.))
                .gap(px(6.))
                .items_center()
                .rounded(px(7.))
                .bg(t.danger_soft)
                .child(icon(Ic::Alert, t.danger_text, 11.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(error.clone(), 10.5, t.danger_text)),
                ),
        );
    }

    let submitting = app.graphql_schema_loading;
    let footer = row()
        .justify_end()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(14.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("graphql-sdl-url-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close_graphql_sdl_url_modal(cx))),
        )
        .child(
            button(
                &t,
                BtnKind::Primary,
                Some(Ic::Refresh),
                if submitting { "拉取中…" } else { "拉取并加载" },
                32.,
                false,
            )
            .id("graphql-sdl-url-submit")
            .on_click(
                cx.listener(|this, _, window, cx| this.submit_graphql_sdl_url(window, cx)),
            ),
        );

    div()
        .id("graphql-sdl-url-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, _| {}))
        .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
        .child(
            col()
                .w(px(580.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(body)
                .child(footer),
        )
        .into_any_element()
}

/// REQ-22: save the current request as a new named request in a chosen
/// collection.
pub fn save_as_request_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let source_label = app.save_as_source_label();
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Save, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("另存为请求", 14., t.text))
                        .child(normal(
                            format!("将「{source_label}」另存为新请求，原请求保持不变"),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("save-as-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_save_as_request(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let name_input = row()
        .h(px(34.))
        .px(px(9.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(
                Input::new(&app.save_as_name_input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .h(px(24.))
                    .w_full()
                    .text_size(px(12.))
                    .text_color(t.text),
            ),
        );

    let target = app
        .collections
        .iter()
        .find(|collection| collection.id == app.save_as_collection_id)
        .map(|collection| collection.name.clone())
        .unwrap_or_else(|| "请选择目标集合".to_string());
    let preserve_folder = app
        .save_as_source_request_id
        .as_deref()
        .and_then(|id| {
            app.collections.iter().find_map(|collection| {
                collection
                    .requests
                    .iter()
                    .find(|request| request.id == id)
                    .map(|_| collection.id.as_str())
            })
        })
        .is_some_and(|source_cid| source_cid == app.save_as_collection_id);
    let folder_note = if preserve_folder {
        "目标与来源集合相同，将保留原文件夹位置"
    } else {
        "目标为其他集合，新请求将保存在目标集合根级"
    };

    let mut chips = row().flex_wrap().gap(px(6.));
    for collection in &app.collections {
        let cid = collection.id.clone();
        let active = collection.id == app.save_as_collection_id;
        let base = row()
            .id(SharedString::from(format!(
                "save-as-collection-{}",
                collection.id
            )))
            .h(px(28.))
            .px(px(9.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_save_as_collection(&cid, cx)
            }));
        let chip = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 11.))
                .child(raw_semibold(collection.name.clone(), 11., t.text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .hover(move |s| s.bg(t.panel_2))
                .child(raw_normal(collection.name.clone(), 11., t.text_muted))
        };
        chips = chips.child(chip);
    }

    let feedback: Option<AnyElement> = app.save_as_feedback.as_ref().map(|message| {
        row()
            .w_full()
            .px(px(9.))
            .py(px(6.))
            .gap(px(6.))
            .items_center()
            .rounded(px(7.))
            .bg(t.danger_soft)
            .child(icon(Ic::Alert, t.danger_text, 11.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(normal(message.clone(), 10.5, t.danger_text)),
            )
            .into_any_element()
    });

    let footer = row()
        .justify_end()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(14.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("save-as-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close_save_as_request(cx))),
        )
        .child(
            button(&t, BtnKind::Primary, Some(Ic::Save), "另存为请求", 32., false)
                .id("save-as-submit")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.submit_save_as_request(window, cx)
                })),
        );

    let mut body = col()
        .px(px(16.))
        .gap(px(10.))
        .child(
            col()
                .gap(px(5.))
                .child(normal("请求名称", 11., t.text_muted))
                .child(name_input),
        )
        .child(
            col()
                .gap(px(6.))
                .child(
                    row()
                        .justify_between()
                        .items_center()
                        .child(normal("目标集合", 11., t.text_muted))
                        .child(normal(format!("当前：{target}"), 10.5, t.text_faint)),
                )
                .child(
                    div()
                        .id("save-as-collections-scroll")
                        .max_h(px(112.))
                        .overflow_y_scroll()
                        .child(chips),
                ),
        )
        .child(
            row()
                .items_start()
                .gap(px(6.))
                .child(icon(Ic::Info, t.text_faint, 11.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        format!(
                            "{folder_note}；请求 URL、Headers、Body、授权、脚本与描述等完整配置会一并复制，并生成新的请求 id。"
                        ),
                        10.5,
                        t.text_faint,
                    )),
                ),
        );
    if let Some(feedback) = feedback {
        body = body.child(feedback);
    }

    div()
        .id("save-as-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, _| {}))
        .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
        .child(
            col()
                .w(px(620.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(body)
                .child(footer),
        )
        .into_any_element()
}

/// Modal for collection configuration (COL-06: scripts / variables / auth /
/// description) and folder-level scripts (SCR-02).
pub fn collection_scripts_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let name = app.script_target_title();
    let is_folder = matches!(app.script_target, Some(ScriptTarget::Folder(_)));
    let active_tab = app.collection_modal_tab;
    let modal_title = if is_folder { "文件夹配置" } else { "集合配置" };
    let subtitle = if is_folder {
        format!("{name} · 脚本 / 授权 / 描述 · 执行顺序：集合 → 文件夹 → 请求")
    } else {
        format!("{name} · 脚本 / 变量 / 授权 / 描述 / 版本")
    };
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(
                    if is_folder { Ic::Folder } else { Ic::Layers },
                    t.accent_text,
                    16.,
                    32.,
                    9.,
                    t.accent_soft,
                ))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold(modal_title, 14., t.text))
                        .child(normal(subtitle, 11., t.text_muted)),
                ),
        )
        .child(
            div()
                .id("coll-scripts-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_collection_scripts(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let tabs_el: Option<AnyElement> = {
        let mut tabs = row().px(px(16.)).pb(px(10.)).gap(px(6.));
        let tab_list: Vec<CollectionModalTab> = if is_folder {
            vec![
                CollectionModalTab::Scripts,
                CollectionModalTab::Auth,
                CollectionModalTab::Description,
            ]
        } else {
            vec![
                CollectionModalTab::Scripts,
                CollectionModalTab::Variables,
                CollectionModalTab::Auth,
                CollectionModalTab::Description,
                CollectionModalTab::Versions,
            ]
        };
        for tab in tab_list {
            let active = active_tab == tab;
            let label = match tab {
                CollectionModalTab::Variables if !app.collection_var_rows.is_empty() => {
                    format!("{} {}", tab.label(), app.collection_var_rows.len())
                }
                CollectionModalTab::Versions => {
                    let cid = match app.script_target.as_ref() {
                        Some(ScriptTarget::Collection(cid)) => Some(cid.as_str()),
                        _ => None,
                    };
                    let count = cid
                        .map(|cid| {
                            app.collection_versions
                                .iter()
                                .filter(|version| version.collection_id == cid)
                                .count()
                        })
                        .unwrap_or(0);
                    if count == 0 {
                        tab.label().to_string()
                    } else {
                        format!("{} {}", tab.label(), count)
                    }
                }
                _ => tab.label().to_string(),
            };
            let ic = match tab {
                CollectionModalTab::Scripts => Ic::Terminal,
                CollectionModalTab::Variables => Ic::Braces,
                CollectionModalTab::Auth => Ic::Shield,
                CollectionModalTab::Description => Ic::File,
                CollectionModalTab::Versions => Ic::History,
            };
            let base = row()
                .id(SharedString::from(format!("coll-tab-{}", collection_tab_id(tab))))
                .h(px(28.))
                .px(px(10.))
                .gap(px(5.))
                .rounded(px(7.))
                .border_1()
                .cursor_pointer()
                .on_click(
                    cx.listener(move |this, _, _, cx| this.set_collection_modal_tab(tab, cx)),
                );
            let chip = if active {
                base.bg(t.accent_soft)
                    .border_color(t.accent_line)
                    .child(icon(ic, t.accent_text, 11.))
                    .child(semibold(label, 11.5, t.text))
            } else {
                base.bg(t.input)
                    .border_color(t.line)
                    .child(icon(ic, t.text_faint, 11.))
                    .child(normal(label, 11.5, t.text_muted))
            };
            tabs = tabs.child(chip);
        }
        Some(tabs.into_any_element())
    };

    let scripts_body = {
        let mut pane = |title: &'static str,
                        hint: &'static str,
                        input: &Entity<gpui_kit::component::input::TextareaState>,
                        phase: apilogue_script::ScriptPhase,
                        debug_id: &'static str|
         -> AnyElement {
            col()
                .w_full()
                .gap(px(6.))
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon(Ic::Terminal, t.text_muted, 12.))
                        .child(semibold(title, 11.5, t.text_2))
                        .child(div().flex_1())
                        .child(normal(hint, 10., t.text_faint))
                        .child(
                            button(&t, BtnKind::Secondary, Some(Ic::Play), "调试", 22., true)
                                .id(debug_id)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_collection_script_debug(phase, cx)
                                })),
                        ),
                )
                .child(
                    div()
                        .h(px(146.))
                        .w_full()
                        .rounded(px(10.))
                        .bg(t.code_bg)
                        .border_1()
                        .border_color(t.line)
                        .overflow_hidden()
                        .child(
                            div().size_full().px(px(10.)).py(px(8.)).child(
                                Textarea::new(input)
                                    .appearance(false)
                                    .bordered(false)
                                    .h(px(130.))
                                    .w_full()
                                    .text_size(px(app.code_font_size as f32))
                                    .font_family(mono_family())
                                    .text_color(t.code_fg),
                            ),
                        ),
                )
                .into_any_element()
        };
        let pre_title = if is_folder {
            "文件夹 Pre-request Script"
        } else {
            "集合 Pre-request Script"
        };
        let test_title = if is_folder {
            "文件夹 Tests · Post-response"
        } else {
            "集合 Tests · Post-response"
        };
        col()
            .px(px(16.))
            .pt(px(6.))
            .gap(px(12.))
            .child(pane(
                pre_title,
                "先于请求级 Pre-request 执行",
                &app.collection_pre_script_input,
                apilogue_script::ScriptPhase::PreRequest,
                "coll-script-debug-pre",
            ))
            .child(pane(
                test_title,
                "先于请求级 Tests 执行",
                &app.collection_test_script_input,
                apilogue_script::ScriptPhase::Tests,
                "coll-script-debug-tests",
            ))
            .into_any_element()
    };

    let body: AnyElement = match active_tab {
        CollectionModalTab::Scripts => scripts_body,
        CollectionModalTab::Variables => collection_variables_pane(app, &t, cx),
        CollectionModalTab::Auth => collection_auth_pane(app, &t, cx),
        CollectionModalTab::Description => collection_description_pane(app, &t),
        CollectionModalTab::Versions => collection_versions_pane(app, &t, cx),
    };

    let note_text: &'static str = match active_tab {
        CollectionModalTab::Scripts => {
            "脚本按 集合 → 外层文件夹 → 内层文件夹 → 请求 顺序执行；同时兼容现代 pm.* API 与旧版 postman.* / tests[] / responseBody 语法。"
        }
        CollectionModalTab::Variables => {
            "集合变量优先级：全局 < 集合 < 环境；请求通过 {{变量名}} 引用，脚本中可用 pm.collectionVariables.get/set/unset 读写。"
        }
        CollectionModalTab::Auth => {
            if is_folder {
                "文件夹授权覆盖集合授权，供授权方式为「继承文件夹 / 集合」的请求与子文件夹使用（内层文件夹优先，可在请求授权标签中覆盖）；支持 {{变量}}，发送时自动注入。"
            } else {
                "集合授权供授权方式为「继承文件夹 / 集合」的请求使用（可被文件夹或请求授权覆盖）；支持 {{变量}}，发送时自动注入。"
            }
        }
        CollectionModalTab::Description => {
            if is_folder {
                "文件夹描述保存在本地 state.json 中，随 WebDAV 同步与 .apilogue 数据包迁移，并会汇总到集合文档预览 / Markdown / HTML 导出中。"
            } else {
                "集合描述保存在本地 state.json 中，随 WebDAV 同步与 .apilogue 数据包迁移，也可随 Postman 集合导出，并会汇总到集合文档预览 / Markdown / HTML 导出中。"
            }
        }
        CollectionModalTab::Versions => {
            "版本快照保存在本机 state.json（凭据加密，不随 WebDAV / 数据包 / Postman 导出同步）；每次保存修改自动记录快照，每个集合保留最近 20 个；恢复前会自动保留当前备份，差异中的凭据与敏感值自动掩码。"
        }
    };
    let note = row()
        .mx(px(16.))
        .mt(px(10.))
        .items_start()
        .gap(px(6.))
        .child(icon(Ic::Info, t.text_faint, 12.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(note_text, 10.5, t.text_faint)),
        );

    let save_label = if is_folder && active_tab == CollectionModalTab::Scripts {
        "保存脚本"
    } else {
        "保存配置"
    };
    let footer = if active_tab == CollectionModalTab::Versions {
        row()
            .justify_end()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(12.))
            .pb(px(14.))
            .child(
                button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                    .id("coll-versions-close")
                    .on_click(cx.listener(|this, _, _, cx| this.close_collection_scripts(cx))),
            )
    } else {
        row()
            .justify_end()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(12.))
            .pb(px(14.))
            .child(
                button(&t, BtnKind::Secondary, None, "取消", 32., false)
                    .id("coll-scripts-cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.close_collection_scripts(cx))),
            )
            .child(
                button(&t, BtnKind::Primary, Some(Ic::Check), save_label, 32., false)
                    .id("coll-scripts-save")
                    .on_click(cx.listener(|this, _, _, cx| this.save_collection_scripts(cx))),
            )
    };

    let mut panel = col()
        .w(px(760.))
        .rounded(px(14.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(header);
    if let Some(tabs) = tabs_el {
        panel = panel.child(tabs);
    }
    div()
        .id("collection-config-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, _| {}))
        .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
        .child(
            panel
                .child(
                    div()
                        .w_full()
                        .h(px(384.))
                        .overflow_hidden()
                        .child(body),
                )
                .child(note)
                .child(footer),
        )
        .into_any_element()
}

fn collection_tab_id(tab: CollectionModalTab) -> &'static str {
    match tab {
        CollectionModalTab::Scripts => "scripts",
        CollectionModalTab::Variables => "variables",
        CollectionModalTab::Auth => "auth",
        CollectionModalTab::Description => "description",
        CollectionModalTab::Versions => "versions",
    }
}

/// Compact input used inside the collection config modal.
fn modal_input(
    entity: &Entity<gpui_kit::component::input::InputState>,
    t: &Tokens,
    mono_font: bool,
    color: Rgba,
) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(26.))
        .w_full()
        .text_size(px(11.5))
        .text_color(color);
    let input = if mono_font {
        input.font_family(mono_family())
    } else {
        input
    };
    row()
        .h(px(28.))
        .px(px(7.))
        .rounded(px(6.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(div().flex_1().min_w(px(0.)).child(input))
}

fn collection_variables_pane(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let header = row()
        .h(px(30.))
        .px(px(10.))
        .gap(px(8.))
        .bg(t.bg_2)
        .border_t_1()
        .border_b_1()
        .border_color(t.line)
        .child(div().w(px(16.)).child(normal("启用", 10.5, t.text_faint)))
        .child(div().w(px(150.)).child(normal("变量名", 10.5, t.text_faint)))
        .child(div().w(px(110.)).child(normal("初始值（持久化）", 10.5, t.text_faint)))
        .child(div().w(px(110.)).child(normal("当前值（本地）", 10.5, t.text_faint)))
        .child(div().w(px(58.)).child(normal("类型", 10.5, t.text_faint)))
        .child(div().flex_1().child(normal("说明", 10.5, t.text_faint)))
        .child(div().w(px(24.)));

    let mut rows = col().w_full();
    if app.collection_var_rows.is_empty() {
        rows = rows.child(
            row()
                .h(px(76.))
                .justify_center()
                .child(normal(
                    "暂无集合变量，点击下方「添加变量」创建",
                    11.5,
                    t.text_faint,
                )),
        );
    }
    for (idx, row_data) in app.collection_var_rows.iter().enumerate() {
        let is_secret = row_data.secret;
        let hidden_secret = is_secret && !app.reveal_secrets;
        let mut line = row()
            .h(px(42.))
            .px(px(10.))
            .gap(px(8.))
            .border_b_1()
            .border_color(t.line);

        let check_box = if row_data.enabled {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.on_accent, 10.))
        } else {
            div()
                .flex_none()
                .size(px(15.))
                .rounded(px(4.))
                .bg(t.input)
                .border_1()
                .border_color(t.line_3)
        };
        line = line.child(
            div()
                .id(SharedString::from(format!("coll-var-check-{idx}")))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_collection_variable_enabled(idx, cx);
                }))
                .child(check_box),
        );
        line = line.child(
            div()
                .w(px(150.))
                .child(modal_input(&row_data.key, &t, true, t.text)),
        );

        let eye_btn = if is_secret {
            let ic = if app.reveal_secrets {
                Ic::Eye
            } else {
                Ic::EyeOff
            };
            Some(
                div()
                    .id(SharedString::from(format!("coll-var-eye-{idx}")))
                    .flex_none()
                    .cursor_pointer()
                    .rounded(px(6.))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_reveal_secrets(cx)))
                    .child(icon_btn(ic, t.text_faint, 12., 22., t.panel_2)),
            )
        } else {
            None
        };
        if hidden_secret {
            line = line.child(
                row()
                    .w(px(110.))
                    .child(mono("••••••", 12., t.text_2, FontWeight::NORMAL)),
            );
        } else {
            line = line.child(
                div()
                    .w(px(110.))
                    .child(modal_input(&row_data.initial, &t, true, t.text_2)),
            );
        }
        if hidden_secret {
            let mut v = row()
                .w(px(110.))
                .gap(px(6.))
                .child(mono("••••••", 12., t.text_2, FontWeight::NORMAL));
            v = v.child(div().flex_1());
            if let Some(eye) = eye_btn {
                v = v.child(eye);
            }
            line = line.child(v);
        } else {
            let mut v = row().w(px(110.)).gap(px(6.)).child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(modal_input(&row_data.value, &t, true, t.text_2)),
            );
            if let Some(eye) = eye_btn {
                v = v.child(eye);
            }
            line = line.child(v);
        }

        let type_el = if is_secret {
            row()
                .flex_none()
                .h(px(20.))
                .px(px(5.))
                .gap(px(3.))
                .rounded(px(5.))
                .bg(t.warn_soft)
                .child(icon(Ic::Lock, t.warn_text, 10.))
                .child(txt("Secret", 9.5, t.warn_text, FontWeight::SEMIBOLD))
        } else {
            tag(&t, t.text_muted, t.panel_2, "默认")
        };
        line = line.child(
            row().w(px(58.)).child(
                div()
                    .id(SharedString::from(format!("coll-var-type-{idx}")))
                    .cursor_pointer()
                    .rounded(px(5.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_collection_variable_secret(idx, cx);
                    }))
                    .child(type_el),
            ),
        );
        line = line.child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(modal_input(&row_data.desc, &t, false, t.text_muted)),
        );
        line = line.child(
            div()
                .id(SharedString::from(format!("coll-var-del-{idx}")))
                .cursor_pointer()
                .rounded(px(7.))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.delete_collection_variable(idx, cx)),
                )
                .child(icon_btn(Ic::Trash, t.text_faint, 12., 24., t.danger_soft)),
        );
        rows = rows.child(line);
    }

    let add_row = row()
        .id("coll-var-add")
        .h(px(34.))
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(t.line_2)
        .cursor_pointer()
        .hover(move |s| s.bg(t.bg_2))
        .on_click(cx.listener(|this, _, window, cx| this.add_collection_variable(window, cx)))
        .child(icon(Ic::Plus, t.text_muted, 12.))
        .child(normal("添加变量", 11.5, t.text_muted));

    col()
        .px(px(16.))
        .pt(px(4.))
        .gap(px(10.))
        .child(
            div()
                .w_full()
                .rounded(px(10.))
                .bg(t.code_bg)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(
                    col()
                        .id("coll-vars-scroll")
                        .max_h(px(280.))
                        .overflow_y_scroll()
                        .child(rows),
                ),
        )
        .child(add_row)
        .into_any_element()
}

fn collection_auth_pane(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let is_folder = matches!(
        app.script_target,
        Some(crate::app::ScriptTarget::Folder(_))
    );
    let kind_chip = |kind: AuthKind, label: &'static str| -> AnyElement {
        let active = app.collection_auth_kind == kind;
        let base = row()
            .id(SharedString::from(format!("cauth-kind-{}", kind.id())))
            .h(px(28.))
            .px(px(9.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_collection_auth_kind(kind, cx)),
            );
        let chip = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 10.))
                .child(semibold(label, 11.5, t.text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(label, 11.5, t.text_muted))
        };
        chip.into_any_element()
    };
    let loc_chip = |location: AuthLocation, label: &'static str| -> AnyElement {
        let active = app.collection_auth_location == location;
        let id = match location {
            AuthLocation::Header => "cauth-loc-header",
            AuthLocation::Query => "cauth-loc-query",
        };
        let base = row()
            .id(id)
            .h(px(34.))
            .px(px(10.))
            .justify_center()
            .rounded(px(8.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_collection_auth_location(location, cx)
            }));
        let chip = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(semibold(label, 11.5, t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(label, 11.5, t.text_muted))
        };
        chip.into_any_element()
    };

    let oauth_target = if is_folder {
        OAuthFlowTarget::Folder
    } else {
        OAuthFlowTarget::Collection
    };
    let mut kind_row = row().flex_wrap().gap(px(8.));
    if is_folder {
        kind_row = kind_row.child(kind_chip(AuthKind::Inherit, "继承上级"));
    } else {
        kind_row = kind_row.child(kind_chip(AuthKind::None, "无授权"));
    }
    let mut form = col().w_full().gap(px(10.)).child(
        kind_row
            .child(kind_chip(AuthKind::Bearer, "Bearer Token"))
            .child(kind_chip(AuthKind::Basic, "Basic Auth"))
            .child(kind_chip(AuthKind::ApiKey, "API Key"))
            .child(kind_chip(AuthKind::OAuth2, "OAuth 2.0"))
            .child(kind_chip(AuthKind::Digest, "Digest Auth"))
            .child(kind_chip(AuthKind::Hawk, "Hawk"))
            .child(kind_chip(AuthKind::Ntlm, "NTLM"))
            .child(kind_chip(AuthKind::JwtBearer, "JWT Bearer"))
            .child(kind_chip(AuthKind::OAuth1, "OAuth 1.0a"))
            .child(kind_chip(AuthKind::AwsSigV4, "AWS SigV4")),
    );

    match app.collection_auth_kind {
        AuthKind::None | AuthKind::Inherit => {
            let hint = if is_folder {
                "当前文件夹未配置授权覆盖：继承父文件夹或集合的授权配置。选择上方类型后，此文件夹（含子文件夹）中授权方式为「继承文件夹 / 集合」的请求都会带上该授权。"
            } else {
                "集合未配置授权：请求的授权方式为「继承文件夹 / 集合」时不会注入任何授权信息。选择上方类型后，所有继承集合授权的请求都会自动带上。"
            };
            form = form.child(hint_text(&t, hint));
        }
        AuthKind::Bearer => {
            form = form
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Token"))
                        .child(form_input(&app.collection_auth_token_input, &t, true)),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}，可引用环境变量或集合变量；发送时自动添加 Authorization: Bearer <token>。",
                ));
        }
        AuthKind::Basic => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "用户名"))
                                .child(form_input(&app.collection_auth_user_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "密码"))
                                .child(form_input(&app.collection_auth_pass_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；发送时自动添加 Authorization: Basic <base64(用户名:密码)>。",
                ));
        }
        AuthKind::ApiKey => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Key 名称"))
                                .child(form_input(&app.collection_auth_key_name_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Key 值"))
                                .child(form_input(&app.collection_auth_key_value_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_none()
                                .gap(px(6.))
                                .child(field_label(&t, "添加到"))
                                .child(
                                    row()
                                        .gap(px(6.))
                                        .child(loc_chip(AuthLocation::Header, "Header"))
                                        .child(loc_chip(AuthLocation::Query, "Query Param")),
                                ),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；Header 方式追加到请求头，Query 方式追加到 URL 查询参数。",
                ));
        }
        AuthKind::Ntlm => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "用户名（DOMAIN\\user 或 user@domain）"))
                                .child(form_input(&app.collection_auth_user_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "密码"))
                                .child(form_input(&app.collection_auth_pass_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；用户名可写 DOMAIN\\user 或 user@domain；收到 401 NTLM 质询后自动完成 NTLMv2 握手（Type1 → Type2 → Type3）；流式文件上传暂不支持 NTLM。",
                ));
        }
        AuthKind::Hawk => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Auth ID"))
                                .child(form_input(&app.collection_auth_hawk_id_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Auth Key"))
                                .child(form_input(&app.collection_auth_hawk_key_input, &t, true)),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .w(px(180.))
                                .gap(px(6.))
                                .child(field_label(&t, "Algorithm"))
                                .child(form_input(
                                    &app.collection_auth_hawk_algorithm_input,
                                    &t,
                                    true,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "ext（可选）"))
                                .child(form_input(
                                    &app.collection_auth_hawk_ext_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；按 Hawk 1.0（sha256 / sha1）签名并添加 Authorization: Hawk …，带请求体时自动包含 hash 属性；流式文件上传暂不支持 Hawk。",
                ));
        }
        AuthKind::Digest => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "用户名"))
                                .child(form_input(&app.collection_auth_user_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "密码"))
                                .child(form_input(&app.collection_auth_pass_input, &t, true)),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；收到 401 Digest 质询后自动计算 RFC 7616 Authorization: Digest … 重试（MD5 / MD5-sess / SHA-256 / SHA-256-sess，qop auth / auth-int，最多重试 2 次）；流式文件上传暂不支持 Digest 重试。",
                ));
        }
        AuthKind::JwtBearer => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "JWT Token"))
                                .child(form_input(&app.collection_auth_token_input, &t, true)),
                        )
                        .child(
                            col()
                                .w(px(180.))
                                .gap(px(6.))
                                .child(field_label(&t, "Header 前缀"))
                                .child(form_input(
                                    &app.collection_auth_jwt_prefix_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；发送时自动添加 Authorization: <前缀> <JWT Token>（前缀默认 Bearer）；不生成或校验 JWT 签名，如需动态令牌可用脚本写入变量后引用。",
                ));
        }
        AuthKind::OAuth1 => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Consumer Key"))
                                .child(form_input(
                                    &app.collection_auth_oauth1_consumer_key_input,
                                    &t,
                                    true,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Consumer Secret"))
                                .child(form_input(
                                    &app.collection_auth_oauth1_consumer_secret_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Access Token"))
                                .child(form_input(
                                    &app.collection_auth_oauth1_token_input,
                                    &t,
                                    true,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Token Secret"))
                                .child(form_input(
                                    &app.collection_auth_oauth1_token_secret_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    col()
                        .w(px(240.))
                        .gap(px(6.))
                        .child(field_label(&t, "Realm（可选）"))
                        .child(form_input(
                            &app.collection_auth_oauth1_realm_input,
                            &t,
                            true,
                        )),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；OAuth 1.0a HMAC-SHA1 签名（RFC 5849），签名覆盖请求方法 / URL Query / application/x-www-form-urlencoded 请求体参数，自动添加 Authorization: OAuth … 头。",
                ));
        }
        AuthKind::AwsSigV4 => {
            form = form
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Access Key ID"))
                                .child(form_input(
                                    &app.collection_auth_aws_access_key_input,
                                    &t,
                                    true,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Secret Access Key"))
                                .child(form_input(
                                    &app.collection_auth_aws_secret_key_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Region"))
                                .child(form_input(
                                    &app.collection_auth_aws_region_input,
                                    &t,
                                    true,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Service"))
                                .child(form_input(
                                    &app.collection_auth_aws_service_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Session Token（可选）"))
                        .child(form_input(
                            &app.collection_auth_aws_session_token_input,
                            &t,
                            true,
                        )),
                )
                .child(hint_text(
                    &t,
                    "支持 {{变量}}；发送前按 AWS Signature Version 4 签名并复用当前请求 URL / Headers / 请求体；S3 追加 X-Amz-Content-Sha256，临时凭据追加 X-Amz-Security-Token。",
                ));
        }
        AuthKind::OAuth2 => {
            let status = oauth_token_status_text(
                &app.collection_oauth_access_token,
                app.collection_oauth_expires_at_ms,
            );
            form = form
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Token 端点 URL"))
                        .child(form_input(&app.collection_oauth_token_url_input, &t, true)),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Client ID"))
                                .child(form_input(&app.collection_oauth_client_id_input, &t, true)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "Client Secret"))
                                .child(form_input(
                                    &app.collection_oauth_client_secret_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    col()
                        .gap(px(6.))
                        .child(field_label(&t, "Scope（可选）"))
                        .child(form_input(&app.collection_oauth_scope_input, &t, true)),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "授权端点 URL（授权码流程）"))
                                .child(form_input(
                                    &app.collection_oauth_authorization_url_input,
                                    &t,
                                    true,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "设备授权端点 URL（设备码流程）"))
                                .child(form_input(
                                    &app.collection_oauth_device_authorization_url_input,
                                    &t,
                                    true,
                                )),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            col()
                                .w(px(210.))
                                .gap(px(6.))
                                .child(field_label(&t, "回调端口（授权码流程）"))
                                .child(form_input(
                                    &app.collection_oauth_redirect_port_input,
                                    &t,
                                    false,
                                )),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(field_label(&t, "交互式授权流程（REQ-29）"))
                                .child(
                                    row()
                                        .items_center()
                                        .flex_wrap()
                                        .gap(px(8.))
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Secondary,
                                                Some(Ic::Link),
                                                "授权码流程…",
                                                30.,
                                                true,
                                            )
                                            .id("cauth-oauth-authcode-open")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_oauth_flow(
                                                    OAuthFlowKind::AuthorizationCode,
                                                    oauth_target,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Secondary,
                                                Some(Ic::Globe),
                                                "设备码流程…",
                                                30.,
                                                true,
                                            )
                                            .id("cauth-oauth-device-open")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_oauth_flow(
                                                    OAuthFlowKind::DeviceCode,
                                                    oauth_target,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                        ),
                                ),
                        ),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(9.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Lock, t.accent_text, 15.))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(8.))
                                .child(semibold("令牌缓存（加密保存在 state.json）", 12., t.text_2))
                                .child(paragraph(status, 11., t.text_muted))
                                .child(
                                    row()
                                        .gap(px(8.))
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Soft,
                                                Some(Ic::Refresh),
                                                "获取 Token",
                                                30.,
                                                true,
                                            )
                                            .id("cauth-oauth-fetch")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.fetch_collection_oauth_token(cx)
                                            })),
                                        )
                                        .child(
                                            button(
                                                &t,
                                                BtnKind::Secondary,
                                                Some(Ic::Trash),
                                                "清除令牌",
                                                30.,
                                                true,
                                            )
                                            .id("cauth-oauth-clear")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.clear_collection_oauth_token(cx)
                                            })),
                                        ),
                                ),
                        ),
                )
                .child(hint_text(
                    &t,
                    "继承此授权的请求（以及集合运行器）发送时会使用缓存的 OAuth2 访问令牌；令牌为空或过期时，请求发送前自动刷新（提前 30 秒，刷新失败会提示重新授权）；集合变量可在 Token URL / Client ID / Scope 中引用。授权码流程使用本机 127.0.0.1 临时回调（端口被占用自动换下一个），支持手动粘贴回调 URL / 授权码；设备码流程无需本地回调端口。",
                ));
            if let Some((ok, msg)) = &app.oauth_feedback {
                let fg = if *ok { t.ok_text } else { t.danger_text };
                form = form.child(
                    row()
                        .items_start()
                        .gap(px(7.))
                        .p(px(9.))
                        .rounded(px(8.))
                        .bg(if *ok { t.ok_soft } else { t.danger_soft })
                        .child(icon(if *ok { Ic::Check } else { Ic::Alert }, fg, 12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(paragraph(msg.clone(), 11., fg)),
                        ),
                );
            }
        }
    }

    div()
        .px(px(16.))
        .pt(px(4.))
        .child(div().w_full().child(form))
        .into_any_element()
}

fn collection_description_pane(app: &ApilogueApp, t: &Tokens) -> AnyElement {
    let t = *t;
    col()
        .px(px(16.))
        .pt(px(4.))
        .gap(px(8.))
        .child(
            div()
                .w_full()
                .h(px(230.))
                .rounded(px(10.))
                .bg(t.code_bg)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(
                    div().size_full().px(px(10.)).py(px(8.)).child(
                        Textarea::new(&app.collection_description_input)
                            .appearance(false)
                            .bordered(false)
                            .h(px(210.))
                            .w_full()
                            .text_size(px(app.code_font_size as f32))
                            .text_color(t.code_fg),
                    ),
                ),
        )
        .into_any_element()
}

/// COL-13: local collection version history + field-level diff against the
/// current collection.
fn collection_versions_pane(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(ScriptTarget::Collection(cid)) = app.script_target.clone() else {
        return div().into_any_element();
    };
    let current = app.collections.iter().find(|c| c.id == cid);
    let versions: Vec<_> = app
        .collection_versions
        .iter()
        .filter(|version| version.collection_id == cid)
        .collect();
    let selected_id = app.selected_collection_version.clone();
    let selected = selected_id
        .as_deref()
        .and_then(|id| versions.iter().find(|version| version.id == id).copied());
    let diff = selected
        .map(|version| app.collection_version_diff(&version.id))
        .unwrap_or_default();

    let header = row()
        .justify_between()
        .items_center()
        .gap(px(10.))
        .child(
            col()
                .gap(px(2.))
                .child(semibold("集合版本历史", 12., t.text))
                .child(normal(
                    format!(
                        "共 {} 个本地快照 · 每个集合保留最近 20 个 · 保存 / 导入 / 同步修改时自动记录",
                        versions.len()
                    ),
                    10.3,
                    t.text_faint,
                )),
        )
        .child(
            button(&t, BtnKind::Secondary, Some(Ic::Save), "快照当前版本", 30., false)
                .id("collection-version-snapshot")
                .on_click(cx.listener(|this, _, _, cx| this.snapshot_collection_version(cx))),
        );

    let mut pane = col()
        .px(px(16.))
        .pt(px(4.))
        .gap(px(8.))
        .child(header);

    if let Some((ok, message)) = &app.collection_version_feedback {
        let (fg, bg, ic) = if *ok {
            (t.ok_text, t.ok_soft, Ic::Check)
        } else {
            (t.danger_text, t.danger_soft, Ic::Alert)
        };
        pane = pane.child(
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
                        .child(normal(message.clone(), 10.5, fg)),
                ),
        );
    }

    let mut list_col = col()
        .id("collection-versions-scroll")
        .w(px(232.))
        .flex_none()
        .h(px(240.))
        .overflow_y_scroll()
        .gap(px(5.));
    if versions.is_empty() {
        list_col = list_col.child(
            row()
                .h(px(120.))
                .justify_center()
                .child(normal("暂无版本快照", 11., t.text_faint)),
        );
    } else {
        for version in &versions {
            let vid = version.id.clone();
            let active = selected_id.as_deref() == Some(version.id.as_str());
            let is_current = current.is_some_and(|c| c == &version.collection);
            let base = col()
                .id(SharedString::from(format!(
                    "collection-version-row-{}",
                    version.id
                )))
                .w_full()
                .px(px(8.))
                .py(px(7.))
                .gap(px(3.))
                .rounded(px(8.))
                .border_1()
                .cursor_pointer()
                .on_click(
                    cx.listener(move |this, _, _, cx| this.select_collection_version(&vid, cx)),
                );
            let row_el = if active {
                base.bg(t.accent_soft).border_color(t.accent_line)
            } else {
                base.bg(t.panel_2)
                    .border_color(t.line)
                    .hover(move |s| s.bg(t.bg_2))
            };
            let mut title_row = row()
                .items_center()
                .gap(px(5.))
                .child(semibold(version.label.clone(), 11., t.text))
                .child(div().flex_1());
            if is_current {
                title_row = title_row.child(tag(&t, t.ok_text, t.ok_soft, "当前"));
            }
            list_col = list_col.child(
                row_el
                    .child(title_row)
                    .child(normal(version.created_at.clone(), 9.8, t.text_faint))
                    .child(normal(
                        format!(
                            "{} 请求 · {} 文件夹",
                            version.collection.requests.len(),
                            version.collection.folders.len()
                        ),
                        9.8,
                        t.text_faint,
                    )),
            );
        }
    }

    let mut detail = col()
        .flex_1()
        .min_w(px(0.))
        .h(px(240.))
        .gap(px(6.));
    match selected {
        None => {
            detail = detail.child(
                row()
                    .h(px(220.))
                    .justify_center()
                    .child(normal(
                        "选择左侧历史版本查看与当前集合的字段级差异",
                        11.,
                        t.text_faint,
                    )),
            );
        }
        Some(version) => {
            let same = current.is_some_and(|c| c == &version.collection);
            let version_id = version.id.clone();
            let action: AnyElement = if same {
                tag(&t, t.ok_text, t.ok_soft, "当前内容").into_any_element()
            } else {
                button(&t, BtnKind::Secondary, Some(Ic::History), "恢复此版本", 28., false)
                    .id("collection-version-restore")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.restore_collection_version(&version_id, window, cx);
                    }))
                    .into_any_element()
            };
            detail = detail.child(
                row()
                    .justify_between()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        col()
                            .gap(px(2.))
                            .child(semibold(
                                format!("版本 · {}", version.created_at),
                                11.5,
                                t.text,
                            ))
                            .child(normal(
                                if same {
                                    "与当前集合内容完全一致".to_string()
                                } else {
                                    format!("与当前集合共有 {} 处字段级差异（敏感值已掩码）", diff.len())
                                },
                                10.,
                                t.text_faint,
                            )),
                    )
                    .child(action),
            );
            let mut diff_list = col()
                .id("collection-version-diff-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .gap(px(5.));
            if same {
                diff_list = diff_list.child(
                    row()
                        .h(px(150.))
                        .justify_center()
                        .child(normal(
                            "该版本与当前集合没有差异，可直接恢复或继续编辑当前集合。",
                            11.,
                            t.text_faint,
                        )),
                );
            } else {
                for entry in diff.iter().take(80) {
                    let (kind_label, kind_color, kind_bg) = match entry.kind {
                        "本地独有" => ("当前新增", t.ok_text, t.ok_soft),
                        "远端独有" => ("版本独有", t.warn_text, t.warn_soft),
                        _ => ("字段不同", t.accent_text, t.accent_soft),
                    };
                    diff_list = diff_list.child(
                        col()
                            .gap(px(2.))
                            .child(
                                row()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(tag(&t, kind_color, kind_bg, kind_label))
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
                                            .child(paragraph(
                                                format!("当前：{}", entry.local),
                                                10.5,
                                                t.text_2,
                                            )),
                                    )
                                    .child(icon(Ic::Swap, t.text_faint, 11.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .child(paragraph(
                                                format!("该版本：{}", entry.remote),
                                                10.5,
                                                t.text_2,
                                            )),
                                    ),
                            ),
                    );
                }
                if diff.len() > 80 {
                    diff_list = diff_list.child(normal(
                        format!("仅展示前 80 处，共 {} 处字段级差异…", diff.len()),
                        10.,
                        t.text_faint,
                    ));
                }
            }
            detail = detail.child(diff_list);
        }
    }
    pane.child(row().gap(px(10.)).child(list_col).child(detail))
        .into_any_element()
}

/// Scope tab inside the env quick viewer (ENV-13): active environment vs globals.
fn env_scope_tab(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    label: String,
    active: bool,
    show_globals: bool,
) -> AnyElement {
    let t = *t;
    let base = row()
        .id(id)
        .h(px(25.))
        .px(px(8.))
        .gap(px(4.))
        .items_center()
        .rounded(px(6.))
        .border_1()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_env_menu_show_globals(show_globals, cx);
        }));
    let el = if active {
        base.bg(t.accent_soft)
            .border_color(t.accent_line)
            .child(icon(Ic::Check, t.accent_text, 10.))
            .child(semibold(label, 10.5, t.accent_text))
    } else {
        base.bg(t.input)
            .border_color(t.line)
            .hover(move |s| s.bg(t.panel_2))
            .child(normal(label, 10.5, t.text_muted))
    };
    el.into_any_element()
}

/// Top-bar environment quick switcher + current variable value viewer
/// (ENV-09) with an active-environment / Global Variables scope switch (ENV-13).
/// Anchored under the environment selector in the tab strip.
pub fn env_menu_overlay(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let env_name = app.active_env_name();
    let reveal = app.env_menu_reveal;

    let mut env_list = col().w_full().gap(px(2.));
    for (idx, env) in app.environments.iter().enumerate() {
        let active = env.id == app.active_environment;
        let (enabled, total) = environment_variable_counts(env);
        let env_id = env.id.clone();
        let mut item = row()
            .id(SharedString::from(format!("env-menu-item-{idx}")))
            .h(px(36.))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.switch_environment(env_id.clone(), window, cx);
            }))
            .child(icon(
                if active { Ic::Check } else { Ic::Globe },
                if active { t.accent_text } else { t.text_muted },
                12.,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(
                        if active {
                            raw_semibold(env.name.clone(), 12., t.accent_text)
                        } else {
                            raw_normal(env.name.clone(), 12., t.text_2)
                        }
                        .truncate(),
                    ),
            )
            .child(normal(
                format!("{enabled} 启用 · {total} 个"),
                10.5,
                if active { t.accent_text } else { t.text_faint },
            ));
        if active {
            item = item.bg(t.accent_soft);
        }
        env_list = env_list.child(item);
    }

    let show_globals = app.env_menu_show_globals;
    let env_vars = app.quick_viewer_variables(false, cx);
    let global_vars = app.quick_viewer_variables(true, cx);
    let env_counts = variable_counts(&env_vars);
    let global_counts = variable_counts(&global_vars);
    let viewer_vars = if show_globals { global_vars } else { env_vars };
    let variables = viewer_vars.as_slice();

    let mut var_list = col().w_full().gap(px(1.));
    let mut shown_vars = 0usize;
    for (idx, v) in variables.iter().enumerate() {
        let key = v.key.trim();
        if key.is_empty() {
            continue;
        }
        shown_vars += 1;
        let value_text = env_viewer_value(&v.value, v.secret, reveal);
        let key_color = if v.enabled { t.text } else { t.text_faint };
        let value_color = if !v.enabled {
            t.text_faint
        } else if v.secret && !reveal {
            t.text_muted
        } else {
            t.text_2
        };
        let mut item = row()
            .id(SharedString::from(format!("env-menu-var-{idx}")))
            .h(px(30.))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .rounded(px(6.))
            .child(
                div()
                    .flex_none()
                    .w(px(112.))
                    .overflow_hidden()
                    .child(mono(key.to_string(), 11., key_color, FontWeight::SEMIBOLD).truncate()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .child(mono(value_text, 11., value_color, FontWeight::NORMAL).truncate()),
            );
        if v.secret {
            item = item.child(tag(&t, t.warn_text, t.warn_soft, "Secret"));
        }
        if !v.enabled {
            item = item.child(tag(&t, t.text_faint, t.input, "已禁用"));
        }
        var_list = var_list.child(item);
    }
    if shown_vars == 0 {
        var_list = var_list.child(
            row()
                .px(px(8.))
                .py(px(14.))
                .justify_center()
                .child(normal(
                    if show_globals {
                        "暂无全局变量，可点击右上角「编辑全局变量」添加"
                    } else {
                        "当前环境暂无变量，可前往环境页添加"
                    },
                    11.,
                    t.text_faint,
                )),
        );
    }

    let reveal_button = if reveal {
        row()
            .h(px(24.))
            .px(px(7.))
            .gap(px(4.))
            .items_center()
            .rounded(px(6.))
            .bg(t.warn_soft)
            .border_1()
            .border_color(t.line)
            .child(icon(Ic::EyeOff, t.warn_text, 11.))
            .child(semibold("隐藏 Secret", 10., t.warn_text))
    } else {
        row()
            .h(px(24.))
            .px(px(7.))
            .gap(px(4.))
            .items_center()
            .rounded(px(6.))
            .bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(icon(Ic::Eye, t.text_muted, 11.))
            .child(normal("显示 Secret", 10., t.text_muted))
    };

    let header_action: AnyElement = if show_globals {
        div()
            .id("env-menu-edit-globals")
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_env_menu = false;
                this.go(View::Main(MainScreen::Environment), cx);
                this.switch_to_globals(window, cx);
            }))
            .child(normal("编辑全局变量", 10.5, t.accent_text))
            .into_any_element()
    } else {
        div()
            .id("env-menu-manage")
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_env_menu = false;
                this.go(View::Main(MainScreen::Environment), cx);
            }))
            .child(normal("管理环境", 10.5, t.accent_text))
            .into_any_element()
    };

    let panel = col()
        .id("env-menu-panel")
        .absolute()
        .top(px(86.))
        .right(px(18.))
        .w(px(420.))
        .rounded(px(12.))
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
        .child(
            row()
                .justify_between()
                .items_center()
                .px(px(12.))
                .pt(px(11.))
                .pb(px(8.))
                .gap(px(8.))
                .child(
                    row()
                        .gap(px(9.))
                        .items_center()
                        .child(icon_box(Ic::Globe, t.accent_text, 14., 28., 8., t.accent_soft))
                        .child(
                            col()
                                .gap(px(1.))
                                .child(semibold("快速切换环境", 12.5, t.text))
                                .child(normal(format!("当前：{env_name}"), 10.5, t.text_muted)),
                        ),
                )
                .child(
                    row()
                        .gap(px(4.))
                        .items_center()
                        .child(header_action)
                        .child(
                            div()
                                .id("env-menu-close")
                                .rounded(px(6.))
                                .cursor_pointer()
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.close_env_menu(cx)),
                                )
                                .child(icon_btn(Ic::Close, t.text_muted, 11., 24., t.panel_2)),
                        ),
                ),
        )
        .child(
            row()
                .justify_between()
                .items_center()
                .px(px(14.))
                .pt(px(2.))
                .pb(px(5.))
                .child(section_label(
                    &format!("环境 · {}", app.environments.len()),
                    t.text_faint,
                ))
                .child(normal("点击切换", 10., t.text_faint)),
        )
        .child(
            div()
                .id("env-menu-env-scroll")
                .max_h(px(168.))
                .overflow_y_scroll()
                .px(px(6.))
                .pb(px(4.))
                .child(env_list),
        )
        .child(hline(&t))
        .child(
            row()
                .justify_between()
                .items_center()
                .px(px(12.))
                .pt(px(9.))
                .pb(px(6.))
                .gap(px(8.))
                .child(
                    row()
                        .gap(px(4.))
                        .items_center()
                        .child(env_scope_tab(
                            &t,
                            cx,
                            "env-menu-tab-env",
                            format!("环境变量 {}/{}", env_counts.0, env_counts.1),
                            !show_globals,
                            false,
                        ))
                        .child(env_scope_tab(
                            &t,
                            cx,
                            "env-menu-tab-globals",
                            format!("全局变量 {}/{}", global_counts.0, global_counts.1),
                            show_globals,
                            true,
                        )),
                )
                .child(
                    div()
                        .id("env-menu-reveal")
                        .rounded(px(6.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_env_menu_reveal(cx)))
                        .child(reveal_button),
                ),
        )
        .child(
            div()
                .id("env-menu-var-scroll")
                .max_h(px(282.))
                .overflow_y_scroll()
                .px(px(6.))
                .pb(px(4.))
                .child(var_list),
        )
        .child(hline(&t))
        .child(
            row()
                .justify_between()
                .items_center()
                .px(px(12.))
                .pt(px(7.))
                .pb(px(9.))
                .child(normal(
                    if show_globals {
                        "全局变量在所有环境可用，同名会被集合 / 环境覆盖"
                    } else {
                        "生效顺序：全局 < 集合 < 当前环境"
                    },
                    10.,
                    t.text_faint,
                ))
                .child(normal("Esc 关闭", 10., t.text_faint)),
        );

    div()
        .id("env-menu-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_env_menu(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_env_menu(cx)),
        )
        .child(panel)
        .into_any_element()
}

/// Floating popover for response viewer preferences (RES-17): soft wrap,
/// font size and Pretty JSON indentation width.
pub fn response_view_overlay(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let view = &app.response_view;
    let font_chip = |size: u32| -> AnyElement {
        let active = view.font_size == size;
        let base = row()
            .id(SharedString::from(format!("resp-font-{size}")))
            .h(px(26.))
            .px(px(9.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_response_font_size(size, cx)),
            );
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(semibold(format!("{size}px"), 11., t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(format!("{size}px"), 11., t.text_muted))
        };
        el.into_any_element()
    };
    let indent_chip = |width: u32, label: &'static str| -> AnyElement {
        let active = view.indent_width == width;
        let base = row()
            .id(SharedString::from(format!("resp-indent-{width}")))
            .h(px(26.))
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_response_indent_width(width, cx)),
            );
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(semibold(label, 11., t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(label, 11., t.text_muted))
        };
        el.into_any_element()
    };
    let line_height_chip = |percent: u32| -> AnyElement {
        let active = view.line_height_percent == percent;
        let base = row()
            .id(SharedString::from(format!("resp-lineheight-{percent}")))
            .h(px(26.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_response_line_height(percent, cx)),
            );
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(semibold(format!("{percent}%"), 10.5, t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(format!("{percent}%"), 10.5, t.text_muted))
        };
        el.into_any_element()
    };
    let family_chip = |id: &'static str, label: &'static str| -> AnyElement {
        let active = view.font_family == id;
        let base = row()
            .id(SharedString::from(format!("resp-font-family-{id}")))
            .h(px(26.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_response_font_family(id, cx)
            }));
        let el = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(semibold(label, 10.5, t.accent_text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(label, 10.5, t.text_muted))
        };
        el.into_any_element()
    };
    let auto_el = if view.auto_view_mode {
        row()
            .h(px(24.))
            .px(px(9.))
            .gap(px(4.))
            .rounded(px(12.))
            .bg(t.accent_soft)
            .border_1()
            .border_color(t.accent_line)
            .child(icon(Ic::Check, t.accent_text, 10.))
            .child(semibold("开启", 10.5, t.accent_text))
    } else {
        row()
            .h(px(24.))
            .px(px(9.))
            .gap(px(4.))
            .rounded(px(12.))
            .bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(normal("关闭", 10.5, t.text_muted))
    };
    let wrap_el = if view.wrap_lines {
        row()
            .h(px(24.))
            .px(px(9.))
            .gap(px(4.))
            .rounded(px(12.))
            .bg(t.accent_soft)
            .border_1()
            .border_color(t.accent_line)
            .child(icon(Ic::Check, t.accent_text, 10.))
            .child(semibold("开启", 10.5, t.accent_text))
    } else {
        row()
            .h(px(24.))
            .px(px(9.))
            .gap(px(4.))
            .rounded(px(12.))
            .bg(t.input)
            .border_1()
            .border_color(t.line)
            .child(normal("关闭", 10.5, t.text_muted))
    };
    let mut line_height_row = row().gap(px(5.));
    for percent in crate::app::RESPONSE_LINE_HEIGHT_OPTIONS {
        line_height_row = line_height_row.child(line_height_chip(percent));
    }
    let mut family_row = row().flex_wrap().gap(px(5.));
    for (id, label) in crate::app::RESPONSE_FONT_FAMILIES {
        family_row = family_row.child(family_chip(id, label));
    }
    let panel = col()
        .absolute()
        .top(px(420.))
        .right(px(36.))
        .w(px(318.))
        .p(px(12.))
        .gap(px(10.))
        .rounded(px(10.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .child(
            row()
                .justify_between()
                .items_center()
                .child(semibold("响应视图设置", 12., t.text))
                .child(
                    div()
                        .id("resp-view-close")
                        .rounded(px(6.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.close_response_view_panel(cx)))
                        .child(icon_btn(Ic::Close, t.text_muted, 11., 22., t.panel_2)),
                ),
        )
        .child(
            row()
                .justify_between()
                .items_center()
                .child(normal("自动换行", 11.5, t.text_2))
                .child(
                    div()
                        .id("resp-wrap-toggle")
                        .rounded(px(12.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_response_wrap(cx)))
                        .child(wrap_el),
                ),
        )
        .child(
            col()
                .gap(px(5.))
                .child(normal("字体大小", 11.5, t.text_2))
                .child(
                    row()
                        .gap(px(5.))
                        .child(font_chip(11))
                        .child(font_chip(12))
                        .child(font_chip(13))
                        .child(font_chip(14)),
                ),
        )
        .child(
            col()
                .gap(px(5.))
                .child(normal("Pretty JSON 缩进", 11.5, t.text_2))
                .child(
                    row()
                        .gap(px(5.))
                        .child(indent_chip(2, "2 空格"))
                        .child(indent_chip(4, "4 空格")),
                ),
        )
        .child(
            col()
                .gap(px(5.))
                .child(normal("代码行高", 11.5, t.text_2))
                .child(line_height_row),
        )
        .child(
            col()
                .gap(px(5.))
                .child(normal("等宽字体", 11.5, t.text_2))
                .child(family_row),
        )
        .child(
            row()
                .justify_between()
                .items_center()
                .child(normal("按内容类型自动切换视图", 11.5, t.text_2))
                .child(
                    div()
                        .id("resp-auto-view-toggle")
                        .rounded(px(12.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_response_auto_view(cx)))
                        .child(auto_el),
                ),
        )
        .child(
            row()
                .justify_between()
                .items_center()
                .child(normal("作用于响应代码区", 10., t.text_faint))
                .child(
                    div()
                        .id("resp-view-reset")
                        .cursor_pointer()
                        .rounded(px(6.))
                        .on_click(cx.listener(|this, _, _, cx| this.reset_response_view(cx)))
                        .child(normal("恢复默认", 10.5, t.accent_text)),
                ),
        );

    div()
        .id("response-view-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_response_view_panel(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_response_view_panel(cx)),
        )
        .child(panel)
        .into_any_element()
}

/// Dropdown list of every open tab, reachable from the tab strip overflow
/// button (COL-07). Shows the active tab and an unsaved dot for dirty tabs.
pub fn tab_menu_overlay(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let mut list = col().w_full();
    for (idx, id) in app.open_tabs.iter().enumerate() {
        let Some(req) = app.find_request(id) else {
            continue;
        };
        let active = app.active_request.as_deref() == Some(id.as_str());
        let dirty = active && app.dirty;
        let core = CoreMethod::from_name(&req.method).unwrap_or(CoreMethod::Get);
        let m = ui_method(core);
        let open_id = id.clone();
        let item = row()
            .id(SharedString::from(format!("tab-menu-item-{idx}")))
            .h(px(32.))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(7.))
            .items_center()
            .cursor_pointer()
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_tab_menu = false;
                this.open_request(open_id.clone(), window, cx);
            }))
            .child(method_tag(&t, m, 16., 32., 8.5))
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    if active {
                        raw_semibold(req.name.clone(), 12., t.text)
                    } else {
                        raw_normal(req.name.clone(), 12., t.text_2)
                    }
                    .truncate(),
                ),
            );
        let item = if dirty {
            item.child(dot(6., t.warn))
        } else if active {
            item.child(icon(Ic::Check, t.accent_text, 11.))
        } else {
            item
        };
        let item = if active { item.bg(t.sel) } else { item };
        list = list.child(item);
    }
    let panel = col()
        .absolute()
        .top(px(86.))
        .right(px(186.))
        .w(px(300.))
        .p(px(6.))
        .gap(px(2.))
        .rounded(px(10.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|_, _, _, cx| cx.stop_propagation()),
        )
        .child(
            row()
                .px(px(8.))
                .py(px(6.))
                .justify_between()
                .child(semibold("已打开的标签", 11.5, t.text_2))
                .child(normal(format!("{} 个", app.open_tabs.len()), 10.5, t.text_faint)),
        )
        .child(
            div()
                .id("tab-menu-scroll")
                .max_h(px(400.))
                .overflow_y_scroll()
                .child(list),
        );
    div()
        .id("tab-menu-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_tab_menu(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_tab_menu(cx)),
        )
        .child(panel)
        .into_any_element()
}

/// Confirmation modal shown before switching / closing a dirty tab (COL-08).
pub fn unsaved_prompt_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let request_name = app
        .active_request_names()
        .map(|(_, name)| name)
        .unwrap_or_else(|| "当前请求".to_string());
    let action_text = match &app.pending_action {
        Some(PendingAction::CloseTab(_)) => "关闭标签",
        Some(PendingAction::RestoreHistory(_)) => "从历史恢复内容",
        Some(PendingAction::CloseOtherTabs(_)) => "关闭其他标签",
        Some(PendingAction::CloseAllTabs) => "关闭全部标签",
        _ => "切换请求",
    };
    let detail = format!("请求「{request_name}」有未保存的更改。{action_text}前要先保存吗？");
    let panel = col()
        .w(px(460.))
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
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .px(px(16.))
                .pt(px(16.))
                .pb(px(10.))
                .child(icon_box(Ic::Alert, t.warn_text, 16., 32., 9., t.warn_soft))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(bold("未保存的更改", 14., t.text))
                        .child(paragraph(detail, 11.5, t.text_muted)),
                ),
        )
        .child(
            row()
                .mx(px(16.))
                .mb(px(10.))
                .items_start()
                .gap(px(6.))
                .child(icon(Ic::Info, t.text_faint, 11.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "保存会把当前编辑写入本地并继续；不保存会恢复上次保存的内容；取消则留在当前请求。",
                        10.5,
                        t.text_faint,
                    )),
                ),
        )
        .child(
            row()
                .justify_end()
                .gap(px(8.))
                .px(px(16.))
                .pt(px(4.))
                .pb(px(14.))
                .child(
                    button(&t, BtnKind::Secondary, None, "取消", 32., false)
                        .id("unsaved-cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_unsaved(cx))),
                )
                .child(
                    button(&t, BtnKind::Secondary, None, "不保存", 32., false)
                        .id("unsaved-discard")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.resolve_unsaved(UnsavedChoice::Discard, window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Check), "保存并继续", 32., false)
                        .id("unsaved-save")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.resolve_unsaved(UnsavedChoice::Save, window, cx)
                        })),
                ),
        );
    div()
        .id("unsaved-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.cancel_unsaved(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.cancel_unsaved(cx)),
        )
        .child(panel)
        .into_any_element()
}

/// Modal listing soft-deleted requests / folders / collections (COL-12).
pub fn trash_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Trash, t.warn_text, 16., 32., 9., t.warn_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(bold("回收站", 14., t.text))
                                .child(count_badge(&t, &app.trash.len().to_string())),
                        )
                        .child(normal(
                            "删除的请求、文件夹与集合会先保留在这里，可随时恢复",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("trash-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_trash(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let feedback: Option<AnyElement> = app.trash_feedback.as_ref().map(|(ok, message)| {
        let (fg, bg, border, ic) = if *ok {
            (t.ok_text, t.ok_soft, alpha_hex(0x34d399, 0.28), Ic::Check)
        } else {
            (t.danger_text, t.danger_soft, alpha_hex(0xf87171, 0.28), Ic::Alert)
        };
        row()
            .mx(px(16.))
            .mb(px(10.))
            .px(px(10.))
            .py(px(8.))
            .gap(px(7.))
            .rounded(px(8.))
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(icon(ic, fg, 13.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(paragraph(message.clone(), 11., fg)),
            )
            .into_any_element()
    });

    let body: AnyElement = if app.trash.is_empty() {
        col()
            .h(px(200.))
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(icon_box(Ic::Trash, t.text_faint, 22., 48., 12., t.panel_2))
            .child(semibold("回收站为空", 12.5, t.text_2))
            .child(normal(
                "删除请求、文件夹或集合后，它们会出现在这里",
                11.,
                t.text_faint,
            ))
            .into_any_element()
    } else {
        let list_h = ((app.trash.len() as f32) * 78.0 + 8.0).clamp(120., 360.);
        let mut list = col().py(px(4.));
        for (idx, entry) in app.trash.iter().enumerate() {
            let (ic, fg, bg) = match entry.kind {
                TrashKind::Request => (Ic::File, t.text_muted, t.panel_2),
                TrashKind::Folder => (Ic::Folder, t.accent_text, t.accent_soft),
                TrashKind::Collection => (Ic::Layers, t.accent_text, t.accent_soft),
            };
            let detail = match entry.kind {
                TrashKind::Request => {
                    format!("来自 {} · 删除于 {}", entry.origin, entry.deleted_at)
                }
                TrashKind::Folder => format!(
                    "来自 {} · {} 个文件夹、{} 个请求 · 删除于 {}",
                    entry.origin,
                    entry.folders.len(),
                    entry.requests.len(),
                    entry.deleted_at
                ),
                TrashKind::Collection => {
                    let (requests, folders) = entry
                        .collection
                        .as_ref()
                        .map(|c| (c.requests.len(), c.folders.len()))
                        .unwrap_or((0, 0));
                    format!(
                        "{} 个请求、{} 个文件夹 · 删除于 {}",
                        requests, folders, entry.deleted_at
                    )
                }
            };
            let restore_id = SharedString::from(format!("trash-restore-{idx}"));
            let purge_id = SharedString::from(format!("trash-delete-{idx}"));
            list = list.child(
                row()
                    .h(px(74.))
                    .mx(px(8.))
                    .px(px(8.))
                    .gap(px(10.))
                    .rounded(px(8.))
                    .hover(move |s| s.bg(t.panel_2))
                    .border_b_1()
                    .border_color(t.line)
                    .child(icon_box(ic, fg, 14., 30., 8., bg))
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(3.))
                            .child(
                                row()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .min_w(px(0.))
                                            .overflow_hidden()
                                            .child(
                                                raw_semibold(entry.name.clone(), 12., t.text)
                                                    .truncate(),
                                            ),
                                    )
                                    .child(pill(&t, Tone::Neutral, None, entry.kind.label())),
                            )
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .overflow_hidden()
                                    .child(normal(detail, 10.5, t.text_muted).truncate()),
                            ),
                    )
                    .child(
                        button(&t, BtnKind::Soft, Some(Ic::Refresh), "恢复", 28., true)
                            .id(restore_id)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.restore_trash_entry(idx, cx)
                            })),
                    )
                    .child(
                        button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "永久删除", 28., true)
                            .id(purge_id)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.permanently_delete_trash_entry(idx, cx)
                            })),
                    ),
            );
        }
        div()
            .h(px(list_h))
            .mx(px(8.))
            .child(
                div()
                    .id("trash-list-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .child(list),
            )
            .into_any_element()
    };

    let mut footer_actions = row().gap(px(8.));
    if !app.trash.is_empty() {
        footer_actions = footer_actions.child(
            button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "清空回收站", 32., false)
                .id("trash-empty")
                .on_click(cx.listener(|this, _, _, cx| this.empty_trash(cx))),
        );
    }
    footer_actions = footer_actions.child(
        button(&t, BtnKind::Secondary, None, "关闭", 32., false)
            .id("trash-close")
            .on_click(cx.listener(|this, _, _, cx| this.close_trash(cx))),
    );
    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "恢复会把条目放回原集合（原文件夹已不存在时回到集合根目录）；永久删除后无法恢复。",
                10.5,
                t.text_faint,
            )),
        )
        .child(footer_actions);

    let panel = col()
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
        .child(header);
    let panel = if let Some(feedback) = feedback {
        panel.child(feedback)
    } else {
        panel
    };
    let panel = panel.child(body).child(footer);

    div()
        .id("trash-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_trash(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_trash(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}

/// Modal selecting the manual response decoding charset (RES-18).
pub fn charset_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let current_key = app.response_charset_override.as_deref().unwrap_or("auto");
    let auto_charset = match &app.response {
        ResponseState::Success(data) => data.charset.clone(),
        _ => "UTF-8".to_string(),
    };
    let subtitle = if app.response_charset_override.is_some() {
        format!(
            "当前手动解码：{}（选择「自动」恢复按 Content-Type 解码）",
            charset_key_label(current_key)
        )
    } else {
        format!("当前自动解码：{auto_charset}（Content-Type charset / BOM / UTF-8）")
    };
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Globe, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("响应解码字符集", 14., t.text))
                        .child(
                            div()
                                .max_w(px(340.))
                                .child(normal(subtitle, 11., t.text_muted)),
                        ),
                ),
        )
        .child(
            div()
                .id("charset-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_charset_menu(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let mut list = col().px(px(12.)).pb(px(10.)).gap(px(2.));
    for (key, label) in RESPONSE_CHARSET_OPTIONS {
        let active = key == current_key;
        let select_key = if key == "auto" {
            None
        } else {
            Some(key.to_string())
        };
        let mut option = row()
            .id(SharedString::from(format!("charset-opt-{key}")))
            .h(px(34.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(7.))
            .cursor_pointer()
            .bg(if active {
                t.accent_soft
            } else {
                rgba(0x00000000)
            })
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_response_charset(select_key.clone(), cx)
            }))
            .child(icon(
                if active { Ic::Check } else { Ic::Globe },
                if active { t.accent_text } else { t.text_faint },
                12.,
            ))
            .child(normal(label, 12., if active { t.text } else { t.text_2 }));
        if key == "auto" {
            option = option
                .child(div().flex_1())
                .child(normal(format!("解析为 {auto_charset}"), 10.5, t.text_faint));
        }
        list = list.child(option);
    }

    let footer = row()
        .justify_between()
        .gap(px(10.))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "手动切换仅重新解码当前响应；若字节与所选编码不符会显示替换字符并提示，原始字节仍可在 Hex 查看。",
                10.5,
                t.text_faint,
            )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "关闭", 32., false)
                .id("charset-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_charset_menu(cx))),
        );

    let panel = col()
        .w(px(460.))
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
        .child(list)
        .child(footer);

    div()
        .id("charset-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_charset_menu(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_charset_menu(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}

fn snapshot_preview(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars).collect();
        out.push_str("\n…（预览已截断）");
        out
    }
}

fn snapshot_section(t: &Tokens, title: &'static str, content: &str) -> AnyElement {
    col()
        .w_full()
        .min_w(px(0.))
        .gap(px(5.))
        .child(semibold(title, 11., t.text_2))
        .child(
            div()
                .w_full()
                .min_w(px(0.))
                .p(px(9.))
                .rounded(px(8.))
                .bg(t.code_bg)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(
                    paragraph(content.to_string(), 11., t.code_fg)
                        .font_family(mono_family())
                        .w_full()
                        .min_w(px(0.))
                        .line_height(relative(1.45)),
                ),
        )
        .into_any_element()
}

/// Modal listing saved request / response snapshots (RES-16).
pub fn snapshots_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let selected = app
        .snapshots
        .iter()
        .find(|s| app.selected_snapshot.as_deref() == Some(s.id.as_str()))
        .or_else(|| app.snapshots.first());

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Camera, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("请求 / 响应快照", 14., t.text))
                        .child(normal(
                            format!(
                                "已保存 {} / {} 个快照 · 选择左侧快照查看当时的请求与响应",
                                app.snapshots.len(),
                                apilogue_storage::MAX_SNAPSHOTS
                            ),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("snapshots-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_snapshots(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let list_inner: AnyElement = if app.snapshots.is_empty() {
        col()
            .w_full()
            .h(px(480.))
            .items_center()
            .justify_center()
            .gap(px(8.))
            .px(px(12.))
            .child(icon_box(Ic::Camera, t.text_faint, 20., 44., 12., t.panel_2))
            .child(semibold("暂无快照", 12., t.text_2))
            .child(
                div().w(px(210.)).child(paragraph(
                    "发送请求成功后，点击响应工具栏相机图标保存当次请求与响应快照。",
                    10.5,
                    t.text_faint,
                )),
            )
            .into_any_element()
    } else {
        let mut rows = col().py(px(6.)).gap(px(2.));
        for snap in &app.snapshots {
            let active = selected.is_some_and(|s| s.id == snap.id);
            let id_select = snap.id.clone();
            let id_delete = snap.id.clone();
            let method = CoreMethod::from_name(&snap.request.method)
                .map(ui_method)
                .unwrap_or(Method::Post);
            let meta = format!(
                "{} · {} · {}",
                snap.response.status,
                human_size(snap.response.body_bytes_len),
                snap.saved_at
            );
            let snippet: String = snap
                .response
                .body_text
                .chars()
                .take(30)
                .collect::<String>()
                .replace('\n', " ")
                .replace('\r', " ");
            let mut info = col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(raw_semibold(snap.name.clone(), 11.5, t.text).truncate())
                .child(
                    div().min_w(px(0.)).overflow_hidden().child(
                        normal(
                            format!("{} {}", snap.request.method, snap.request.url),
                            10.,
                            t.text_faint,
                        )
                        .truncate(),
                    ),
                )
                .child(normal(meta, 9.5, t.text_faint));
            if !snippet.trim().is_empty() {
                info = info.child(
                    div().min_w(px(0.)).overflow_hidden().child(
                        normal(format!("“{snippet}”"), 9.5, t.text_faint).truncate(),
                    ),
                );
            }
            rows = rows.child(
                row()
                    .mx(px(6.))
                    .px(px(8.))
                    .py(px(6.))
                    .gap(px(7.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if active {
                        t.accent_line
                    } else {
                        rgba(0x00000000)
                    })
                    .bg(if active {
                        t.accent_soft
                    } else {
                        rgba(0x00000000)
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("snapshot-item-{}", snap.id)))
                            .flex()
                            .flex_1()
                            .min_w(px(0.))
                            .items_center()
                            .gap(px(7.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_snapshot(id_select.clone(), cx)
                            }))
                            .child(method_tag(&t, method, 16., 32., 8.))
                            .child(info),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("snapshot-del-{}", snap.id)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.delete_snapshot(&id_delete, cx)
                            }))
                            .child(icon_btn(Ic::Trash, t.text_faint, 11., 22., t.panel_2)),
                    ),
            );
        }
        rows.into_any_element()
    };

    let list_scroll = div()
        .id("snapshot-list-scroll")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scroll()
        .child(list_inner);

    let detail: AnyElement = match selected {
        None => col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(icon(Ic::Camera, t.text_faint, 18.))
            .child(normal("在左侧选择一个快照查看详情", 11.5, t.text_faint))
            .into_any_element(),
        Some(snap) => {
            let req = &snap.request;
            let resp = &snap.response;
            let method = CoreMethod::from_name(&req.method)
                .map(ui_method)
                .unwrap_or(Method::Post);
            let mut status_label = resp.status.to_string();
            if !resp.status_text.trim().is_empty() {
                status_label.push(' ');
                status_label.push_str(resp.status_text.trim());
            }
            let status_pill = pill(&t, status_tone(resp.status), None, status_label);
            let req_headers = if req.headers_text.trim().is_empty() {
                "（无 Headers）".to_string()
            } else {
                req.headers_text.clone()
            };
            let req_body = if req.body_text.trim().is_empty() {
                "（无请求体）".to_string()
            } else {
                snapshot_preview(&req.body_text, 4000)
            };
            let resp_headers = if resp.headers.is_empty() {
                "（无响应头）".to_string()
            } else {
                resp.headers
                    .iter()
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let mut resp_body = if resp.body_text.is_empty() {
                "（空响应体）".to_string()
            } else {
                snapshot_preview(&resp.body_text, 12000)
            };
            if resp.body_clipped {
                resp_body.push_str(&format!(
                    "\n… 快照仅保留前 {} 字符（完整响应 {} 字节）",
                    SNAPSHOT_MAX_BODY_CHARS,
                    human_size(resp.body_bytes_len)
                ));
            }
            let size_meta = if !resp.encodings.is_empty()
                && resp.wire_bytes_len != resp.body_bytes_len
            {
                format!(
                    "{} · {} → {} · {}",
                    resp.encodings.join("+").to_ascii_uppercase(),
                    human_size(resp.wire_bytes_len),
                    human_size(resp.body_bytes_len),
                    resp.charset
                )
            } else {
                format!("{} · {}", human_size(resp.body_bytes_len), resp.charset)
            };
            let mut resp_meta_row = row()
                .gap(px(6.))
                .items_center()
                .mt(px(2.))
                .child(semibold("响应", 11.5, t.text_2))
                .child(status_pill)
                .child(normal(format!("{} ms", resp.elapsed_ms), 10.5, t.text_faint))
                .child(normal(size_meta, 10.5, t.text_faint));
            if resp.decode_error {
                resp_meta_row = resp_meta_row.child(pill(
                    &t,
                    Tone::Warn,
                    Some(Ic::Alert),
                    "解码含非法字节",
                ));
            }
            let detail_body = col()
                .w_full()
                .min_w(px(0.))
                .p(px(14.))
                .gap(px(12.))
                .child(
                    row()
                        .gap(px(8.))
                        .items_center()
                        .child(raw_bold(snap.name.clone(), 13., t.text))
                        .child(method_tag(&t, method, 16., 32., 8.))
                        .child(div().flex_1())
                        .child(normal(snap.saved_at.clone(), 10.5, t.text_faint)),
                )
                .child(normal(req.url.clone(), 11.5, t.text_2))
                .child(snapshot_section(&t, "请求 Headers", &req_headers))
                .child(snapshot_section(&t, "请求体", &req_body))
                .child(resp_meta_row)
                .child(snapshot_section(&t, "响应 Headers", &resp_headers))
                .child(snapshot_section(&t, "响应体", &resp_body));
            div()
                .id("snapshot-detail-scroll")
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .child(detail_body)
                .into_any_element()
        }
    };

    let mut actions = row().gap(px(8.));
    actions = actions.child(
        button(&t, BtnKind::Soft, Some(Ic::Diff), "响应对比", 32., false)
            .id("snapshots-compare")
            .on_click(cx.listener(|this, _, _, cx| this.open_compare(cx))),
    );
    if !app.snapshots.is_empty() {
        actions = actions.child(
            button(&t, BtnKind::DangerSoft, Some(Ic::Trash), "清空快照", 32., false)
                .id("snapshots-clear")
                .on_click(cx.listener(|this, _, _, cx| this.clear_snapshots(cx))),
        );
    }
    actions = actions.child(
        button(&t, BtnKind::Secondary, None, "关闭", 32., false)
            .id("snapshots-close")
            .on_click(cx.listener(|this, _, _, cx| this.close_snapshots(cx))),
    );
    let footer = row()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "快照保存当时的请求配置与解码后响应（状态、Headers、Body、耗时）；最多保留 20 个，请求 Auth 凭据在保存时加密。",
                10.5,
                t.text_faint,
            )),
        )
        .child(actions);

    let panel = col()
        .w(px(920.))
        .h(px(600.))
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
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .child(
                    col()
                        .flex_none()
                        .w(px(280.))
                        .h_full()
                        .min_h(px(0.))
                        .border_r_1()
                        .border_color(t.line)
                        .child(list_scroll),
                )
                .child(col().flex_1().min_w(px(0.)).h_full().child(detail)),
        )
        .child(footer);

    div()
        .id("snapshots-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_snapshots(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_snapshots(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}

fn response_field_menu_item(
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
    id: &'static str,
    ic: Ic,
    label: &'static str,
    hint: &'static str,
    kind: ResponseFieldCopy,
) -> AnyElement {
    let t = *t;
    row()
        .id(id)
        .h(px(34.))
        .mx(px(4.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel_2))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.copy_response_field(kind, cx);
            }),
        )
        .child(icon(ic, t.text_muted, 12.))
        .child(normal(label, 11.5, t.text_2))
        .child(div().flex_1())
        .child(normal(hint, 9.5, t.text_faint))
        .into_any_element()
}

/// Right-click JSON field extraction menu in the response body (RES-21).
pub fn response_field_menu_overlay(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(menu) = &app.response_field_menu else {
        return div().into_any_element();
    };
    let panel = col()
        .id("response-field-menu-panel")
        .absolute()
        .left(px(menu.x))
        .top(px(menu.y))
        .w(px(224.))
        .rounded(px(10.))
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
        .child(
            row()
                .px(px(10.))
                .pt(px(8.))
                .pb(px(6.))
                .gap(px(6.))
                .child(icon(Ic::Braces, t.accent_text, 12.))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(1.))
                        .child(normal("JSON 字段提取", 9.5, t.text_faint))
                        .child(
                            div().min_w(px(0.)).overflow_hidden().child(
                                mono(
                                    menu.path.clone(),
                                    11.,
                                    t.syn_key,
                                    FontWeight::SEMIBOLD,
                                )
                                .truncate(),
                            ),
                        ),
                ),
        )
        .child(div().h(px(1.)).mx(px(8.)).bg(t.line))
        .child(response_field_menu_item(
            &t,
            cx,
            "resp-ctx-copy-path",
            Ic::Link,
            "复制 JSONPath",
            "路径",
            ResponseFieldCopy::Path,
        ))
        .child(response_field_menu_item(
            &t,
            cx,
            "resp-ctx-copy-value",
            Ic::Copy,
            "复制字段值",
            "值",
            ResponseFieldCopy::Value,
        ))
        .child(response_field_menu_item(
            &t,
            cx,
            "resp-ctx-copy-fragment",
            Ic::Braces,
            "复制格式化片段",
            "Pretty",
            ResponseFieldCopy::Fragment,
        ))
        .child(div().h(px(5.)));

    div()
        .id("response-field-menu-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_response_field_menu(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_response_field_menu(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    // Keep imports explicit: `use super::*` would pull gpui's `test` macro in.
    use super::{
        body_to_lines, code_line_text, collect_fold_paths, display_code_lines,
        fold_hidden_lines, page_window, visible_source_indices, RESPONSE_PAGE_SIZE,
    };
    use crate::theme::{tokens, ThemeMode};
    use std::collections::BTreeSet;

    #[test]
    fn pretty_json_folds_hide_nested_lines_by_jsonpath() {
        let t = tokens(ThemeMode::Dark);
        let raw = r#"{"user":{"name":"a","tags":["x","y"]},"count":1}"#;
        let (lines, note) = body_to_lines(raw, &t, raw.len(), true);
        assert!(note.is_none());
        assert_eq!(lines.len(), 10);

        let path_line = |path: &str| {
            lines
                .iter()
                .position(|l| l.json.as_ref().is_some_and(|m| m.path == path))
                .unwrap_or_else(|| panic!("missing path {path}"))
        };
        let root = path_line("$");
        let user = path_line("$.user");
        let tags = path_line("$.user.tags");
        assert_eq!(lines[root].fold_end, Some(9));
        assert_eq!(lines[user].fold_end, Some(7));
        assert_eq!(lines[tags].fold_end, Some(6));
        assert!(lines[path_line("$.count")].fold_end.is_none());
        assert_eq!(
            collect_fold_paths(&lines),
            vec!["$".to_string(), "$.user".to_string(), "$.user.tags".to_string()]
        );

        // Collapsing the parent hides all nested children but keeps both
        // opening and matching closing bracket lines visible.
        let mut collapsed = BTreeSet::new();
        collapsed.insert("$.user".to_string());
        let hidden = fold_hidden_lines(&lines, &collapsed);
        assert_eq!(
            hidden,
            vec![false, false, true, true, true, true, true, false, false, false]
        );
        assert_eq!(
            visible_source_indices(&lines, Some(&collapsed)),
            vec![0, 1, 7, 8, 9]
        );

        // Collapsing only the nested array hides its two elements.
        let mut only_tags = BTreeSet::new();
        only_tags.insert("$.user.tags".to_string());
        let hidden = fold_hidden_lines(&lines, &only_tags);
        let visible: Vec<usize> = hidden
            .iter()
            .enumerate()
            .filter(|(_, hidden)| !**hidden)
            .map(|(idx, _)| idx)
            .collect();
        assert_eq!(visible, vec![0, 1, 2, 3, 6, 7, 8, 9]);

        // Raw text / non-JSON views never get fold metadata.
        let (raw_lines, _) = body_to_lines(raw, &t, raw.len(), false);
        assert!(raw_lines.iter().all(|l| l.fold_end.is_none()));
    }

    #[test]
    fn pretty_xml_formats_indents_highlights_and_folds_elements() {
        let t = tokens(ThemeMode::Dark);
        let xml = r#"<?xml version="1.0"?><root><user id="7"><name>A &amp; B</name><tags><tag>x</tag><tag>y</tag></tags></user><empty></empty><img src="a.png"/></root>"#;
        let (lines, note) = body_to_lines(xml, &t, xml.len(), true);
        assert!(note.is_none());
        let find = |needle: &str| {
            lines
                .iter()
                .position(|l| code_line_text(l) == needle)
                .unwrap_or_else(|| panic!("missing line {needle}"))
        };
        let pi = find(r#"<?xml version="1.0"?>"#);
        let root = find("<root>");
        let user = find(r#"<user id="7">"#);
        let name = find("<name>");
        let content = find("A &amp; B");
        let tags = find("<tags>");
        let close_tags = find("</tags>");
        let close_user = find("</user>");
        let empty = find("<empty>");
        let img = find(r#"<img src="a.png"/>"#);
        assert_eq!(pi, 0);
        assert_eq!(lines[pi].indent, 0);
        assert_eq!(lines[root].indent, 0);
        assert_eq!(lines[user].indent, 1);
        assert_eq!(lines[name].indent, 2);
        assert_eq!(lines[content].indent, 3);
        assert_eq!(lines[tags].indent, 2);
        assert_eq!(lines[close_tags].indent, 2);
        assert_eq!(lines[close_user].indent, 1);
        assert_eq!(lines[img].indent, 1);
        assert_eq!(lines[root].fold_end, Some(find("</root>")));
        assert_eq!(lines[user].fold_end, Some(close_user));
        assert_eq!(lines[tags].fold_end, Some(close_tags));
        assert_eq!(lines[empty].fold_end, None);
        assert!(lines[img].fold_end.is_none());
        assert!(lines[img].fold_path.is_none());

        let user_path = lines[user].fold_path.clone().unwrap();
        let tags_path = lines[tags].fold_path.clone().unwrap();
        assert_ne!(user_path, tags_path);
        let mut collapsed = BTreeSet::new();
        collapsed.insert(user_path);
        let hidden = fold_hidden_lines(&lines, &collapsed);
        let visible: Vec<usize> = hidden
            .iter()
            .enumerate()
            .filter(|(_, hidden)| !**hidden)
            .map(|(idx, _)| idx)
            .collect();
        assert!(visible.contains(&user));
        assert!(visible.contains(&close_user));
        assert!(!visible.contains(&tags));
        assert!(!visible.contains(&close_tags));
        assert!(!visible.contains(&content));

        assert!(lines[user]
            .toks
            .iter()
            .any(|tok| tok.text == "user" && tok.color == t.syn_key));
        assert!(lines[user]
            .toks
            .iter()
            .any(|tok| tok.text == "\"7\"" && tok.color == t.syn_str));

        // HTML void tags are self-closing without `/>`.
        let html =
            r#"<!DOCTYPE html><html><body><p>Hi</p><br><img src="x.png"></body></html>"#;
        let (hlines, _) = body_to_lines(html, &t, html.len(), true);
        let htext: Vec<String> = hlines.iter().map(code_line_text).collect();
        let pos = |needle: &str| htext.iter().position(|s| s == needle).unwrap();
        let body = pos("<body>");
        let br = pos("<br>");
        let img = pos(r#"<img src="x.png">"#);
        let p = pos("<p>");
        let close_body = pos("</body>");
        assert_eq!(hlines[body].indent, 1);
        assert_eq!(hlines[br].indent, 2);
        assert_eq!(hlines[img].indent, 2);
        assert_eq!(hlines[p].indent, 2);
        assert_eq!(hlines[close_body].indent, 1);
        assert!(hlines[br].fold_end.is_none());
        assert!(hlines[img].fold_end.is_none());
        assert_eq!(hlines[p].fold_end, Some(pos("</p>")));

        // Script / style raw text containing `<` is kept intact as one content line.
        let scripted = r#"<!DOCTYPE html><html><head><script>if (a < b) { run(); }</script></head><body><p>x</p></body></html>"#;
        let (slines, _) = body_to_lines(scripted, &t, scripted.len(), true);
        let stext: Vec<String> = slines.iter().map(code_line_text).collect();
        let script_tag = stext.iter().position(|s| s == "<script>").unwrap();
        let script_body = stext
            .iter()
            .position(|s| s == "if (a < b) { run(); }")
            .unwrap();
        assert_eq!(slines[script_body].indent, slines[script_tag].indent + 1);
        assert_eq!(stext[stext.len() - 1], "</html>");

        // Text that looks like `<` but has no real tags falls back to raw lines.
        let (plain, _) = body_to_lines("<< not markup", &t, 13, true);
        assert!(plain
            .iter()
            .all(|l| l.fold_end.is_none() && l.fold_path.is_none()));
    }

    #[test]
    fn response_page_window_clamps_and_display_maps_source_lines() {
        assert_eq!(page_window(0, 0), (0, 1, 0, 0));
        assert_eq!(page_window(0, 9), (0, 1, 0, 0));
        assert_eq!(
            page_window(RESPONSE_PAGE_SIZE, 0),
            (0, 1, 0, RESPONSE_PAGE_SIZE)
        );
        assert_eq!(
            page_window(RESPONSE_PAGE_SIZE + 1, 0),
            (0, 2, 0, RESPONSE_PAGE_SIZE)
        );
        assert_eq!(
            page_window(RESPONSE_PAGE_SIZE + 1, 1),
            (1, 2, RESPONSE_PAGE_SIZE, RESPONSE_PAGE_SIZE + 1)
        );
        // Out-of-range pages clamp to the last page.
        assert_eq!(
            page_window(RESPONSE_PAGE_SIZE + 1, 99),
            (1, 2, RESPONSE_PAGE_SIZE, RESPONSE_PAGE_SIZE + 1)
        );
        assert_eq!(
            page_window(RESPONSE_PAGE_SIZE * 3, 5),
            (2, 3, RESPONSE_PAGE_SIZE * 2, RESPONSE_PAGE_SIZE * 3)
        );

        let t = tokens(ThemeMode::Dark);
        let raw = "{\"a\":1,\"b\":2,\"c\":3}";
        let (lines, _) = body_to_lines(raw, &t, raw.len(), true);
        let window = [0usize, 2, 4];
        let display = display_code_lines(&lines, &window);
        assert_eq!(display.sources, window);
        assert_eq!(
            code_line_text(&display.lines[0]),
            code_line_text(&lines[0])
        );
        assert_eq!(
            code_line_text(&display.lines[1]),
            code_line_text(&lines[2])
        );
        assert_eq!(
            code_line_text(&display.lines[2]),
            code_line_text(&lines[4])
        );
    }
}
