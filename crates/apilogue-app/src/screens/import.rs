//! 05 · 导入与迁移（Postman Collection v2.0 / v2.1 真实解析、预览与导入）

use crate::app::{
    postman_script_compat, ApilogueApp, BatchReportStatus, ConflictHandling, ImportDone,
    ImportJobStage, ImportSource,
};
use crate::icons::{icon, Ic};
use crate::theme::Tokens;
use crate::ui::*;
use apilogue_core::{
    Method as CoreMethod, PostmanAuth, PostmanBody, PostmanCollection,
};
use apilogue_storage::BundleImportMode;
use gpui_kit::component::input::Input;
use gpui_kit::*;
use crate::scale::px;

pub fn render(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let t = *t;

    let head = row()
        .flex_none()
        .items_start()
        .mb(px(12.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .child(bold("导入与迁移", 18., t.text))
                .child(
                    div().mt(px(4.)).child(paragraph(
                        "导入 Postman Collection v2.0 / v2.1、Postman 备份 / 数据目录（Export Data）、OpenAPI 3.x / Swagger 2.0（YAML / JSON）或 HAR 1.2 浏览器抓包：先解析并预览兼容性，确认后写入本地集合并可随 WebDAV 同步；支持直接把文件拖入本页解析，右侧可导出集合与 .apilogue 数据包",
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
        .child(dialog_card(app, &t, cx))
        .child(aside(app, &t, cx));

    col()
        .id("import-drop-zone")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .px(px(22.))
        .pt(px(16.))
        .pb(px(14.))
        .rounded(px(12.))
        .border_1()
        .border_color(t.bg)
        .overflow_hidden()
        .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
            this.accept_import_drop(paths.paths(), window, cx);
        }))
        .drag_over::<ExternalPaths>(move |style, _, _, _| {
            style.bg(t.accent_soft).border_color(t.accent)
        })
        .child(head)
        .child(body)
        .into_any_element()
}

/* ----------------------------- left dialog ----------------------------- */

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

fn stepper(t: &Tokens, stage: u8) -> AnyElement {
    let line = || div().flex_1().h(px(1.)).bg(t.line);
    let first = if stage >= 2 {
        step_done(t, "选择来源")
    } else {
        step(t, "1", "选择来源", true)
    };
    let second = if stage >= 3 {
        step_done(t, "预览与兼容性")
    } else {
        step(t, "2", "预览与兼容性", stage == 2)
    };
    let third = step(t, "3", "完成", stage >= 3);
    row()
        .flex_none()
        .px(px(18.))
        .py(px(12.))
        .gap(px(10.))
        .border_b_1()
        .border_color(t.line)
        .child(first)
        .child(line())
        .child(second)
        .child(line())
        .child(third)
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

fn source_tab(
    app: &ApilogueApp,
    t: &Tokens,
    source: ImportSource,
    ic: Ic,
    label: &'static str,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let active = app.import_source == source;
    let id = match source {
        ImportSource::Postman => "import-src-postman",
        ImportSource::OpenApi => "import-src-openapi",
        ImportSource::Har => "import-src-har",
        ImportSource::PostmanBackup => "import-src-postman-backup",
    };
    let mut el = row()
        .id(id)
        .h(px(30.))
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(7.))
        .border_1()
        .cursor_pointer()
        .hover(move |s| s.bg(t.panel_2))
        .on_click(cx.listener(move |this, _, _, cx| this.set_import_source(source, cx)));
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

fn count_scripts(collection: &PostmanCollection) -> usize {
    let collection_level = usize::from(!collection.pre_request_script.trim().is_empty())
        + usize::from(!collection.test_script.trim().is_empty());
    collection_level
        + collection
            .requests
            .iter()
            .map(|r| {
                usize::from(!r.pre_request_script.trim().is_empty())
                    + usize::from(!r.test_script.trim().is_empty())
            })
            .sum::<usize>()
}

fn ui_method(core: CoreMethod) -> Method {
    match core {
        CoreMethod::Get => Method::Get,
        CoreMethod::Post => Method::Post,
        CoreMethod::Put => Method::Put,
        CoreMethod::Patch => Method::Patch,
        CoreMethod::Delete | CoreMethod::Head | CoreMethod::Options => Method::Del,
    }
}

fn count_body(collection: &PostmanCollection, want: u8) -> usize {
    collection
        .requests
        .iter()
        .filter(|r| {
            let kind = match &r.body {
                PostmanBody::None => 0,
                PostmanBody::Raw { .. } => 1,
                PostmanBody::FormData { .. } => 2,
                PostmanBody::UrlEncoded { .. } => 3,
                PostmanBody::File { .. } => 4,
                PostmanBody::Graphql { .. } => 5,
            };
            kind == want
        })
        .count()
}

fn count_auth(collection: &PostmanCollection, kind: &str) -> usize {
    collection
        .requests
        .iter()
        .filter(|r| match (&r.auth, kind) {
            (None, "none") => true,
            (Some(PostmanAuth::Bearer { .. }), "bearer") => true,
            (Some(PostmanAuth::Basic { .. }), "basic") => true,
            (Some(PostmanAuth::ApiKey { .. }), "apikey") => true,
            (Some(PostmanAuth::Unsupported { .. }), "unsupported") => true,
            _ => false,
        })
        .count()
}

fn stat_box(t: &Tokens, value: String, label: &'static str, warn: bool) -> AnyElement {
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
}

fn compat_row(
    ic: Ic,
    ic_color: Rgba,
    text: impl Into<SharedString>,
    note: Option<String>,
    top_border: bool,
    t: &Tokens,
) -> AnyElement {
    let mut r = row()
        .px(px(11.))
        .py(px(8.))
        .gap(px(8.))
        .items_start()
        .child(icon(ic, ic_color, 13.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(text, 11.5, t.text_2)),
        );
    if let Some(note) = note {
        r = r.child(normal(note, 10.5, t.text_faint));
    }
    if top_border {
        r = r.border_t_1().border_color(t.line);
    }
    r.into_any_element()
}

fn human_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn notice_box(msg: &str, t: &Tokens) -> AnyElement {
    row()
        .flex_none()
        .items_start()
        .mx(px(18.))
        .mt(px(10.))
        .px(px(10.))
        .py(px(8.))
        .gap(px(7.))
        .rounded(px(8.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(icon(Ic::Info, t.accent_text, 13.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(paragraph(msg.to_string(), 11., t.text_muted)),
        )
        .into_any_element()
}

fn source_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let input = Input::new(&app.import_path_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(32.))
        .w_full()
        .text_size(px(12.))
        .font_family(mono_family())
        .text_color(t.text);

    let status: AnyElement = if let Some(job) = &app.import_job {
        pill(
            t,
            Tone::Warn,
            Some(Ic::Clock),
            format!("解析中 {}%", job.percent),
        )
        .into_any_element()
    } else if app.import_preview.is_some() {
        pill(t, Tone::Ok, Some(Ic::Check), "解析成功").into_any_element()
    } else {
        div().into_any_element()
    };

    let action_button: AnyElement = if app.import_job.is_some() {
        button(t, BtnKind::DangerSoft, Some(Ic::Close), "取消解析", 34., true)
            .id("import-cancel-job")
            .on_click(cx.listener(|this, _, _, cx| this.cancel_import_job(cx)))
            .into_any_element()
    } else {
        button(t, BtnKind::Primary, Some(Ic::Search), "读取并预览", 34., true)
            .id("import-preview-btn")
            .on_click(cx.listener(|this, _, _, cx| this.preview_postman_file(cx)))
            .into_any_element()
    };

    let (file_title, file_hint) = match app.import_source {
        ImportSource::Postman => (
            "Postman Collection 文件（v2.0 / v2.1）",
            "选择或粘贴导出的 .postman_collection.json 路径；按 Enter 或点击「读取并预览」解析，确认前不会写入任何本地数据",
        ),
        ImportSource::OpenApi => (
            "OpenAPI / Swagger 文件（OpenAPI 3.x · Swagger 2.0）",
            "选择或粘贴 OpenAPI / Swagger 文档路径（.yaml / .yml / .json）；支持服务器地址、tags 文件夹、参数变量、$ref、请求体示例与 Bearer / Basic / API Key 安全方案映射，确认前不会写入任何本地数据",
        ),
        ImportSource::Har => (
            "HAR 抓包文件（浏览器 Network → Export HAR，HAR 1.2）",
            "选择或粘贴 .har / .json 文件路径；按页面分组为文件夹，映射方法 / URL / Headers / JSON / 表单 / 文件字段请求体；过滤伪首部与 Content-Length 等传输头，确认前不会写入任何本地数据",
        ),
        ImportSource::PostmanBackup => (
            "Postman 备份 / 数据目录（Export Data 全量备份）",
            "选择或粘贴 Postman 备份 JSON 文件，或 Postman 数据目录路径（自动扫描根目录、backup/ 与 storage/ 中的备份、集合与环境 JSON）；导入时每个集合新建为独立集合，环境追加到环境列表，全局变量按 key 合并到全局作用域，确认前不会写入任何本地数据",
        ),
    };

    let mut card = col()
        .flex_none()
        .mx(px(18.))
        .mt(px(12.))
        .p(px(12.))
        .gap(px(9.))
        .rounded(px(10.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(7.))
                .child(icon(Ic::File, t.text_muted, 14.))
                .child(semibold(file_title, 12., t.text_2))
                .child(div().flex_1())
                .child(status),
        )
        .child(
            row()
                .gap(px(8.))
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
                        .child(icon(Ic::File, t.text_faint, 12.))
                        .child(div().flex_1().min_w(px(0.)).child(input)),
                )
                .child(
                    button(t, BtnKind::Secondary, Some(Ic::Folder), "选择文件…", 34., true)
                        .id("import-pick")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.pick_import_file(window, cx)
                        })),
                )
                .children(if app.import_source == ImportSource::PostmanBackup {
                    Some(
                        button(t, BtnKind::Secondary, Some(Ic::Folder), "选择目录…", 34., true)
                            .id("import-pick-dir")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_import_directory(window, cx)
                            })),
                    )
                } else {
                    None
                })
                .child(action_button),
        )
        .child(
            div().child(paragraph(file_hint, 10.5, t.text_faint)),
        );
    if let Some(job) = &app.import_job {
        let stage_label = job.stage.label();
        let source_label = match job.source {
            ImportSource::Postman => "Postman Collection",
            ImportSource::OpenApi => "OpenAPI / Swagger",
            ImportSource::Har => "HAR 抓包",
            ImportSource::PostmanBackup => "Postman 备份",
        };
        let filled = ((job.percent as usize * 40 + 99) / 100).clamp(1, 40);
        let mut bar = row().w_full().h(px(6.)).gap(px(3.));
        for i in 0..40 {
            bar = bar.child(
                div()
                    .flex_1()
                    .h_full()
                    .rounded(px(2.))
                    .bg(if i < filled { t.accent } else { t.line }),
            );
        }
        let detail = match job.stage {
            ImportJobStage::Reading => {
                if job.total_bytes > 0 {
                    format!(
                        "已读取 {} / {} · 后台读取中，不阻塞界面；可随时取消",
                        human_bytes(job.bytes_read),
                        human_bytes(job.total_bytes)
                    )
                } else {
                    "正在打开文件并读取内容…".to_string()
                }
            }
            ImportJobStage::Parsing => format!(
                "已读取 {} · 正在后台解析 {}，不阻塞界面；可随时取消",
                human_bytes(job.total_bytes),
                source_label
            ),
            ImportJobStage::Building => {
                "正在整理请求 / 文件夹 / 脚本并生成预览…".to_string()
            }
        };
        card = card.child(
            col()
                .gap(px(6.))
                .p(px(9.))
                .rounded(px(8.))
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(
                    row()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            row()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(6.))
                                .child(icon(Ic::Clock, t.accent_text, 12.))
                                .child(semibold(stage_label, 11.5, t.text))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(normal(job.file_name.clone(), 10.5, t.text_muted).truncate()),
                                ),
                        )
                        .child(mono(
                            format!("{}%", job.percent),
                            11.,
                            t.accent_text,
                            FontWeight::SEMIBOLD,
                        )),
                )
                .child(bar)
                .child(div().min_w(px(0.)).child(paragraph(detail, 10., t.text_muted))),
        );
    }
    if let Some(preview) = &app.import_preview {
        card = card.child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Check, t.ok, 12.))
                .child(
                    mono(
                        preview.source_name.clone(),
                        11.,
                        t.text_2,
                        FontWeight::MEDIUM,
                    )
                    .truncate(),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .min_w(px(0.))
                        .child(normal(preview.source_path.clone(), 10.5, t.text_faint).truncate()),
                ),
        );
    }
    card.into_any_element()
}

fn error_box(err: &str, t: &Tokens) -> AnyElement {
    row()
        .flex_none()
        .items_start()
        .mx(px(18.))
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
                .child(paragraph(err.to_string(), 11., t.danger_text)),
        )
        .into_any_element()
}

fn backup_summary(backup: &apilogue_core::PostmanDump, t: &Tokens) -> AnyElement {
    row()
        .mx(px(18.))
        .mt(px(10.))
        .p(px(11.))
        .items_start()
        .gap(px(9.))
        .rounded(px(10.))
        .bg(t.accent_soft)
        .border_1()
        .border_color(t.accent_line)
        .child(icon(Ic::Package, t.accent_text, 14.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(semibold(
                    format!(
                        "Postman 备份：{} 个集合 · {} 个环境 · {} 个全局变量块（共 {} 个请求）",
                        backup.collections.len(),
                        backup.environments.len(),
                        backup.globals.len(),
                        backup.total_requests()
                    ),
                    12.,
                    t.accent_text,
                ))
                .child(paragraph(
                    "导入时每个集合新建为独立集合（同名自动追加序号），环境追加到环境列表，全局变量按 key 合并到全局作用域；确认前不会写入本地数据。"
                        .to_string(),
                    10.5,
                    t.text_muted,
                )),
        )
        .into_any_element()
}

fn preview_summary(collection: &PostmanCollection, t: &Tokens) -> AnyElement {
    let scripts = count_scripts(collection);
    row()
        .flex_none()
        .gap(px(8.))
        .px(px(18.))
        .pt(px(12.))
        .child(stat_box(t, collection.requests.len().to_string(), "请求", false))
        .child(stat_box(t, collection.folders.to_string(), "文件夹", false))
        .child(stat_box(t, collection.variables.len().to_string(), "变量", false))
        .child(stat_box(t, scripts.to_string(), "脚本", false))
        .child(stat_box(
            t,
            collection.warnings.len().to_string(),
            "兼容性提示",
            !collection.warnings.is_empty(),
        ))
        .into_any_element()
}

fn compat_card(collection: &PostmanCollection, t: &Tokens) -> AnyElement {
    let scripts = count_scripts(collection);
    let raw = count_body(collection, 1);
    let form_data = count_body(collection, 2);
    let urlencoded = count_body(collection, 3);
    let file = count_body(collection, 4);
    let graphql = count_body(collection, 5);
    let bearer = count_auth(collection, "bearer");
    let basic = count_auth(collection, "basic");
    let apikey = count_auth(collection, "apikey");
    let unsupported_auth = count_auth(collection, "unsupported");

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
        .child(normal("解析阶段实时生成", 11., t.text_faint));

    let mut body = col();
    body = body.child(compat_row(
        Ic::Folder,
        t.text_muted,
        format!(
            "文件夹 {} 个 — 重建为嵌套文件夹树（支持折叠、文件夹级脚本与嵌套新建）",
            collection.folders
        ),
        None,
        false,
        t,
    ));
    body = body.child(compat_row(
        Ic::Check,
        t.ok,
        format!(
            "请求体：raw {raw} · form-data {form_data} · urlencoded {urlencoded} · file {file} · GraphQL {graphql}"
        ),
        None,
        true,
        t,
    ));
    body = body.child(compat_row(
        if unsupported_auth > 0 { Ic::Alert } else { Ic::Check },
        if unsupported_auth > 0 { t.warn } else { t.ok },
        format!("认证：Bearer {bearer} · Basic {basic} · API Key {apikey}"),
        (unsupported_auth > 0).then(|| format!("{unsupported_auth} 个不支持")),
        true,
        t,
    ));
    let script_report = postman_script_compat(collection);
    let script_ok = !script_report.has_issues();
    let mut script_summary = if script_report.scripts_scanned == 0 {
        "无脚本".to_string()
    } else if script_report.require_modules.is_empty() {
        format!(
            "已扫描 {} 段，未使用 require()",
            script_report.scripts_scanned
        )
    } else {
        format!(
            "已扫描 {} 段 · require 支持 {}/{}",
            script_report.scripts_scanned,
            script_report.supported_require_count(),
            script_report.require_modules.len()
        )
    };
    if !script_ok {
        script_summary.push_str(&format!(" · 不兼容 {} 项", script_report.warnings.len()));
    }
    body = body.child(compat_row(
        if script_ok { Ic::Check } else { Ic::Alert },
        if script_ok { t.ok } else { t.warn },
        format!("脚本：Pre-request / Tests 共 {scripts} 段 — 请求与集合脚本原文保留（{script_summary}）"),
        Some(if script_ok { "兼容".into() } else { "需关注".into() }),
        true,
        t,
    ));
    for warning in script_report.warnings.iter().take(4) {
        body = body.child(compat_row(
            Ic::Alert,
            t.warn,
            warning.clone(),
            None,
            false,
            t,
        ));
    }
    if script_report.warnings.len() > 4 {
        body = body.child(compat_row(
            Ic::Alert,
            t.warn,
            format!(
                "另有 {} 项脚本兼容性提示将在导入结果中保留",
                script_report.warnings.len() - 4
            ),
            None,
            false,
            t,
        ));
    }
    let var_note = if collection.variables.is_empty() {
        "无集合变量".to_string()
    } else {
        format!("写入集合「{}」的集合变量", collection.name)
    };
    body = body.child(compat_row(
        Ic::Check,
        t.ok,
        format!("集合变量：{} 个", collection.variables.len()),
        Some(var_note),
        true,
        t,
    ));
    if collection.warnings.is_empty() {
        body = body.child(compat_row(
            Ic::Check,
            t.ok,
            "未发现需要降级处理的内容",
            None,
            true,
            t,
        ));
    } else {
        for warning in collection.warnings.iter().take(8) {
            body = body.child(compat_row(
                Ic::Alert,
                t.warn,
                warning.clone(),
                None,
                true,
                t,
            ));
        }
        if collection.warnings.len() > 8 {
            body = body.child(compat_row(
                Ic::Alert,
                t.warn,
                format!("另有 {} 条兼容性提示将在导入结果中保留", collection.warnings.len() - 8),
                None,
                true,
                t,
            ));
        }
    }

    col()
        .flex_none()
        .mx(px(18.))
        .mt(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(head)
        .child(body)
        .into_any_element()
}

fn preview_box(collection: &PostmanCollection, t: &Tokens) -> AnyElement {
    let total = collection.requests.len();
    let shown = total.min(8);
    let head = row()
        .flex_none()
        .h(px(32.))
        .px(px(11.))
        .gap(px(7.))
        .bg(t.bg_2)
        .border_b_1()
        .border_color(t.line)
        .child(icon(Ic::Layers, t.text_muted, 13.))
        .child(semibold(format!("导入预览 · {}", collection.name), 11.5, t.text_2))
        .child(div().flex_1())
        .child(normal(
            if total > shown {
                format!("展示前 {shown} 个请求（共 {total} 个）")
            } else {
                format!("共 {total} 个请求")
            },
            11.,
            t.text_faint,
        ));

    let mut list = col().px(px(11.)).py(px(6.)).gap(px(1.));
    for req in collection.requests.iter().take(8) {
        let core = CoreMethod::from_name(&req.method).unwrap_or(CoreMethod::Get);
        let m = ui_method(core);
        let label = if req.folder.is_empty() {
            req.name.clone()
        } else {
            format!("{} / {}", req.folder.join(" / "), req.name)
        };
        list = list.child(
            row()
                .h(px(27.))
                .gap(px(7.))
                .child(method_tag(t, m, 17., 34., 9.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(normal(label, 12., t.text_2).truncate()),
                )
                .child(
                    div()
                        .w(px(300.))
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(
                            mono(
                                if req.url.is_empty() { "(无 URL)" } else { &req.url },
                                10.5,
                                t.text_faint,
                                FontWeight::NORMAL,
                            )
                            .truncate(),
                        ),
                ),
        );
    }

    col()
        .flex_none()
        .mx(px(18.))
        .mt(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .child(head)
        .child(list)
        .into_any_element()
}

fn options(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let mut chips = row().gap(px(6.));
    for policy in ConflictHandling::ALL {
        let active = app.import_conflict_policy == policy;
        let base = row()
            .id(SharedString::from(format!("import-conflict-{}", policy.id())))
            .h(px(30.))
            .px(px(9.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_import_conflict_policy(policy, cx)),
            );
        let chip = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 10.))
                .child(semibold(format!("同名{}", policy.label()), 11.5, t.text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(format!("同名{}", policy.label()), 11.5, t.text_muted))
        };
        chips = chips.child(chip);
    }
    row()
        .flex_none()
        .items_start()
        .gap(px(12.))
        .px(px(18.))
        .pt(px(12.))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(6.))
                .child(normal("同名集合 / 环境冲突处理（IO-09）", 11., t.text_muted))
                .child(chips)
                .child(paragraph(app.import_conflict_policy.description(), 10.5, t.text_faint)),
        )
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(6.))
                .child(normal("凭据处理", 11., t.text_muted))
                .child(
                    row()
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(7.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.line)
                        .child(normal(
                            "Bearer / Basic / API Key 按集合原文导入，请自行确认敏感值",
                            11.,
                            t.text_faint,
                        )),
                ),
        )
        .into_any_element()
}

fn done_view(done: &ImportDone, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let mut card = col()
        .mx(px(18.))
        .mt(px(14.))
        .p(px(16.))
        .gap(px(12.))
        .rounded(px(12.))
        .bg(t.bg_2)
        .border_1()
        .border_color(t.accent_line)
        .child(
            row()
                .gap(px(11.))
                .child(icon_box(Ic::Check, t.accent_text, 18., 36., 10., t.accent_soft))
                .child(
                    col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(bold("导入完成", 15., t.text))
                        .child(normal(
                            format!("集合「{}」已写入本地，可在工作区集合树中查看", done.collection_name),
                            11.5,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            row()
                .gap(px(8.))
                .child(stat_box(t, done.requests.to_string(), "已导入请求", false))
                .child(stat_box(t, done.variables.to_string(), "集合变量", false))
                .child(stat_box(t, done.scripts.to_string(), "脚本原文", false))
                .child(stat_box(
                    t,
                    done.warnings.len().to_string(),
                    "兼容性提示",
                    !done.warnings.is_empty(),
                )),
        );
    if done.backup {
        card = card.child(
            row()
                .items_start()
                .gap(px(6.))
                .child(icon(Ic::Globe, t.accent_text, 13.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        match &done.env_name {
                            Some(env) => format!(
                                "备份中的环境（首个「{env}」）已追加到环境列表，全局变量已按 key 合并到全局作用域；当前激活环境保持不变，可在环境与变量页继续编辑。"
                            ),
                            None => "备份中的全局变量已按 key 合并到全局作用域；当前激活环境保持不变，可在环境与变量页继续编辑。".to_string(),
                        },
                        11.5,
                        t.text_2,
                    )),
                ),
        );
    } else if let Some(env) = &done.env_name {
        card = card.child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Globe, t.accent_text, 13.))
                .child(normal(
                    format!("集合变量已导入为新环境「{env}」并设为当前激活环境，可在环境与变量页继续编辑"),
                    11.5,
                    t.text_2,
                )),
        );
    } else if done.variables > 0 {
        card = card.child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Layers, t.accent_text, 13.))
                .child(normal(
                    format!(
                        "已导入 {} 个集合变量，可在集合配置中查看和编辑；请求可通过 {{{{变量名}}}} 或 pm.collectionVariables 直接引用",
                        done.variables
                    ),
                    11.5,
                    t.text_2,
                )),
        );
    }
    if done.warnings.is_empty() {
        card = card.child(
            row()
                .gap(px(6.))
                .child(icon(Ic::Check, t.ok, 13.))
                .child(normal("未发现兼容性问题，所有请求均已按原文导入", 11.5, t.text_2)),
        );
    } else {
        let mut list = col().gap(px(4.));
        for warning in done.warnings.iter().take(10) {
            list = list.child(
                row()
                    .items_start()
                    .gap(px(6.))
                    .child(icon(Ic::Alert, t.warn, 12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(paragraph(warning.clone(), 11., t.warn_text)),
                    ),
            );
        }
        card = card.child(list);
    }
    card.child(
        row()
            .gap(px(8.))
            .child(
                button(t, BtnKind::Primary, Some(Ic::ArrowRight), "前往工作区", 32., false)
                    .id("import-go")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.go_imported_request(window, cx);
                    })),
            )
            .child(
                button(t, BtnKind::Secondary, None, "继续导入", 32., false)
                    .id("import-continue")
                    .on_click(cx.listener(|this, _, _, cx| this.clear_import(cx))),
            ),
    )
    .into_any_element()
}

fn footer(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let mut row_el = row()
        .flex_none()
        .mt(px(12.))
        .border_t_1()
        .border_color(t.line)
        .px(px(18.))
        .py(px(12.))
        .gap(px(8.))
        .child(icon(Ic::Shield, t.text_faint, 12.))
        .child(normal(
            "解析仅在本机进行；导入失败不会修改现有集合与请求",
            11.,
            t.text_faint,
        ))
        .child(div().flex_1());
    if app.import_done.is_some() {
        row_el = row_el
            .child(
                button(t, BtnKind::Primary, Some(Ic::ArrowRight), "前往工作区", 32., false)
                    .id("import-go-2")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.go_imported_request(window, cx);
                    })),
            )
            .child(
                button(t, BtnKind::Secondary, None, "继续导入", 32., false)
                    .id("import-continue-2")
                    .on_click(cx.listener(|this, _, _, cx| this.clear_import(cx))),
            );
    } else {
        row_el = row_el.child(
            button(t, BtnKind::Secondary, None, "清空", 32., false)
                .id("import-clear")
                .on_click(cx.listener(|this, _, _, cx| this.clear_import(cx))),
        );
        if let Some(preview) = &app.import_preview {
            let label = if preview.backup.is_some() {
                format!("导入备份（{} 个请求）", preview.collection.requests.len())
            } else {
                format!("导入 {} 个请求", preview.collection.requests.len())
            };
            row_el = row_el.child(
                button(t, BtnKind::Primary, Some(Ic::Upload), &label, 32., false)
                    .id("import-submit")
                    .on_click(cx.listener(|this, _, window, cx| this.submit_import(window, cx))),
            );
        } else {
            row_el = row_el.child(
                div()
                    .h(px(32.))
                    .px(px(13.))
                    .rounded(px(8.))
                    .bg(t.bg_2)
                    .border_1()
                    .border_color(t.line)
                    .flex()
                    .items_center()
                    .child(normal("导入请求", 12.5, t.text_faint)),
            );
        }
    }
    row_el.into_any_element()
}

fn dialog_card(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let stage = if app.import_done.is_some() {
        3
    } else if app.import_preview.is_some() {
        2
    } else {
        1
    };
    let mut middle = col().w_full().pb(px(6.));
    if let Some(done) = &app.import_done {
        middle = middle.child(done_view(done, t, cx));
    } else {
        middle = middle.child(source_card(app, t, cx));
        if let Some(notice) = &app.import_notice {
            middle = middle.child(notice_box(notice, t));
        }
        if let Some(err) = &app.import_error {
            middle = middle.child(error_box(err, t));
        }
        if let Some(preview) = &app.import_preview {
            let collection = &preview.collection;
            middle = middle.child(preview_summary(collection, t));
            if let Some(backup) = &preview.backup {
                middle = middle.child(backup_summary(backup, t));
            }
            middle = middle
                .child(compat_card(collection, t))
                .child(preview_box(collection, t))
                .child(options(app, &t, cx));
        }
    }

    let drop_t = *t;
    card(t)
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(stepper(t, stage))
        .child(
            row()
                .flex_none()
                .gap(px(6.))
                .px(px(18.))
                .pt(px(12.))
                .child(source_tab(
                    app,
                    t,
                    ImportSource::Postman,
                    Ic::Package,
                    "Postman Collection",
                    cx,
                ))
                .child(src_tab(t, Ic::Database, "配置数据包 .apilogue", false))
                .child(src_tab(t, Ic::Terminal, "cURL（工作区侧栏）", false))
                .child(source_tab(
                    app,
                    t,
                    ImportSource::OpenApi,
                    Ic::Braces,
                    "OpenAPI / Swagger",
                    cx,
                ))
                .child(source_tab(
                    app,
                    t,
                    ImportSource::Har,
                    Ic::Wifi,
                    "HAR 抓包",
                    cx,
                ))
                .child(source_tab(
                    app,
                    t,
                    ImportSource::PostmanBackup,
                    Ic::Package,
                    "Postman 备份",
                    cx,
                )),
        )
        .child(
            div()
                .id("import-body-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                    this.accept_import_drop(paths.paths(), window, cx);
                }))
                .drag_over::<ExternalPaths>(move |style, _, _, _| {
                    style.bg(drop_t.accent_soft).border_color(drop_t.accent)
                })
                .child(middle),
        )
        .child(footer(app, t, cx))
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

fn aside(app: &ApilogueApp, t: &Tokens, cx: &mut Context<ApilogueApp>) -> AnyElement {
    let preview = app.import_preview.as_ref().map(|p| &p.collection);
    let backup_view = app.import_preview.as_ref().and_then(|p| p.backup.as_ref());
    let done = app.import_done.as_ref();
    let req_count = preview
        .map(|c| c.requests.len())
        .or_else(|| done.map(|d| d.requests));
    let var_count = preview
        .map(|c| c.variables.len())
        .or_else(|| done.map(|d| d.variables));
    let script_count = preview.map(count_scripts).or_else(|| done.map(|d| d.scripts));
    let folder_count = preview.map(|c| c.folders);
    let warn_count = preview
        .map(|c| c.warnings.len())
        .or_else(|| done.map(|d| d.warnings.len()));
    let fmt = |v: Option<usize>| v.map(|n| n.to_string()).unwrap_or_else(|| "—".to_string());

    let pkg_row = |ic: Ic, label: &'static str, value: String, warn: bool| -> AnyElement {
        row()
            .h(px(30.))
            .gap(px(8.))
            .child(icon(ic, t.text_faint, 13.))
            .child(normal(label, 12., t.text_2))
            .child(div().flex_1())
            .child(mono(
                value,
                10.5,
                if warn { t.warn_text } else { t.text_faint },
                FontWeight::MEDIUM,
            ))
            .into_any_element()
    };

    let new_collections = preview.map(|_| {
        backup_view
            .map(|backup| backup.collections.len())
            .unwrap_or(1)
    });
    let mut pkg_col = col()
        .px(px(12.))
        .pt(px(8.))
        .child(pkg_row(Ic::Layers, "新集合", fmt(new_collections), false))
        .child(pkg_row(Ic::File, "请求", fmt(req_count), false))
        .child(pkg_row(Ic::Folder, "文件夹", fmt(folder_count), false))
        .child(pkg_row(Ic::Braces, "脚本原文", fmt(script_count), false))
        .child(pkg_row(Ic::Globe, "集合变量", fmt(var_count), false));
    if let Some(backup) = backup_view {
        pkg_col = pkg_col
            .child(pkg_row(
                Ic::Globe,
                "环境",
                fmt(Some(backup.environments.len())),
                false,
            ))
            .child(pkg_row(
                Ic::Database,
                "全局变量块",
                fmt(Some(backup.globals.len())),
                false,
            ));
    }
    let pkg_card = card(t)
        .child(side_head(t, Ic::Package, "将导入的内容", Some("解析结果")))
        .child(pkg_col.child(pkg_row(
            Ic::Alert,
            "兼容性提示",
            fmt(warn_count),
            warn_count.unwrap_or(0) > 0,
        )))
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
        .child(side_head(t, Ic::Info, "导入规则", None))
        .child(rule("新集合：", "始终作为新集合导入，同名时自动追加序号，不覆盖已有集合。"))
        .child(rule("文件夹：", "重建为可嵌套文件夹树，保留名称与层级，可折叠并支持文件夹级脚本继承。"))
        .child(rule("变量与安全：", "集合变量写入新集合（集合配置 → 变量），可用 {{变量}} 引用；Bearer / Basic / API Key 安全方案映射为集合或请求授权并生成对应空值变量。"))
        .child(rule("脚本：", "请求级与集合级 Pre-request / Tests 原文保留，发送与运行器按 集合 → 请求 真实执行。"))
        .child(div().h(px(12.)));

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
                .child(semibold("本机解析 · 失败不改数据", 12., t.text))
                .child(paragraph(
                    "文件只在本机读取；解析失败或未确认时不会写入集合、环境或 state.json。导入成功后集合与变量环境会随 WebDAV 同步。",
                    11.,
                    t.text_muted,
                )),
        )
        .into_any_element();

    let mut export_rows = col().px(px(8.)).pt(px(8.)).gap(px(2.));
    if app.collections.is_empty() {
        export_rows = export_rows.child(
            div()
                .px(px(6.))
                .py(px(8.))
                .child(normal("还没有集合可导出", 11.5, t.text_faint)),
        );
    } else {
        for collection in &app.collections {
            let cid = collection.id.clone();
            let count_label = format!("{} 请求", collection.requests.len());
            export_rows = export_rows.child(
                row()
                    .id(SharedString::from(format!("col-export-{}", collection.id)))
                    .h(px(32.))
                    .px(px(8.))
                    .gap(px(8.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_3))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.export_collection_postman(&cid, window, cx)
                    }))
                    .child(icon(Ic::Folder, t.accent_text, 13.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(raw_normal(collection.name.clone(), 11.5, t.text_2).truncate()),
                    )
                    .child(mono(
                        count_label,
                        10.,
                        t.text_faint,
                        FontWeight::MEDIUM,
                    ))
                    .child(icon(Ic::Download, t.text_muted, 13.)),
            );
        }
    }
    if let Some((ok, msg)) = &app.collection_export_feedback {
        let color = if *ok { t.accent_text } else { t.danger_text };
        export_rows = export_rows.child(
            row()
                .items_start()
                .mt(px(6.))
                .px(px(6.))
                .gap(px(6.))
                .child(icon(if *ok { Ic::Check } else { Ic::Alert }, color, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(msg.clone(), 10.5, color)),
                ),
        );
    }
    let export_secrets_toggle = row()
        .id("export-secrets-toggle")
        .items_start()
        .mx(px(10.))
        .mt(px(8.))
        .px(px(9.))
        .py(px(8.))
        .gap(px(9.))
        .rounded(px(8.))
        .bg(if app.export_include_secrets {
            t.danger_soft
        } else {
            t.panel_2
        })
        .border_1()
        .border_color(if app.export_include_secrets {
            t.warn
        } else {
            t.line
        })
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_export_include_secrets(cx)))
        .child(checkbox_box(app.export_include_secrets, &t))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold("包含敏感值", 11.5, t.text))
                .child(paragraph(
                    if app.export_include_secrets {
                        "将明文写入 Auth / 敏感 Headers / Secret 或敏感变量 / 敏感 Query 参数；请妥善保管导出文件。"
                    } else {
                        "默认将字面量 Auth / 敏感 Headers / Secret 或敏感变量 / 敏感 Query 参数掩码为 ***，{{变量}} 模板保留。"
                    },
                    10.,
                    if app.export_include_secrets {
                        t.danger_text
                    } else {
                        t.text_muted
                    },
                )),
        );

    let export_card = card(t)
        .child(side_head(
            t,
            Ic::Download,
            "导出集合（Postman v2.1）",
            Some("点击下载"),
        ))
        .child(export_secrets_toggle)
        .child(export_rows)
        .child(div().h(px(10.)));

    let mut bundle_body = col()
        .px(px(12.))
        .pt(px(8.))
        .gap(px(8.))
        .child(paragraph(
            "备份 / 迁移集合、环境、全局变量与工作区设置（支持 .apilogue JSON 或 ZIP 数据包）；导入前可预览并选择合并、覆盖或另存为副本。",
            10.5,
            t.text_muted,
        ))
        .child(
            row()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Download), "导出数据包", 28., true)
                        .id("bundle-export-open")
                        .on_click(
                            cx.listener(|this, _, _, cx| this.open_bundle_export(cx)),
                        ),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Upload), "导入数据包", 28., true)
                        .id("bundle-import-open")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.import_bundle_file(window, cx)
                        })),
                ),
        );
    if let Some((ok, msg)) = &app.bundle_feedback {
        let color = if *ok { t.accent_text } else { t.danger_text };
        bundle_body = bundle_body.child(
            row()
                .items_start()
                .px(px(2.))
                .gap(px(6.))
                .child(icon(if *ok { Ic::Check } else { Ic::Alert }, color, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(msg.clone(), 10.5, color)),
                ),
        );
    }
    let bundle_card = card(t)
        .child(side_head(
            t,
            Ic::Package,
            "配置数据包 .apilogue / ZIP",
            Some("备份 / 迁移"),
        ))
        .child(bundle_body)
        .child(div().h(px(10.)));

    let mut batch_body = col()
        .px(px(12.))
        .pt(px(8.))
        .gap(px(8.))
        .child(paragraph(
            "按所选集合批量导出为 Postman v2.1 JSON，并在目标文件同名时按策略处理（重命名 / 覆盖 / 跳过）；导入与批量导出都会生成可复制、可保存的结果报告。",
            10.5,
            t.text_muted,
        ))
        .child(
            row()
                .gap(px(8.))
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Download),
                        "批量导出…",
                        28.,
                        true,
                    )
                    .id("batch-export-open")
                    .on_click(cx.listener(|this, _, _, cx| this.open_batch_export(cx))),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::File), "查看报告", 28., true)
                        .id("batch-report-open")
                        .on_click(cx.listener(|this, _, _, cx| this.open_batch_report(cx))),
                ),
        );
    if let Some(report) = &app.batch_report {
        let summary = report.summary_label();
        let stamp = crate::app::format_backup_stamp(report.timestamp_ms);
        batch_body = batch_body.child(
            col()
                .gap(px(2.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(semibold(report.title.clone(), 11., t.text_2))
                .child(paragraph(summary, 10., t.text_muted))
                .child(mono(format!("{stamp} UTC"), 9.5, t.text_faint, FontWeight::NORMAL)),
        );
    } else {
        batch_body = batch_body.child(normal("暂无导入 / 导出报告", 10.5, t.text_faint));
    }
    let batch_card = card(t)
        .child(side_head(t, Ic::Layers, "批量导出与报告", Some("IO-09")))
        .child(batch_body)
        .child(div().h(px(10.)));

    let content = col()
        .w(px(292.))
        .min_w(px(292.))
        .max_w(px(292.))
        .gap(px(12.))
        .child(pkg_card.into_any_element())
        .child(bundle_card.into_any_element())
        .child(batch_card.into_any_element())
        .child(export_card.into_any_element())
        .child(rule_card.into_any_element())
        .child(tip);

    div()
        .id("import-aside-scroll")
        .flex_none()
        .w(px(292.))
        .h_full()
        .overflow_y_scroll()
        .child(content)
        .into_any_element()
}

/* ----------------------------- config bundle (.apilogue) ----------------------------- */

/// Modal for choosing what to include when exporting a `.apilogue` bundle (IO-10).
pub fn bundle_export_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let request_count: usize = app.collections.iter().map(|c| c.requests.len()).sum();
    let history_count = app.history.len();

    let checkbox = |checked: bool| -> AnyElement {
        if checked {
            div()
                .flex_none()
                .size(px(16.))
                .rounded(px(4.))
                .bg(t.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Ic::Check, t.on_accent, 10.))
                .into_any_element()
        } else {
            div()
                .flex_none()
                .size(px(16.))
                .rounded(px(4.))
                .bg(t.input)
                .border_1()
                .border_color(t.line_3)
                .into_any_element()
        }
    };

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Package, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("导出配置数据包", 14., t.text))
                        .child(normal(
                            "集合 / 环境 / 全局变量 / 工作区设置 · .apilogue JSON / ZIP",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("bundle-export-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_bundle_export(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let toggle_card = |checked: bool| -> Div {
        row()
            .items_start()
            .gap(px(10.))
            .p(px(10.))
            .rounded(px(9.))
            .bg(t.panel_2)
            .border_1()
            .border_color(t.line)
            .hover(move |s| s.border_color(t.accent_line))
            .child(checkbox(checked))
    };

    let history_row = toggle_card(app.bundle_export_include_history)
        .id("bundle-toggle-history")
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_bundle_export_history(cx)))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold("包含历史记录", 12., t.text))
                .child(paragraph(
                    format!(
                        "当前有 {history_count} 条请求历史；默认不导出，避免把业务数据带入备份。"
                    ),
                    10.5,
                    t.text_muted,
                )),
        );

    let credentials_row = toggle_card(app.bundle_export_include_credentials)
        .id("bundle-toggle-credentials")
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_bundle_export_credentials(cx)))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(semibold("包含凭据（明文）", 12., t.text))
                .child(paragraph(
                    "默认剔除 Auth Token / 密码 / API Key、Secret 变量值与 WebDAV 密码；仅在本机迁移且确认文件安全时开启。",
                    10.5,
                    t.text_muted,
                )),
        );

    let password_input = Input::new(&app.bundle_export_password_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(12.))
        .text_color(t.text);
    let password_row = col()
        .gap(px(5.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .gap(px(6.))
                .items_center()
                .child(icon(Ic::Lock, t.text_muted, 12.))
                .child(semibold("加密密码（可选）", 12., t.text))
                .child(normal(
                    if app.bundle_export_zip {
                        "ZIP 格式暂不支持密码加密；请改用 JSON 格式或留空密码"
                    } else {
                        "留空 = 明文 JSON；设置后 AES-256-GCM + PBKDF2 加密"
                    },
                    10.,
                    t.text_faint,
                )),
        )
        .child(
            row()
                .h(px(32.))
                .px(px(9.))
                .rounded(px(8.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .child(password_input),
        );

    let signing_input = Input::new(&app.bundle_export_signing_key_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(11.5))
        .text_color(t.text);
    let signing_row = col()
        .gap(px(5.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .items_center()
                .gap(px(6.))
                .child(icon(Ic::Lock, t.text_muted, 12.))
                .child(semibold("来源签名私钥（可选）", 12., t.text))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "Ed25519 PKCS#8 Base64；留空不签名；私钥仅保存在本次会话内存",
                        10.,
                        t.text_faint,
                    )),
                )
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Refresh), "生成密钥", 26., true)
                        .id("bundle-signing-generate")
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.generate_bundle_signing_key(window, cx)
                            }),
                        ),
                ),
        )
        .child(
            row()
                .h(px(32.))
                .px(px(9.))
                .rounded(px(8.))
                .bg(t.input)
                .border_1()
                .border_color(t.line)
                .child(signing_input),
        );

    let credential_note: AnyElement = if app.bundle_export_include_credentials {
        row()
            .items_start()
            .gap(px(7.))
            .p(px(10.))
            .rounded(px(9.))
            .bg(t.danger_soft)
            .border_1()
            .border_color(alpha_hex(0xf87171, 0.28))
            .child(icon(Ic::Alert, t.danger_text, 13.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "将明文包含凭据：工作区与请求 Auth 的 Token / 密码 / API Key、标记为 Secret 的环境与全局变量值、WebDAV 密码。请妥善保管导出文件。",
                    10.5,
                    t.danger_text,
                )),
            )
            .into_any_element()
    } else {
        row()
            .items_start()
            .gap(px(7.))
            .p(px(10.))
            .rounded(px(9.))
            .bg(t.panel_2)
            .border_1()
            .border_color(t.line)
            .child(icon(Ic::Info, t.text_faint, 13.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "默认安全导出：Auth 字面量凭据与 Secret 变量值会清空（{{变量}} 引用保留），WebDAV 密码不导出。",
                    10.5,
                    t.text_muted,
                )),
            )
            .into_any_element()
    };

    let summary = row()
        .gap(px(8.))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(9.))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.line)
        .child(paragraph(
            format!(
                "将导出：集合 {} · 请求 {} · 环境 {} · 全局变量 {}",
                app.collections.len(),
                request_count,
                app.environments.len(),
                app.globals.len()
            ),
            11.5,
            t.text_2,
        ));

    let format_chip = |zip: bool, label: &'static str, id: &'static str| -> AnyElement {
        let active = app.bundle_export_zip == zip;
        let base = row()
            .id(id)
            .h(px(26.))
            .px(px(10.))
            .gap(px(5.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_bundle_export_format(zip, cx)),
            );
        if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 10.))
                .child(semibold(label, 11., t.text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(label, 11., t.text_muted))
        }
        .into_any_element()
    };
    let format_row = col()
        .gap(px(5.))
        .child(normal("导出格式", 11., t.text_faint))
        .child(
            row()
                .gap(px(8.))
                .child(format_chip(false, "JSON (.apilogue)", "bundle-format-json"))
                .child(format_chip(true, "ZIP (.zip)", "bundle-format-zip")),
        );

    let footer = row()
        .justify_end()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("bundle-export-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close_bundle_export(cx))),
        )
        .child(
            button(
                &t,
                BtnKind::Primary,
                Some(Ic::Download),
                if app.bundle_export_zip { "导出 .zip" } else { "导出 .apilogue" },
                32.,
                false,
            )
                .id("bundle-export-save")
                .on_click(cx.listener(|this, _, window, cx| this.export_bundle_file(window, cx))),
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
                .w(px(620.))
                .rounded(px(14.))
                .bg(t.panel)
                .border_1()
                .border_color(t.line)
                .overflow_hidden()
                .child(header)
                .child(
                    col()
                        .px(px(16.))
                        .pt(px(8.))
                        .gap(px(10.))
                        .child(summary)
                        .child(format_row)
                        .child(history_row)
                        .child(credentials_row)
                        .child(password_row)
                        .child(signing_row)
                        .child(credential_note),
                )
                .child(footer),
        )
        .into_any_element()
}

/// Passphrase prompt for an encrypted `.apilogue` bundle (AES-256-GCM).
fn encrypted_bundle_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(pending) = &app.pending_encrypted_bundle else {
        return div().into_any_element();
    };
    let password_input = Input::new(&app.bundle_import_password_input)
        .appearance(false)
        .bordered(false)
        .focus_bordered(false)
        .h(px(30.))
        .w_full()
        .text_size(px(12.))
        .text_color(t.text);
    let mut body = col()
        .px(px(16.))
        .pt(px(4.))
        .pb(px(4.))
        .gap(px(10.))
        .child(
            row()
                .items_start()
                .gap(px(7.))
                .p(px(10.))
                .rounded(px(9.))
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line)
                .child(icon(Ic::Lock, t.accent_text, 13.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "此 .apilogue 文件已使用密码加密（AES-256-GCM · PBKDF2-HMAC-SHA256 100,000 次迭代）。请输入导出时设置的密码，解密后仍需通过 schema 与 SHA-256 校验。",
                        11.,
                        t.text_muted,
                    )),
                ),
        )
        .child(
            row()
                .h(px(36.))
                .px(px(10.))
                .rounded(px(8.))
                .bg(t.input)
                .border_1()
                .border_color(if pending.error.is_some() {
                    t.danger_text
                } else {
                    t.line
                })
                .child(password_input),
        );
    if let Some(error) = &pending.error {
        body = body.child(
            row()
                .items_start()
                .gap(px(6.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(t.danger_soft)
                .border_1()
                .border_color(alpha_hex(0xf87171, 0.28))
                .child(icon(Ic::Alert, t.danger_text, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(error.clone(), 10.5, t.danger_text)),
                ),
        );
    }
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Lock, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("打开加密配置数据包", 14., t.text))
                        .child(normal(
                            format!("{} · 需要密码解密", pending.file_name),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("bundle-encrypted-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_encrypted_bundle(window, cx)
                }))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );
    let footer = row()
        .justify_end()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("bundle-encrypted-cancel")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_encrypted_bundle(window, cx)
                })),
        )
        .child(
            button(&t, BtnKind::Primary, Some(Ic::Lock), "解密并预览", 32., false)
                .id("bundle-encrypted-submit")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.submit_encrypted_bundle(window, cx)
                })),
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
                .w(px(520.))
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

/// Modal shown after a `.apilogue` bundle parsed successfully; chooses IO-11 import mode.
pub fn bundle_import_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    if app.pending_bundle.is_none() {
        if app.pending_encrypted_bundle.is_some() {
            return encrypted_bundle_modal(app, &t, cx);
        }
        return div().into_any_element();
    }
    let Some(pending) = &app.pending_bundle else {
        return div().into_any_element();
    };
    let bundle = &pending.bundle;
    let requests: usize = bundle.collections.iter().map(|c| c.requests.len()).sum();
    let env_vars: usize = bundle.environments.iter().map(|e| e.variables.len()).sum();

    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Package, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("导入配置数据包", 14., t.text))
                        .child(normal(
                            format!("{} · 请选择导入方式", pending.file_name),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("bundle-import-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_pending_bundle(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let stats = row()
        .gap(px(8.))
        .child(stat_box(&t, bundle.collections.len().to_string(), "集合", false))
        .child(stat_box(&t, requests.to_string(), "请求", false))
        .child(stat_box(&t, format!("{}", bundle.environments.len()), "环境", false))
        .child(stat_box(&t, bundle.globals.len().to_string(), "全局变量", false));

    let integrity_ok = !bundle.checksum.is_empty();
    let checksum_preview: String = bundle.checksum.chars().take(12).collect();
    let integrity_text = if integrity_ok {
        format!(
            "Schema v{} · SHA-256 校验通过（{}…）",
            bundle.schema_version, checksum_preview
        )
    } else {
        format!(
            "Schema v{}（已从旧版兼容升级）· 旧版数据包未包含校验和，已按兼容规则读取",
            bundle.schema_version
        )
    };
    let mut meta = col()
        .gap(px(3.))
        .child(normal(
            format!(
                "数据包版本 v{} · 导出应用 Apilogue {} · 环境变量 {} 个{}",
                bundle.version,
                if bundle.app_version.trim().is_empty() {
                    "未知版本"
                } else {
                    bundle.app_version.as_str()
                },
                env_vars,
                if bundle.includes_history {
                    format!(" · 历史记录 {} 条", bundle.history.len())
                } else {
                    " · 不含历史记录".to_string()
                }
            ),
            11.,
            t.text_muted,
        ))
        .child(normal(
            integrity_text,
            11.,
            if integrity_ok { t.ok_text } else { t.warn_text },
        ))
        .child(normal(
            if bundle.includes_credentials {
                "包含明文凭据：Auth / Secret 变量 / WebDAV 密码会随数据包恢复。".to_string()
            } else {
                "数据包已剔除凭据：Auth 字面量与 Secret 变量值可能为空，导入后请按需补填。".to_string()
            },
            11.,
            if bundle.includes_credentials {
                t.warn_text
            } else {
                t.text_muted
            },
        ));
    if let Some(signature) = &bundle.signature {
        let fingerprint = apilogue_storage::bundle_public_key_fingerprint(&signature.public_key)
            .unwrap_or_else(|_| "无效公钥".to_string());
        meta = meta.child(normal(
            format!(
                "来源签名校验通过：{} · 公钥指纹 {}",
                signature.algorithm, fingerprint
            ),
            11.,
            t.ok_text,
        ));
    }
    for note in &bundle.validation_notes {
        meta = meta.child(normal(format!("兼容性提示：{note}"), 10.5, t.warn_text));
    }

    // IO-13: per-collection / per-environment checkboxes for incremental import.
    let total_cols = bundle.collections.len();
    let total_envs = bundle.environments.len();
    let selected_cols = bundle
        .collections
        .iter()
        .filter(|c| pending.selection.selects_collection(&c.id))
        .count();
    let selected_envs = bundle
        .environments
        .iter()
        .filter(|e| pending.selection.selects_environment(&e.id))
        .count();
    let all_selected = pending.selection.selects_all(bundle);
    let has_any_items = total_cols + total_envs > 0;

    let mut col_rows: Vec<AnyElement> = Vec::new();
    for (idx, collection) in bundle.collections.iter().enumerate() {
        let checked = pending.selection.selects_collection(&collection.id);
        let mut r = row()
            .id(SharedString::from(format!("bundle-pick-col-{idx}")))
            .w_full()
            .flex_none()
            .gap(px(8.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer()
            .hover(move |s| s.border_color(t.accent_line))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_bundle_collection(idx, cx)))
            .child(checkbox_box(checked, &t))
            .child(
                col()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .gap(px(2.))
                    .child(semibold(
                        collection.name.clone(),
                        11.5,
                        if checked { t.text } else { t.text_muted },
                    ))
                    .child(mono(
                        format!("{} 个请求 · {}", collection.requests.len(), collection.id),
                        9.5,
                        t.text_faint,
                        FontWeight::NORMAL,
                    )),
            );
        if checked {
            r = r.bg(t.accent_soft).border_color(t.accent_line);
        } else {
            r = r.bg(t.bg_2).border_color(t.line);
        }
        col_rows.push(r.into_any_element());
    }

    let mut env_rows: Vec<AnyElement> = Vec::new();
    for (idx, env) in bundle.environments.iter().enumerate() {
        let checked = pending.selection.selects_environment(&env.id);
        let mut r = row()
            .id(SharedString::from(format!("bundle-pick-env-{idx}")))
            .w_full()
            .flex_none()
            .gap(px(8.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(7.))
            .border_1()
            .cursor_pointer()
            .hover(move |s| s.border_color(t.accent_line))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_bundle_environment(idx, cx)))
            .child(checkbox_box(checked, &t))
            .child(
                col()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .gap(px(2.))
                    .child(semibold(
                        env.name.clone(),
                        11.5,
                        if checked { t.text } else { t.text_muted },
                    ))
                    .child(mono(
                        format!("{} 个变量 · {}", env.variables.len(), env.id),
                        9.5,
                        t.text_faint,
                        FontWeight::NORMAL,
                    )),
            );
        if checked {
            r = r.bg(t.accent_soft).border_color(t.accent_line);
        } else {
            r = r.bg(t.bg_2).border_color(t.line);
        }
        env_rows.push(r.into_any_element());
    }

    let pick_panel = |label: &'static str,
                      count_text: String,
                      list_id: &'static str,
                      rows: Vec<AnyElement>,
                      empty_text: &'static str|
     -> AnyElement {
        let mut list = col()
            .id(list_id)
            .w_full()
            .max_h(px(128.))
            .overflow_y_scroll()
            .gap(px(4.));
        if rows.is_empty() {
            list = list.items_center().py(px(10.)).child(normal(empty_text, 10.5, t.text_faint));
        } else {
            for r in rows {
                list = list.child(r);
            }
        }
        col()
            .flex_1()
            .min_w(px(0.))
            .gap(px(5.))
            .child(
                row()
                    .justify_between()
                    .child(semibold(label, 10.5, t.text_muted))
                    .child(mono(
                        count_text,
                        9.5,
                        t.text_faint,
                        FontWeight::NORMAL,
                    )),
            )
            .child(list)
            .into_any_element()
    };

    let (hint_icon, hint_color, hint_text) = if !has_any_items {
        (
            Ic::Info,
            t.text_muted,
            "数据包不含集合或环境，将仅导入全局变量 / 设置。".to_string(),
        )
    } else if !pending.selection.has_importable_selection(bundle) {
        (
            Ic::Alert,
            t.warn_text,
            "尚未选择任何集合或环境：请至少勾选一项后再导入。".to_string(),
        )
    } else if all_selected {
        (
            Ic::Check,
            t.text_faint,
            "已勾选全部集合与环境：三种导入方式都作用于完整数据包。".to_string(),
        )
    } else {
        (
            Ic::Info,
            t.accent_text,
            "增量模式：合并 / 另存为副本仅处理勾选项；覆盖本地在部分勾选时只覆盖所选项目，保留其余本地集合、环境、设置、全局变量与历史。".to_string(),
        )
    };

    let selection_section = col()
        .gap(px(7.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .justify_between()
                .child(
                    row()
                        .gap(px(7.))
                        .child(icon(Ic::Layers, t.accent_text, 13.))
                        .child(semibold("增量导入 · 选择要导入的项目", 11.5, t.text))
                        .child(mono(
                            format!("集合 {selected_cols}/{total_cols} · 环境 {selected_envs}/{total_envs}"),
                            9.5,
                            t.text_muted,
                            FontWeight::NORMAL,
                        )),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(
                            button(&t, BtnKind::Ghost, None, "全选", 24., true)
                                .id("bundle-select-all")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_all_bundle_items(true, cx)
                                })),
                        )
                        .child(
                            button(&t, BtnKind::Ghost, None, "清空", 24., true)
                                .id("bundle-select-none")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_all_bundle_items(false, cx)
                                })),
                        ),
                ),
        )
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(pick_panel(
                    "集合",
                    format!("已选 {selected_cols}/{total_cols}"),
                    "bundle-pick-cols-scroll",
                    col_rows,
                    "数据包不含集合",
                ))
                .child(pick_panel(
                    "环境",
                    format!("已选 {selected_envs}/{total_envs}"),
                    "bundle-pick-envs-scroll",
                    env_rows,
                    "数据包不含环境",
                )),
        )
        .child(
            row()
                .items_start()
                .gap(px(6.))
                .px(px(2.))
                .child(icon(hint_icon, hint_color, 11.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(hint_text, 10., hint_color)),
                ),
        );

    let modes = col()
        .gap(px(6.))
        .p(px(10.))
        .rounded(px(9.))
        .bg(t.panel_2)
        .border_1()
        .border_color(t.line)
        .child(
            row()
                .items_start()
                .gap(px(8.))
                .child(icon(Ic::Layers, t.accent_text, 13.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "合并导入：追加 id 不冲突的已选集合与环境，跳过重复项，保留本地工作区设置；数据包含历史时追加不重复的历史。",
                        11.,
                        t.text_muted,
                    )),
                ),
        )
        .child(
            row()
                .items_start()
                .gap(px(8.))
                .child(icon(Ic::Copy, t.accent_text, 13.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "另存为副本：为已选的集合与环境生成新 id 与「（副本）」名称，请求/文件夹 id 重新生成；全局变量重名自动加后缀；不改本地设置。",
                        11.,
                        t.text_muted,
                    )),
                ),
        )
        .child(
            row()
                .items_start()
                .gap(px(8.))
                .child(icon(Ic::Alert, t.warn_text, 13.))
                .child(
                    div().flex_1().min_w(px(0.)).child(paragraph(
                        "覆盖本地：全部勾选时用数据包完全替换集合、环境、全局变量、工作区设置与外观主题（仅当数据包含历史记录时替换本地历史）；部分勾选时只覆盖所选集合 / 环境，其余本地内容保持不变。",
                        11.,
                        t.text_muted,
                    )),
                ),
        );

    let replace_label = if all_selected { "覆盖本地" } else { "覆盖所选" };
    let footer = row()
        .justify_between()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Ghost, None, "取消", 32., false)
                .id("bundle-import-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close_pending_bundle(cx))),
        )
        .child(
            row()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Copy), "另存为副本", 32., false)
                        .id("bundle-apply-copy")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply_pending_bundle(BundleImportMode::Copy, window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::DangerSoft, Some(Ic::Alert), replace_label, 32., false)
                        .id("bundle-apply-replace")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply_pending_bundle(BundleImportMode::Replace, window, cx)
                        })),
                )
                .child(
                    button(&t, BtnKind::Primary, Some(Ic::Layers), "合并导入", 32., false)
                        .id("bundle-apply-merge")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply_pending_bundle(BundleImportMode::Merge, window, cx)
                        })),
                ),
        );

    let mut body = col()
        .px(px(16.))
        .pt(px(8.))
        .gap(px(10.))
        .child(stats)
        .child(meta);
    if let Some((ok, msg)) = &app.bundle_feedback {
        let (ic, fg, bg, border) = if *ok {
            (Ic::Check, t.ok_text, t.ok_soft, alpha_hex(0x34d399, 0.28))
        } else {
            (Ic::Alert, t.danger_text, t.danger_soft, alpha_hex(0xf87171, 0.28))
        };
        body = body.child(
            row()
                .items_start()
                .gap(px(7.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(bg)
                .border_1()
                .border_color(border)
                .child(icon(ic, fg, 12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(paragraph(msg.clone(), 10.5, fg)),
                ),
        );
    }
    body = body.child(selection_section).child(modes);

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .child(
            col()
                .w(px(760.))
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

/// IO-09: batch collection export modal (choose collections + conflict policy).
pub fn batch_export_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let selected_count = app
        .collections
        .iter()
        .filter(|c| app.batch_export_selected.contains(&c.id))
        .count();
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::Layers, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("批量导出集合", 14., t.text))
                        .child(normal(
                            "IO-09 · 按所选集合导出为 Postman v2.1 JSON，冲突按策略处理并生成报告",
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("batch-export-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_batch_export(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let mut list = col().w_full().gap(px(5.));
    if app.collections.is_empty() {
        list = list.child(
            row()
                .h(px(64.))
                .justify_center()
                .child(normal("还没有集合可导出", 11.5, t.text_faint)),
        );
    } else {
        for (idx, collection) in app.collections.iter().enumerate() {
            let cid = collection.id.clone();
            let selected = app.batch_export_selected.contains(&cid);
            let meta = format!(
                "{} 请求 · {} 文件夹",
                collection.requests.len(),
                collection.folders.len()
            );
            list = list.child(
                row()
                    .id(SharedString::from(format!("batch-export-pick-{idx}")))
                    .h(px(40.))
                    .px(px(10.))
                    .gap(px(9.))
                    .rounded(px(8.))
                    .bg(if selected {
                        t.accent_soft
                    } else {
                        t.panel_2
                    })
                    .border_1()
                    .border_color(if selected { t.accent_line } else { t.line })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_batch_export_collection(&cid, cx)
                    }))
                    .child(checkbox_box(selected, &t))
                    .child(icon(
                        Ic::Folder,
                        if selected {
                            t.accent_text
                        } else {
                            t.text_muted
                        },
                        14.,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(raw_normal(collection.name.clone(), 12., t.text_2).truncate()),
                    )
                    .child(mono(meta, 10., t.text_faint, FontWeight::NORMAL)),
            );
        }
    }

    let mut conflict_chips = row().gap(px(8.));
    for policy in ConflictHandling::ALL {
        let active = app.batch_export_conflict == policy;
        let base = row()
            .id(SharedString::from(format!("batch-conflict-{}", policy.id())))
            .h(px(30.))
            .px(px(10.))
            .gap(px(5.))
            .rounded(px(8.))
            .border_1()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_batch_export_conflict(policy, cx)),
            );
        let chip = if active {
            base.bg(t.accent_soft)
                .border_color(t.accent_line)
                .child(icon(Ic::Check, t.accent_text, 10.))
                .child(semibold(policy.label(), 11.5, t.text))
        } else {
            base.bg(t.input)
                .border_color(t.line)
                .child(normal(policy.label(), 11.5, t.text_muted))
        };
        conflict_chips = conflict_chips.child(chip);
    }

    let sensitive_note: AnyElement = if app.export_include_secrets {
        row()
            .items_start()
            .gap(px(7.))
            .p(px(9.))
            .rounded(px(8.))
            .bg(t.danger_soft)
            .border_1()
            .border_color(alpha_hex(0xf87171, 0.28))
            .child(icon(Ic::Alert, t.danger_text, 12.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "当前导出设置为「包含敏感值」：Auth / 敏感 Headers / 敏感变量与 Query 将明文写入文件，请妥善保管。",
                    10.5,
                    t.danger_text,
                )),
            )
            .into_any_element()
    } else {
        row()
            .items_start()
            .gap(px(7.))
            .p(px(9.))
            .rounded(px(8.))
            .bg(t.panel_2)
            .border_1()
            .border_color(t.line)
            .child(icon(Ic::Info, t.text_faint, 12.))
            .child(
                div().flex_1().min_w(px(0.)).child(paragraph(
                    "当前导出设置已脱敏：字面量敏感值写为 ***，{{变量}} 模板保留（可在右侧导出卡切换「包含敏感值」）。",
                    10.5,
                    t.text_muted,
                )),
            )
            .into_any_element()
    };

    let feedback: Option<AnyElement> = app.batch_feedback.as_ref().map(|(ok, msg)| {
        let fg = if *ok { t.ok_text } else { t.danger_text };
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
                    .child(paragraph(msg.clone(), 10.5, fg)),
            )
            .into_any_element()
    });

    let toolbar = row()
        .gap(px(8.))
        .child(
            mono(
                format!("已选 {selected_count} / {} 个集合", app.collections.len()),
                11.,
                t.text_muted,
                FontWeight::MEDIUM,
            ),
        )
        .child(div().flex_1())
        .child(
            button(&t, BtnKind::Ghost, None, "全选", 26., true)
                .id("batch-export-all")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_all_batch_export_collections(true, cx)
                })),
        )
        .child(
            button(&t, BtnKind::Ghost, None, "清空", 26., true)
                .id("batch-export-none")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_all_batch_export_collections(false, cx)
                })),
        );

    let mut body = col()
        .px(px(16.))
        .pt(px(6.))
        .gap(px(10.))
        .child(toolbar)
        .child(
            div()
                .id("batch-export-scroll")
                .w_full()
                .max_h(px(230.))
                .overflow_y_scroll()
                .child(list),
        )
        .child(
            col()
                .gap(px(6.))
                .child(semibold("目标文件已存在时", 11.5, t.text_2))
                .child(conflict_chips)
                .child(paragraph(
                    app.batch_export_conflict.description(),
                    10.5,
                    t.text_faint,
                )),
        )
        .child(sensitive_note);
    if let Some(fb) = feedback {
        body = body.child(fb);
    }

    let footer = row()
        .justify_end()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .child(
            button(&t, BtnKind::Secondary, None, "取消", 32., false)
                .id("batch-export-cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close_batch_export(cx))),
        )
        .child(
            button(
                &t,
                BtnKind::Primary,
                Some(Ic::Download),
                "选择目录并导出…",
                32.,
                false,
            )
            .id("batch-export-run")
            .on_click(cx.listener(|this, _, window, cx| this.run_batch_export(window, cx))),
        );

    div()
        .id("batch-export-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_batch_export(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_batch_export(cx)),
        )
        .child(
            col()
                .id("batch-export-panel")
                .w(px(640.))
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
                .child(footer),
        )
        .into_any_element()
}

/// IO-09: report modal for the latest batch import / export operation.
pub fn batch_report_modal(
    app: &ApilogueApp,
    t: &Tokens,
    cx: &mut Context<ApilogueApp>,
) -> AnyElement {
    let t = *t;
    let Some(report) = app.batch_report.as_ref() else {
        return div().id("batch-report-empty").into_any_element();
    };
    let stamp = crate::app::format_backup_stamp(report.timestamp_ms);
    let header = row()
        .justify_between()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            row()
                .gap(px(10.))
                .child(icon_box(Ic::File, t.accent_text, 16., 32., 9., t.accent_soft))
                .child(
                    col()
                        .gap(px(2.))
                        .child(bold("导入 / 导出报告", 14., t.text))
                        .child(normal(
                            format!("IO-09 · {} · {} UTC", report.title, stamp),
                            11.,
                            t.text_muted,
                        )),
                ),
        )
        .child(
            div()
                .id("batch-report-close-x")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.close_batch_report(cx)))
                .child(icon_btn(Ic::Close, t.text_muted, 12., 24., t.panel_2)),
        );

    let (ok, renamed, overwritten, skipped, failed) = report.status_counts();
    let summary = row().flex_wrap().gap(px(8.));
    let chip = |label: &'static str,
                count: usize,
                bg: gpui_kit::Rgba,
                fg: gpui_kit::Rgba|
     -> AnyElement {
        row()
            .h(px(30.))
            .px(px(10.))
            .gap(px(6.))
            .rounded(px(8.))
            .bg(bg)
            .border_1()
            .border_color(t.line)
            .child(mono(count.to_string(), 13., fg, FontWeight::SEMIBOLD))
            .child(normal(label, 11., fg))
            .into_any_element()
    };
    let summary = summary
        .child(chip("成功", ok, t.ok_soft, t.ok_text))
        .child(chip("重命名", renamed, t.accent_soft, t.accent_text))
        .child(chip("覆盖", overwritten, t.warn_soft, t.warn_text))
        .child(chip("跳过", skipped, t.panel_2, t.text_muted))
        .child(chip("失败", failed, t.danger_soft, t.danger_text));

    let mut rows = col().w_full().gap(px(6.));
    if report.entries.is_empty() {
        rows = rows.child(
            row()
                .h(px(64.))
                .justify_center()
                .child(normal("报告中没有条目", 11.5, t.text_faint)),
        );
    } else {
        for (idx, entry) in report.entries.iter().enumerate() {
            let (bg, fg) = match entry.status {
                BatchReportStatus::Ok => (t.ok_soft, t.ok_text),
                BatchReportStatus::Renamed => (t.accent_soft, t.accent_text),
                BatchReportStatus::Overwritten => (t.warn_soft, t.warn_text),
                BatchReportStatus::Skipped => (t.panel_2, t.text_muted),
                BatchReportStatus::Failed => (t.danger_soft, t.danger_text),
            };
            rows = rows.child(
                row()
                    .id(SharedString::from(format!("batch-report-row-{idx}")))
                    .items_start()
                    .gap(px(10.))
                    .px(px(11.))
                    .py(px(9.))
                    .rounded(px(9.))
                    .bg(t.panel_2)
                    .border_1()
                    .border_color(t.line)
                    .child(
                        row()
                            .h(px(20.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .bg(bg)
                            .child(semibold(entry.status.label(), 10., fg)),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(raw_semibold(entry.name.clone(), 12., t.text))
                            .child(mono(
                                entry.target.clone(),
                                10.5,
                                t.text_muted,
                                FontWeight::NORMAL,
                            ))
                            .child(paragraph(entry.detail.clone(), 10.5, t.text_faint)),
                    ),
            );
        }
    }

    let feedback: Option<AnyElement> = app.batch_feedback.as_ref().map(|(ok, msg)| {
        let fg = if *ok { t.ok_text } else { t.danger_text };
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
                    .child(paragraph(msg.clone(), 10.5, fg)),
            )
            .into_any_element()
    });

    let mut body = col()
        .px(px(16.))
        .pt(px(6.))
        .gap(px(10.))
        .child(summary)
        .child(
            div()
                .id("batch-report-scroll")
                .w_full()
                .max_h(px(360.))
                .overflow_y_scroll()
                .child(rows),
        );
    if let Some(fb) = feedback {
        body = body.child(fb);
    }

    let footer = row()
        .justify_between()
        .items_center()
        .gap(px(8.))
        .px(px(16.))
        .pt(px(12.))
        .pb(px(14.))
        .child(
            div().flex_1().min_w(px(0.)).child(paragraph(
                format!("共 {} 项 · 报告包含集合 / 环境 / 文件目标与冲突处理结果", report.entries.len()),
                10.5,
                t.text_faint,
            )),
        )
        .child(
            row()
                .gap(px(8.))
                .child(
                    button(&t, BtnKind::Secondary, Some(Ic::Copy), "复制报告", 32., false)
                        .id("batch-report-copy")
                        .on_click(cx.listener(|this, _, _, cx| this.copy_batch_report(cx))),
                )
                .child(
                    button(
                        &t,
                        BtnKind::Secondary,
                        Some(Ic::Download),
                        "保存报告",
                        32.,
                        false,
                    )
                    .id("batch-report-save")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save_batch_report(window, cx)
                    })),
                )
                .child(
                    button(&t, BtnKind::Primary, None, "关闭", 32., false)
                        .id("batch-report-close")
                        .on_click(cx.listener(|this, _, _, cx| this.close_batch_report(cx))),
                ),
        );

    div()
        .id("batch-report-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x040912a6))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| this.close_batch_report(cx)),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, _, _, cx| this.close_batch_report(cx)),
        )
        .child(
            col()
                .id("batch-report-panel")
                .w(px(760.))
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
                .child(footer),
        )
        .into_any_element()
}
