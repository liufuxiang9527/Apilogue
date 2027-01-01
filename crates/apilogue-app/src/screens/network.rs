//! 代理与网络设置（SEC-02 / SEC-03）：全局 HTTP 代理、绕过列表与 TLS 校验。

use crate::app::{
    build_global_proxy_url, network_proxy_bypass, ApilogueApp, NetworkProxyMode, SettingsTab,
};
use crate::icons::{icon, Ic};
use crate::screens::settings_common::{page_head, settings_page};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_storage::NetworkSettingsData;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;
    let network = app.network_config(cx);
    let proxy_result = build_global_proxy_url(&network);
    let custom = network.uses_custom_proxy();
    let (proxy_tone, proxy_label) = match (custom, &proxy_result) {
        (true, Ok(Some(_))) => (Tone::Ok, "自定义代理"),
        (true, _) => (Tone::Warn, "自定义代理待修正"),
        (false, _) => (Tone::Neutral, "系统代理"),
    };
    let header_right = row()
        .gap(px(6.))
        .child(pill(
            &t,
            proxy_tone,
            Some(Ic::Wifi),
            proxy_label,
        ))
        .child(pill(
            &t,
            if app.network_verify_tls {
                Tone::Ok
            } else {
                Tone::Danger
            },
            Some(Ic::Shield),
            if app.network_verify_tls {
                "TLS 校验开启"
            } else {
                "TLS 校验关闭"
            },
        ))
        .into_any_element();

    let main = col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .pt(px(16.))
        .px(px(24.))
        .pb(px(14.))
        .child(page_head(
            &t,
            "代理与网络",
            "配置全局 HTTP 代理与 TLS 证书校验；请求级代理和单请求证书开关可覆盖全局默认值",
            Some(header_right),
        ))
        .child(
            row()
                .flex_1()
                .min_h(px(0.))
                .items_start()
                .gap(px(14.))
                .child(
                    col()
                        .id("network-main-scroll")
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .h_full()
                        .overflow_y_scroll()
                        .child(
                            col()
                                .flex_none()
                                .w_full()
                                .gap(px(12.))
                                .child(proxy_card(app, &t, &network, &proxy_result, cx))
                                .child(tls_card(app, &t, cx))
                                .child(certs_card(app, &t, cx))
                                .child(dangerous_protocols_card(app, &t, cx)),
                        ),
                )
                .child(
                    col()
                        .flex_none()
                        .w(px(352.))
                        .min_w(px(352.))
                        .max_w(px(352.))
                        .h_full()
                        .gap(px(12.))
                        .child(effective_card(&t, &network, &proxy_result))
                        .child(rules_card(&t)),
                ),
        );

    settings_page(&t, SettingsTab::Network, main.into_any_element(), cx)
}

fn card_head(t: &Tokens, ic: Ic, title: &'static str, right: impl Into<SharedString>) -> AnyElement {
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

fn net_input(entity: &Entity<InputState>, t: &Tokens, mono_font: bool) -> Div {
    let input = Input::new(entity)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(32.))
        .w_full()
        .text_size(px(11.5))
        .text_color(t.text);
    let input = if mono_font {
        input.font_family(mono_family())
    } else {
        input
    };
    row()
        .h(px(34.))
        .px(px(10.))
        .gap(px(8.))
        .rounded(px(8.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .child(div().flex_1().min_w(px(0.)).child(input))
}

fn field(t: &Tokens, label: &'static str, content: Div) -> Div {
    col()
        .flex_1()
        .min_w(px(0.))
        .gap(px(5.))
        .child(normal(label, 11., t.text_muted))
        .child(content)
}

fn fixed_field(t: &Tokens, label: &'static str, width: f32, content: Div) -> Div {
    col()
        .flex_none()
        .w(px(width))
        .gap(px(5.))
        .child(normal(label, 11., t.text_muted))
        .child(content)
}

fn local_address(network: &NetworkSettingsData) -> String {
    let host = network.proxy_host.trim();
    let port = network.proxy_port.trim();
    if host.is_empty() {
        "未填写主机".to_string()
    } else if port.is_empty() {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

fn proxy_card(
    app: &ApilogueApp,
    t: &Tokens,
    network: &NetworkSettingsData,
    proxy_result: &Result<Option<String>, String>,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let mode_chip = |mode: NetworkProxyMode, id: &'static str| -> AnyElement {
        let active = app.network_proxy_mode == mode;
        let base = row()
            .id(id)
            .h(px(30.))
            .px(px(11.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.set_network_proxy_mode(mode, cx)));
        if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 11.))
                .child(semibold(mode.label(), 11.5, t.accent_text))
                .into_any_element()
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .hover(move |s| s.bg(t.panel_2))
                .child(normal(mode.label(), 11.5, t.text_muted))
                .into_any_element()
        }
    };

    let mut body = col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(16.))
        .gap(px(12.))
        .child(
            row()
                .gap(px(8.))
                .child(mode_chip(NetworkProxyMode::System, "network-mode-system"))
                .child(mode_chip(NetworkProxyMode::Custom, "network-mode-custom")),
        )
        .child(paragraph(
            app.network_proxy_mode.description().to_string(),
            11.,
            t.text_muted,
        ));

    if app.network_proxy_mode == NetworkProxyMode::Custom {
        let validation: AnyElement = match proxy_result {
            Ok(Some(_)) => row()
                .items_start()
                .gap(px(7.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(t.ok_soft)
                .border_1()
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.ok_text, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(
                            format!(
                                "代理配置已就绪：{}（用户名 / 密码会写入代理认证并加密保存，不在摘要中回显）",
                                local_address(network)
                            ),
                            10.5,
                            t.ok_text,
                        )),
                )
                .into_any_element(),
            Ok(None) => div().into_any_element(),
            Err(err) => row()
                .items_start()
                .gap(px(7.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(t.warn_soft)
                .border_1()
                .border_color(alpha_hex(0xfbbf24, 0.26))
                .child(icon(Ic::Alert, t.warn_text, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(err.clone(), 10.5, t.warn_text)),
                )
                .into_any_element(),
        };
        body = body
            .child(
                row()
                    .items_start()
                    .gap(px(12.))
                    .child(field(
                        t,
                        "代理主机（不含协议）",
                        net_input(&app.network_proxy_host_input, t, true),
                    ))
                    .child(fixed_field(
                        t,
                        "端口",
                        124.,
                        net_input(&app.network_proxy_port_input, t, true),
                    )),
            )
            .child(
                row()
                    .items_start()
                    .gap(px(12.))
                    .child(field(
                        t,
                        "代理认证用户名（可选）",
                        net_input(&app.network_proxy_user_input, t, false),
                    ))
                    .child(field(
                        t,
                        "代理认证密码（可选）",
                        net_input(&app.network_proxy_pass_input, t, false),
                    )),
            )
            .child(validation);
    }

    body = body
        .child(
            col()
                .gap(px(6.))
                .child(field(
                    t,
                    "绕过列表（追加到 NO_PROXY）",
                    net_input(&app.network_proxy_bypass_input, t, true),
                ))
                .child(paragraph(
                    "用逗号分隔多个规则：localhost、.internal、host:port、IP 或 *（全部直连）；命中规则的请求不经过代理。绕过列表会与系统 NO_PROXY 环境变量合并，对全局代理、请求级代理与系统 / 环境代理均生效。",
                    10.5,
                    t.text_faint,
                )),
        )
        .child(
            col()
                .gap(px(6.))
                .child(field(
                    t,
                    "PAC 自动配置（可选，留空自动读取系统 PAC）",
                    row()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(net_input(&app.network_pac_input, t, true)),
                        )
                        .child(
                            button(
                                t,
                                BtnKind::Secondary,
                                Some(Ic::Folder),
                                "选择文件…",
                                30.,
                                true,
                            )
                            .id("network-pac-pick")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_network_pac_file(window, cx)
                            })),
                        ),
                ))
                .child(paragraph(
                    "支持 PAC 脚本 URL（http/https，5 秒超时，缓存 60 秒）或本地 .pac / .js 文件；留空时使用系统代理模式并读取 Windows 自动配置脚本（AutoConfigURL）。仅在系统代理模式生效：请求级代理 → 全局自定义代理 → PAC → 环境变量代理 → 系统代理，NO_PROXY / 绕过列表优先直连；支持 PROXY / HTTP / HTTPS / DIRECT 指令，SOCKS 暂不支持，PAC 失败时回退系统 / 环境代理并给出提示。WebDAV 同步复用同一代理解析。",
                    10.5,
                    t.text_faint,
                )),
        );

    card(t)
        .child(card_head(
            t,
            Ic::Wifi,
            "全局 HTTP 代理",
            "SEC-02 · 本机设置",
        ))
        .child(body)
        .into_any_element()
}

fn tls_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let on = app.network_verify_tls;
    card(t)
        .child(card_head(
            t,
            Ic::Shield,
            "TLS / SSL 证书校验",
            "SEC-03 · 全局默认开启",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(16.))
                .gap(px(10.))
                .child(
                    row()
                        .id("network-verify-tls")
                        .items_start()
                        .gap(px(10.))
                        .p(px(10.))
                        .rounded(px(9.))
                        .bg(if on { t.panel_2 } else { t.danger_soft })
                        .border_1()
                        .border_color(if on {
                            t.line
                        } else {
                            alpha_hex(0xf87171, 0.28)
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_network_verify_tls(cx)
                        }))
                        .child(checkbox_box(on, t))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(3.))
                                .child(semibold(
                                    if on {
                                        "校验 HTTPS 证书（默认）"
                                    } else {
                                        "已关闭证书校验（仅限本地调试）"
                                    },
                                    12.,
                                    if on { t.text } else { t.danger_text },
                                ))
                                .child(paragraph(
                                    if on {
                                        "拒绝自签名、过期或主机名不匹配的 HTTPS 证书。"
                                    } else {
                                        "所有主请求都会接受自签名或过期证书，存在中间人攻击风险；调试完成后请重新开启。"
                                    },
                                    10.5,
                                    if on { t.text_muted } else { t.danger_text },
                                )),
                        )
                        .child(icon(
                            if on { Ic::Shield } else { Ic::Alert },
                            if on { t.accent_text } else { t.danger_text },
                            14.,
                        )),
                )
                .child(paragraph(
                    "生效规则：全局开启时仍可在单个请求的「设置」中关闭「校验 TLS / SSL 证书」；全局关闭时所有请求（单次发送与集合运行器）都跳过证书校验，请求级开关无法恢复。WebDAV、脚本 pm.sendRequest 与在线更新仍使用各自的默认 TLS 校验。",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn certs_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    card(t)
        .child(card_head(
            t,
            Ic::Lock,
            "自定义 CA 与客户端证书",
            "SEC-04 · 本机设置",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(16.))
                .gap(px(12.))
                .child(
                    col()
                        .gap(px(5.))
                        .child(normal("自定义根 CA 证书（PEM，可选）", 11., t.text_muted))
                        .child(
                            row()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(net_input(&app.network_ca_cert_input, t, true)),
                                )
                                .child(
                                    button(
                                        t,
                                        BtnKind::Secondary,
                                        Some(Ic::Folder),
                                        "选择文件…",
                                        30.,
                                        true,
                                    )
                                    .id("network-ca-pick")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_network_ca_file(window, cx)
                                    })),
                                ),
                        )
                        .child(paragraph(
                            "用于信任自签名或内部 CA 签发的 HTTPS 服务器：文件需包含一个或多个 -----BEGIN CERTIFICATE----- PEM 块；留空时仅使用系统根证书。",
                            10.5,
                            t.text_faint,
                        )),
                )
                .child(
                    col()
                        .gap(px(5.))
                        .child(normal("客户端证书（PKCS#12 / PEM，可选）", 11., t.text_muted))
                        .child(
                            row()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(net_input(&app.network_client_cert_input, t, true)),
                                )
                                .child(
                                    button(
                                        t,
                                        BtnKind::Secondary,
                                        Some(Ic::Folder),
                                        "选择文件…",
                                        30.,
                                        true,
                                    )
                                    .id("network-cert-pick")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_network_client_cert_file(window, cx)
                                    })),
                                ),
                        )
                        .child(paragraph(
                            "用于双向 TLS（mTLS）：.p12 / .pfx 文件通过下方密码解密；.pem 文件需同时包含 CERTIFICATE 块与一个 PKCS#8 私钥块（-----BEGIN PRIVATE KEY-----）。",
                            10.5,
                            t.text_faint,
                        )),
                )
                .child(
                    col()
                        .gap(px(5.))
                        .child(normal("客户端证书密码（PKCS#12，可选）", 11., t.text_muted))
                        .child(net_input(&app.network_client_cert_pass_input, t, false))
                        .child(paragraph(
                            "仅用于解密 PKCS#12 客户端证书；与代理密码一样在 state.json 中加密保存，界面与摘要不回显。",
                            10.5,
                            t.text_faint,
                        )),
                )
                .child(
                    row()
                        .items_start()
                        .gap(px(7.))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.line)
                        .child(icon(Ic::Info, t.text_faint, 12.))
                        .child(
                            div().flex_1().min_w(px(0.)).child(paragraph(
                                "生效范围：主请求、最终请求预览与集合运行器（含全局 TLS 校验开启时）。自签 CA / 客户端证书仅在配置后启用，文件缺失或格式错误时发送会返回中文错误（自定义 CA 证书 / 客户端证书加载失败），不会静默降级。WebDAV 请在 WebDAV 页面单独配置 CA；pm.sendRequest 仍使用系统证书。",
                                10.5,
                                t.text_faint,
                            )),
                        ),
                ),
        )
        .into_any_element()
}

/// SEC-09 危险协议保护：默认拦截 file:// / data:// 等非 http(s) 请求。
fn dangerous_protocols_card(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let allowed = app.network_allow_dangerous_protocols;
    card(t)
        .child(card_head(
            t,
            Ic::Shield,
            "危险协议保护",
            if allowed {
                "SEC-09 · 已允许（不推荐）"
            } else {
                "SEC-09 · 默认禁止"
            },
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(16.))
                .gap(px(10.))
                .child(
                    row()
                        .id("network-allow-dangerous")
                        .items_start()
                        .gap(px(10.))
                        .p(px(10.))
                        .rounded(px(9.))
                        .bg(if allowed { t.danger_soft } else { t.panel_2 })
                        .border_1()
                        .border_color(if allowed {
                            t.danger_text
                        } else {
                            t.line
                        })
                        .cursor_pointer()
                        .hover(move |s| s.border_color(t.accent_line))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_network_allow_dangerous_protocols(cx)
                        }))
                        .child(checkbox_box(allowed, t))
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(3.))
                                .child(semibold(
                                    if allowed {
                                        "已允许非 http/https 协议（不推荐）"
                                    } else {
                                        "仅允许 http / https（已禁止 file:// / data:// 等危险协议）"
                                    },
                                    12.,
                                    if allowed { t.danger_text } else { t.text },
                                ))
                                .child(paragraph(
                                    if allowed {
                                        "发送 / 预览 / 运行器会跳过应用层协议拦截并显示 SEC-09 警告；底层 HTTP 客户端仍只支持 http / https，无法真正发送 file:// / data:// 请求。调试完成后请重新关闭。"
                                    } else {
                                        "发送、最终请求预览与集合运行器会在准备阶段拦截 file://、data://、javascript: 等非 http / https 请求并给出中文错误；重定向到本地 / 内网地址时继续显示安全提示。"
                                    },
                                    10.5,
                                    if allowed { t.danger_text } else { t.text_muted },
                                )),
                        )
                        .child(icon(
                            if allowed { Ic::Alert } else { Ic::Shield },
                            if allowed { t.danger_text } else { t.text_faint },
                            14.,
                        )),
                )
                .child(paragraph(
                    "脚本 pm.sendRequest 始终禁止危险协议（不受此开关影响）；WebSocket / SSE 页各自校验 ws / wss / http(s)。仅在明确了解本地文件与数据 URI 风险时临时开启。",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn info_row(t: &Tokens, label: &'static str, value: String, value_color: Rgba) -> AnyElement {
    row()
        .items_start()
        .gap(px(10.))
        .child(
            div()
                .flex_none()
                .w(px(112.))
                .child(paragraph(label, 11., t.text_muted)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(value, 11.5, value_color)),
        )
        .into_any_element()
}

fn effective_card(
    t: &Tokens,
    network: &NetworkSettingsData,
    proxy_result: &Result<Option<String>, String>,
) -> AnyElement {
    let custom = network.uses_custom_proxy();
    let (proxy_value, proxy_color) = if !custom {
        (
            if network.pac_url.trim().is_empty() {
                "系统代理 / PAC / 环境变量".to_string()
            } else {
                "系统代理 + PAC / 环境变量".to_string()
            },
            t.text_2,
        )
    } else {
        match proxy_result {
            Ok(Some(_)) => (
                format!("{}（请求级代理优先）", local_address(network)),
                t.text_2,
            ),
            Ok(None) => ("未配置".to_string(), t.text_muted),
            Err(_) => ("配置无效 · 回退系统 / 环境代理".to_string(), t.warn_text),
        }
    };
    let bypass = network_proxy_bypass(network);
    let bypass_text = match &bypass {
        Some(list) => {
            let count = list
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .count();
            format!("{} 条 · 追加到 NO_PROXY", count)
        }
        None => "未设置（沿用 NO_PROXY）".to_string(),
    };
    let (tls_text, tls_color) = if network.verify_tls {
        ("开启 · 校验证书".to_string(), t.ok_text)
    } else {
        ("已关闭 · 接受自签名 / 过期证书".to_string(), t.danger_text)
    };
    let (mode_label, mode_color) = if custom {
        ("自定义代理", t.accent_text)
    } else {
        ("系统代理", t.text_2)
    };

    card(t)
        .child(card_head(
            t,
            Ic::Zap,
            "当前生效配置",
            "本机 · 不同步",
        ))
        .child(
            col()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .gap(px(9.))
                .child(info_row(t, "代理模式", mode_label.to_string(), mode_color))
                .child(info_row(t, "全局代理", proxy_value, proxy_color))
                .child(info_row(t, "绕过列表", bypass_text, t.text_2))
                .child(info_row(
                    t,
                    "PAC 脚本",
                    if network.pac_url.trim().is_empty() {
                        "自动（系统 PAC，如已配置）".to_string()
                    } else {
                        format!("已配置 · {}", network.pac_url.trim())
                    },
                    if network.pac_url.trim().is_empty() {
                        t.text_muted
                    } else {
                        t.accent_text
                    },
                ))
                .child(info_row(t, "TLS 校验", tls_text, tls_color))
                .child(info_row(
                    t,
                    "危险协议",
                    if network.allow_dangerous_protocols {
                        "已显式允许非 http/https（不推荐）".to_string()
                    } else {
                        "已禁止（仅 http / https）".to_string()
                    },
                    if network.allow_dangerous_protocols {
                        t.danger_text
                    } else {
                        t.ok_text
                    },
                ))
                .child(info_row(
                    t,
                    "自定义 CA",
                    if network.ca_cert_path.trim().is_empty() {
                        "未配置（使用系统根证书）".to_string()
                    } else {
                        format!("已配置 · {}", network.ca_cert_path.trim())
                    },
                    if network.ca_cert_path.trim().is_empty() {
                        t.text_muted
                    } else {
                        t.accent_text
                    },
                ))
                .child(info_row(
                    t,
                    "客户端证书",
                    if network.client_cert_path.trim().is_empty() {
                        "未配置".to_string()
                    } else {
                        format!(
                            "已配置 · {}{}",
                            network.client_cert_path.trim(),
                            if network.client_cert_password.is_empty() {
                                ""
                            } else {
                                "（带密码）"
                            }
                        )
                    },
                    if network.client_cert_path.trim().is_empty() {
                        t.text_muted
                    } else {
                        t.accent_text
                    },
                ))
                .child(div().h(px(1.)).w_full().bg(t.line))
                .child(paragraph(
                    "这些设置仅保存在本机 state.json，不随 .apilogue 数据包或 WebDAV 同步，避免把本机代理地址 / 证书策略带到其他设备。",
                    10.5,
                    t.text_faint,
                )),
        )
        .into_any_element()
}

fn rules_card(t: &Tokens) -> AnyElement {
    let rules: [(&str, &str); 7] = [
        (
            "代理优先级",
            "请求「设置」中的 HTTP 代理 > 全局自定义代理 > PAC 自动配置（显式脚本或系统 AutoConfigURL）> HTTPS_PROXY / HTTP_PROXY / ALL_PROXY 环境变量 > 系统代理；NO_PROXY / 绕过列表命中时优先直连。",
        ),
        (
            "PAC 支持",
            "PAC 脚本从 http/https URL（5 秒超时，缓存 60 秒）或本地文件加载，在 QuickJS 沙箱执行（3 秒超时）；支持 PROXY / HTTP / HTTPS / DIRECT，SOCKS 暂不支持；失败回退系统 / 环境代理并给出警告；WebDAV 同步复用同一代理解析。",
        ),
        (
            "绕过匹配",
            "支持 *（全部）、localhost、.domain（含子域）、host:port、IPv4 与 [IPv6]；命中时强制直连，不使用任何代理。",
        ),
        (
            "认证保护",
            "用户名与密码按 URL userinfo 规则百分号编码后发送 Basic 代理认证；密码在 state.json 中加密保存，界面摘要不回显。",
        ),
        (
            "证书校验",
            "默认开启；仅建议本地调试时关闭。全局关闭会影响单次发送与集合运行器，且不会修改单个请求已保存的关闭状态。",
        ),
        (
            "自定义证书",
            "自定义 CA（PEM 多证书块）与客户端证书（PKCS#12 需密码 / PEM 需 PKCS#8 私钥 + 证书）仅对本机主请求、预览与运行器生效；加载失败直接报错，不回退为跳过校验。",
        ),
        (
            "危险协议（SEC-09）",
            "默认在 prepare 阶段拦截 file:// / data:// / javascript: 等非 http / https 协议；可在「危险协议保护」卡显式允许（仅解除应用层拦截，底层 HTTP 客户端仍无法发送）；pm.sendRequest 始终禁止；重定向到本地 / 内网地址继续给出安全提示。",
        ),
    ];
    let mut list = col().px(px(16.)).pt(px(10.)).pb(px(14.)).gap(px(10.));
    for (title, body) in rules {
        list = list.child(
            row()
                .items_start()
                .gap(px(8.))
                .child(icon(Ic::Info, t.text_faint, 12.))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(semibold(title, 11.5, t.text_2))
                        .child(paragraph(body.to_string(), 10.5, t.text_muted)),
                ),
        );
    }
    card(t)
        .child(card_head(t, Ic::Info, "规则与限制", "SEC-02 / SEC-03 / SEC-04"))
        .child(list)
        .into_any_element()
}
