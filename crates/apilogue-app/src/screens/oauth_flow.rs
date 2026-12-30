//! REQ-29 OAuth 2.0 边界流程弹窗：授权码流程（本地回调 / 手动粘贴）与设备码流程。

use crate::app::{ApilogueApp, OAuthFlowKind};
use crate::icons::{icon, Ic};
use crate::scale::px;
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::*;

pub fn oauth_flow_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let is_code = app.oauth_flow_kind == OAuthFlowKind::AuthorizationCode;

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .gap(px(12.))
        .child(
            row()
                .min_w(px(0.))
                .gap(px(10.))
                .child(icon_box(Ic::Lock, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            row()
                                .gap(px(8.))
                                .items_center()
                                .child(bold(
                                    format!("OAuth 2.0 {}", app.oauth_flow_kind.label()),
                                    14.,
                                    t.text,
                                ))
                                .child(tag(
                                    &t,
                                    t.accent_text,
                                    t.accent_soft,
                                    app.oauth_flow_target.label(),
                                ))
                                .child(tag(
                                    &t,
                                    if app.oauth_flow_waiting {
                                        t.accent_text
                                    } else {
                                        t.text_muted
                                    },
                                    if app.oauth_flow_waiting {
                                        t.accent_soft
                                    } else {
                                        t.panel_2
                                    },
                                    if app.oauth_flow_waiting {
                                        "等待中"
                                    } else {
                                        "空闲"
                                    },
                                )),
                        )
                        .child(normal(
                            if is_code {
                                "通过本机 127.0.0.1 临时回调完成授权；端口被占用自动顺延，浏览器打不开时可手动粘贴回调 URL / 授权码"
                            } else {
                                "设备码流程（RFC 8628）：在浏览器中输入用户码确认，应用自动轮询令牌端点"
                            },
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("oauth-flow-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_oauth_flow(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let mut body = col()
        .id("oauth-flow-body")
        .px(px(16.))
        .pb(px(12.))
        .gap(px(10.))
        .overflow_y_scroll()
        .max_h(px(500.));

    if let Some((ok, msg)) = &app.oauth_flow_feedback {
        let fg = if *ok { t.ok_text } else { t.danger_text };
        body = body.child(
            row()
                .items_start()
                .gap(px(7.))
                .p(px(9.))
                .rounded(px(8.))
                .bg(if *ok { t.ok_soft } else { t.danger_soft })
                .border_1()
                .border_color(if *ok { t.accent_line } else { t.danger })
                .child(icon(if *ok { Ic::Check } else { Ic::Alert }, fg, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(msg.clone(), 11.5, fg)),
                ),
        );
    }

    if is_code {
        if let Some(note) = &app.oauth_flow_port_note {
            body = body.child(
                row()
                    .items_start()
                    .gap(px(7.))
                    .p(px(9.))
                    .rounded(px(8.))
                    .bg(t.warn_soft)
                    .border_1()
                    .border_color(alpha_hex(0xfbbf24, 0.26))
                    .child(icon(Ic::Alert, t.warn_text, 12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(paragraph(note.clone(), 11., t.warn_text)),
                    ),
            );
        }
        body = body.child(
            row()
                .items_center()
                .gap(px(8.))
                .flex_wrap()
                .child(
                    button(
                        &t,
                        BtnKind::Primary,
                        Some(Ic::Refresh),
                        if app.oauth_flow_waiting {
                            "重新生成授权链接"
                        } else {
                            "生成授权链接并开始等待"
                        },
                        30.,
                        true,
                    )
                    .id("oauth-flow-start")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.begin_oauth_authorization_code(window, cx)
                    })),
                )
                .children(if app.oauth_flow_waiting {
                    Some(
                        button(
                            &t,
                            BtnKind::Secondary,
                            Some(Ic::Close),
                            "取消等待",
                            30.,
                            true,
                        )
                        .id("oauth-flow-cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_oauth_flow_wait(cx)
                        })),
                    )
                } else {
                    None
                }),
        );

        if !app.oauth_flow_auth_url.is_empty() {
            body = body.child(
                card(&t)
                    .p(px(11.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        row()
                            .justify_between()
                            .gap(px(8.))
                            .child(semibold("授权链接", 12., t.text))
                            .child(
                                row()
                                    .gap(px(6.))
                                    .child(tag(
                                        &t,
                                        t.accent_text,
                                        t.accent_soft,
                                        "PKCE · S256",
                                    ))
                                    .child(tag(
                                        &t,
                                        t.accent_text,
                                        t.accent_soft,
                                        format!("回调端口 {}", app.oauth_flow_redirect_port),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .p(px(8.))
                            .rounded(px(7.))
                            .bg(t.bg_2)
                            .border_1()
                            .border_color(t.line)
                            .child(paragraph(app.oauth_flow_auth_url.clone(), 10.5, t.text_2)),
                    )
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .child(normal("回调地址", 10.5, t.text_muted))
                            .child(
                                div().flex_1().min_w(px(0.)).child(mono(
                                    app.oauth_flow_redirect_uri.clone(),
                                    10.5,
                                    t.accent_text,
                                    FontWeight::NORMAL,
                                )),
                            ),
                    )
                    .child(
                        row()
                            .items_center()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(
                                button(
                                    &t,
                                    BtnKind::Secondary,
                                    Some(Ic::Copy),
                                    "复制授权链接",
                                    28.,
                                    true,
                                )
                                .id("oauth-flow-copy-url")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.copy_oauth_auth_url(cx)
                                })),
                            )
                            .child(
                                button(
                                    &t,
                                    BtnKind::Secondary,
                                    Some(Ic::Globe),
                                    "打开浏览器",
                                    28.,
                                    true,
                                )
                                .id("oauth-flow-open-browser")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_oauth_auth_url_in_browser(cx)
                                })),
                            )
                            .child(
                                button(
                                    &t,
                                    BtnKind::Ghost,
                                    Some(Ic::Clipboard),
                                    "复制回调地址",
                                    28.,
                                    true,
                                )
                                .id("oauth-flow-copy-redirect")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.oauth_flow_redirect_uri.is_empty() {
                                        let text = this.oauth_flow_redirect_uri.clone();
                                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                                        this.oauth_flow_feedback = Some((
                                            true,
                                            "已复制回调地址 http://127.0.0.1:端口/callback".into(),
                                        ));
                                        cx.notify();
                                    }
                                })),
                            ),
                    )
                    .child(paragraph(
                        if app.oauth_flow_waiting {
                            "正在等待浏览器回调；也会收到手动访问上方回调地址（带 code 与 state 参数）的请求。"
                        } else {
                            "当前未在等待回调：可重新生成授权链接，或在下方手动粘贴回调 URL / 授权码。"
                        },
                        10.5,
                        t.text_muted,
                    )),
            );
        }

        body = body.child(
            card(&t)
                .p(px(11.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    row()
                        .gap(px(7.))
                        .items_center()
                        .child(icon(Ic::Link, t.accent_text, 13.))
                        .child(semibold(
                            "无法打开浏览器 / 回调未到达？手动粘贴回调 URL 或授权码",
                            12.,
                            t.text,
                        )),
                )
                .child(
                    row()
                        .items_center()
                        .gap(px(8.))
                        .child(code_input(app, &t))
                        .child(
                            button(
                                &t,
                                BtnKind::Soft,
                                Some(Ic::Check),
                                "用授权码换取 Token",
                                30.,
                                true,
                            )
                            .id("oauth-flow-manual-submit")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.submit_oauth_manual_code(cx)
                            })),
                        ),
                )
                .child(paragraph(
                    "可粘贴授权完成后的完整回调 URL（会校验其中的 code 与 state），或直接粘贴纯授权码；纯授权码按当前回调地址（redirect_uri）换取令牌。",
                    10.5,
                    t.text_muted,
                )),
        );
    } else {
        body = body.child(
            row()
                .items_center()
                .gap(px(8.))
                .flex_wrap()
                .child(
                    button(
                        &t,
                        BtnKind::Primary,
                        Some(Ic::Globe),
                        if app.oauth_flow_device.is_some() {
                            "重新获取设备码"
                        } else {
                            "开始设备码流程"
                        },
                        30.,
                        true,
                    )
                    .id("oauth-flow-device-start")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.begin_oauth_device_flow(window, cx)
                    })),
                )
                .children(if app.oauth_flow_waiting {
                    Some(
                        button(
                            &t,
                            BtnKind::Secondary,
                            Some(Ic::Close),
                            "取消轮询",
                            30.,
                            true,
                        )
                        .id("oauth-flow-cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_oauth_flow_wait(cx)
                        })),
                    )
                } else {
                    None
                }),
        );

        if let Some(device) = &app.oauth_flow_device {
            let verify_url = device
                .verification_uri_complete
                .clone()
                .unwrap_or_else(|| device.verification_uri.clone());
            body = body.child(
                card(&t)
                    .p(px(11.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        row()
                            .justify_between()
                            .gap(px(8.))
                            .child(semibold("用户码（在浏览器中输入）", 12., t.text))
                            .child(tag(
                                &t,
                                t.accent_text,
                                t.accent_soft,
                                format!("{} 秒内有效", device.expires_in),
                            )),
                    )
                    .child(
                        row()
                            .h(px(64.))
                            .w_full()
                            .rounded(px(10.))
                            .bg(t.bg_2)
                            .border_1()
                            .border_color(t.accent_line)
                            .justify_center()
                            .child(mono(
                                device.user_code.clone(),
                                26.,
                                t.accent_text,
                                FontWeight::BOLD,
                            )),
                    )
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .child(normal("验证地址", 10.5, t.text_muted))
                            .child(
                                div().flex_1().min_w(px(0.)).child(paragraph(
                                    verify_url.clone(),
                                    11.,
                                    t.text_2,
                                )),
                            ),
                    )
                    .child(
                        row()
                            .items_center()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(
                                button(
                                    &t,
                                    BtnKind::Secondary,
                                    Some(Ic::Copy),
                                    "复制用户码与地址",
                                    28.,
                                    true,
                                )
                                .id("oauth-flow-device-copy")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.copy_oauth_device_verification(cx)
                                })),
                            )
                            .child(
                                button(
                                    &t,
                                    BtnKind::Secondary,
                                    Some(Ic::Globe),
                                    "打开验证页",
                                    28.,
                                    true,
                                )
                                .id("oauth-flow-device-open")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_oauth_device_verification_in_browser(cx)
                                })),
                            ),
                    )
                    .child(paragraph(
                        app.oauth_flow_device_status
                            .clone()
                            .unwrap_or_else(|| {
                                "当前未在轮询：可重新获取设备码；若已取消/过期请重新发起。".into()
                            }),
                        10.5,
                        if app.oauth_flow_waiting {
                            t.accent_text
                        } else {
                            t.text_muted
                        },
                    )),
            );
        }

        body = body.child(
            card(&t)
                .p(px(11.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(semibold("设备码流程说明", 12., t.text))
                .child(paragraph(
                    "1. 在授权面板填写「设备授权端点 URL」「Token 端点 URL」与 Client ID（可选 Scope / Client Secret）；\n2. 点击「开始设备码流程」获取用户码与验证地址；\n3. 在浏览器打开验证地址并输入用户码确认；应用每 1–60 秒轮询一次令牌端点（收到 slow_down 会放慢 5 秒），成功后自动保存访问令牌与刷新令牌；被拒绝（access_denied）或过期（expired_token）会给出中文提示。",
                    11.,
                    t.text_muted,
                )),
        );
    }

    let footer = row()
        .justify_between()
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .py(px(10.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                "令牌结果写入目标授权并加密保存到 state.json；关闭弹窗会取消等待中的回调监听或设备码轮询。",
                10.5,
                t.text_faint,
            )),
        )
        .child(
            button(&t, BtnKind::Secondary, None, "关闭", 28., true)
                .id("oauth-flow-close")
                .on_click(cx.listener(|this, _, _, cx| this.close_oauth_flow(cx))),
        );

    let panel = col()
        .w(px(700.))
        .max_h(px(640.))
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
        .child(body)
        .child(footer);

    div()
        .id("oauth-flow-backdrop")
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
                this.close_oauth_flow(cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_oauth_flow(cx);
            }),
        )
        .child(panel)
        .into_any_element()
}

fn code_input(app: &ApilogueApp, t: &Tokens) -> Div {
    let input = Input::new(&app.oauth_flow_code_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(32.))
        .w_full()
        .text_size(px(11.5))
        .text_color(t.text);
    row()
        .flex_1()
        .min_w(px(0.))
        .h(px(34.))
        .px(px(10.))
        .items_center()
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(input)
}
