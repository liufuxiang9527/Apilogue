//! 06 · 在线更新弹窗（覆盖在当前页面之上）

use crate::app::ApilogueApp;
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use gpui_kit::*;
use crate::scale::px;

pub fn render(t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let close = |this: &mut ApilogueApp, _: &ClickEvent, _: &mut Window, cx: &mut Context<ApilogueApp>| {
        this.show_update = false;
        cx.notify();
    };

    let ico = div()
        .flex_none()
        .size(px(48.))
        .rounded(px(13.))
        .bg(t.accent_soft)
        .border_1()
        .border_color(t.accent_line)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(Ic::Download, t.accent_text, 22.));

    let top = row()
        .items_start()
        .px(px(24.))
        .pt(px(22.))
        .gap(px(14.))
        .child(ico)
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .child(txt("在线更新", 10.5, t.accent_text, FontWeight::BOLD))
                .child(div().mt(px(4.)).child(bold("发现新版本 v0.7.0", 20., t.text)))
                .child(
                    div().mt(px(5.)).child(mono(
                        "当前版本 v0.6.2 · 发布于 2026-12-26 · 42.6 MB",
                        11.5,
                        t.text_muted,
                        FontWeight::NORMAL,
                    )),
                ),
        )
        .child(
            icon_btn(Ic::Close, t.text_muted, 13., 28., t.panel_2)
                .id("update-close")
                .on_click(cx.listener(close)),
        );

    let new_tag = || {
        row()
            .flex_none()
            .ml(px(3.))
            .px(px(5.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(t.accent_soft)
            .child(mono("新", 9.5, t.accent_text, FontWeight::BOLD))
    };

    let cl_item = |text: &'static str, tag: bool| -> AnyElement {
        let mut r = row()
            .items_start()
            .gap(px(8.))
            .py(px(2.))
            .child(div().flex_none().mt(px(7.)).size(px(5.)).rounded(px(3.)).bg(t.accent))
            .child(normal(text, 12.5, t.text_2));
        if tag {
            r = r.child(new_tag());
        }
        r.into_any_element()
    };

    let changelog = col()
        .rounded(px(11.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line)
        .px(px(14.))
        .pt(px(12.))
        .pb(px(11.))
        .child(div().mb(px(7.)).child(normal("本次更新", 11., t.text_muted)))
        .child(cl_item("新增 WebDAV 自动同步与冲突差异预览", true))
        .child(cl_item("集合运行器支持并行迭代与失败重试", true))
        .child(cl_item("优化大响应虚拟滚动，100 MB JSON 也能流畅查看", false))
        .child(cl_item("修复 GBK 编码响应在 Pretty 视图下显示乱码的问题", false));

    let verify = row()
        .gap(px(7.))
        .mt(px(11.))
        .px(px(2.))
        .child(icon(Ic::Shield, t.ok, 13.))
        .child(normal("更新包已通过 Ed25519 签名校验", 11.5, t.text_muted))
        .child(
            div()
                .px(px(5.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(alpha_hex(0x94a3b8, 0.12))
                .child(mono("SHA-256 9f3c…a71e", 10.5, t.text_muted, FontWeight::MEDIUM)),
        );

    let dl_line = row()
        .justify_between()
        .child(normal("正在下载更新…", 12., t.text_2))
        .child(
            row()
                .gap(px(8.))
                .child(mono("68%", 12., t.accent_text, FontWeight::BOLD))
                .child(mono("28.9 / 42.6 MB · 2.1 MB/s", 11., t.text_muted, FontWeight::NORMAL)),
        );

    let dl_bar = div()
        .mt(px(7.))
        .h(px(8.))
        .w_full()
        .rounded(px(4.))
        .bg(t.input)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(div().w(px(363.)).h_full().rounded(px(4.)).bg(t.accent));

    let dl_meta = row()
        .justify_between()
        .mt(px(7.))
        .child(
            row()
                .gap(px(5.))
                .child(icon(Ic::Info, t.text_faint, 12.))
                .child(normal("更新检查默认开启，可在 设置 › 在线更新 中关闭", 11., t.text_faint)),
        )
        .child(normal("预计剩余 7 秒", 11., t.text_faint));

    let body = col()
        .px(px(24.))
        .pt(px(16.))
        .child(changelog)
        .child(verify)
        .child(
            col()
                .mt(px(14.))
                .child(dl_line)
                .child(dl_bar)
                .child(dl_meta),
        );

    let foot = row()
        .px(px(24.))
        .pt(px(16.))
        .pb(px(18.))
        .gap(px(8.))
        .child(
            div()
                .id("update-skip")
                .cursor_pointer()
                .on_click(cx.listener(close))
                .child(normal("跳过此版本", 12., t.text_muted)),
        )
        .child(div().flex_1())
        .child(
            button(&t, BtnKind::Ghost, None, "取消下载", 34., false)
                .id("update-cancel")
                .on_click(cx.listener(close)),
        )
        .child(
            button(&t, BtnKind::Primary, Some(Ic::Download), "后台下载", 34., false)
                .id("update-bg")
                .on_click(cx.listener(close)),
        );

    let modal = col()
        .w(px(584.))
        .rounded(px(16.))
        .bg(t.panel)
        .border_1()
        .border_color(t.line_2)
        .overflow_hidden()
        .shadow(vec![BoxShadow {
            color: rgba(0x000000b3).into(),
            offset: point(px(0.), px(30.)),
            blur_radius: px(70.),
            spread_radius: px(0.),
            inset: false,
        }])
        .child(top)
        .child(body)
        .child(foot);

    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if t.is_dark { rgba(0x040912a8) } else { rgba(0x0f172a80) })
        .child(modal)
        .into_any_element()
}
