//! Collection documentation generation (MOCK-04 / MOCK-05): aggregates
//! collection / folder / request Markdown descriptions plus method / URL / auth
//! summaries into Markdown and standalone HTML documents. Credentials are never
//! included (auth is rendered as a type label only).

use apilogue_core::{parse_inline, parse_markdown, InlineSpan, MarkdownBlock, TableAlign};
use apilogue_storage::{AuthData, CollectionData, DocCommentData, FolderData, RequestData};
use std::collections::BTreeSet;

fn display_name(name: &str, fallback: &str) -> String {
    let cleaned = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn folder_exists(collection: &CollectionData, id: &str) -> bool {
    collection.folders.iter().any(|folder| folder.id == id)
}

pub(crate) fn root_folders(collection: &CollectionData) -> Vec<&FolderData> {
    collection
        .folders
        .iter()
        .filter(|folder| {
            folder
                .parent_id
                .as_deref()
                .map(|parent| !folder_exists(collection, parent))
                .unwrap_or(true)
        })
        .collect()
}

pub(crate) fn child_folders<'a>(collection: &'a CollectionData, parent_id: &str) -> Vec<&'a FolderData> {
    collection
        .folders
        .iter()
        .filter(|folder| folder.parent_id.as_deref() == Some(parent_id))
        .collect()
}

pub(crate) fn requests_in_folder<'a>(
    collection: &'a CollectionData,
    folder_id: Option<&str>,
) -> Vec<&'a RequestData> {
    collection
        .requests
        .iter()
        .filter(|request| match folder_id {
            Some(fid) => request.folder_id.as_deref() == Some(fid),
            None => request
                .folder_id
                .as_deref()
                .map(|fid| !folder_exists(collection, fid))
                .unwrap_or(true),
        })
        .collect()
}

/// Human-readable auth type (never includes token / password / key values).
pub fn auth_type_label(auth: &AuthData) -> String {
    match auth.kind.as_str() {
        "none" | "" => "无授权".to_string(),
        "inherit" => "继承集合".to_string(),
        "bearer" => "Bearer Token".to_string(),
        "basic" => "Basic Auth".to_string(),
        "api_key" => {
            if auth.api_key_in.eq_ignore_ascii_case("query") {
                "API Key（Query）".to_string()
            } else {
                "API Key（Header）".to_string()
            }
        }
        other => format!("自定义（{other}）"),
    }
}

fn md_code(text: &str) -> String {
    let raw = text.trim();
    if raw.contains('`') {
        format!("`` {raw} ``")
    } else {
        format!("`{raw}`")
    }
}

fn write_request_markdown(request: &RequestData, level: usize, out: &mut String) {
    let method = request.method.trim().to_ascii_uppercase();
    let method = if method.is_empty() {
        "GET".to_string()
    } else {
        method
    };
    let name = display_name(&request.name, "未命名请求");
    out.push_str(&format!(
        "{} {} {}\n\n",
        "#".repeat(level.clamp(1, 6)),
        method,
        name
    ));
    out.push_str(&format!("- **方法**：`{method}`\n"));
    out.push_str(&format!("- **URL**：{}\n", md_code(&request.url)));
    out.push_str(&format!(
        "- **授权**：{}\n\n",
        auth_type_label(&request.auth)
    ));
    let description = request.description.trim();
    if !description.is_empty() {
        out.push_str(description);
        out.push_str("\n\n");
    }
}

fn write_folder_markdown(
    collection: &CollectionData,
    folder: &FolderData,
    depth: usize,
    visited: &mut BTreeSet<String>,
    out: &mut String,
) {
    if !visited.insert(folder.id.clone()) {
        return;
    }
    let heading_level = (depth + 2).min(5);
    out.push_str(&format!(
        "{} {}\n\n",
        "#".repeat(heading_level),
        display_name(&folder.name, "未命名文件夹")
    ));
    let description = folder.description.trim();
    if !description.is_empty() {
        out.push_str(description);
        out.push_str("\n\n");
    }
    for child in child_folders(collection, &folder.id) {
        write_folder_markdown(collection, child, depth + 1, visited, out);
    }
    for request in requests_in_folder(collection, Some(&folder.id)) {
        write_request_markdown(request, (depth + 3).min(6), out);
    }
}

/// Build the collection documentation as Markdown (MOCK-04 / MOCK-05).
pub fn build_collection_doc_markdown(collection: &CollectionData) -> String {
    let name = display_name(&collection.name, "未命名集合");
    let mut out = String::new();
    out.push_str(&format!("# {name}\n\n"));
    out.push_str(&format!(
        "> Apilogue 集合文档 · {} 个请求 · {} 个文件夹\n\n",
        collection.requests.len(),
        collection.folders.len()
    ));
    let description = collection.description.trim();
    if !description.is_empty() {
        out.push_str(description);
        out.push_str("\n\n");
    }
    let mut visited = BTreeSet::new();
    for folder in root_folders(collection) {
        write_folder_markdown(collection, folder, 0, &mut visited, &mut out);
    }
    // Orphaned folders (missing parent or cyclic parent chain) still appear.
    for folder in &collection.folders {
        if !visited.contains(&folder.id) {
            write_folder_markdown(collection, folder, 0, &mut visited, &mut out);
        }
    }
    let root_requests = requests_in_folder(collection, None);
    if !root_requests.is_empty() {
        if !collection.folders.is_empty() {
            out.push_str("## 根级请求\n\n");
        }
        for request in root_requests {
            write_request_markdown(request, 3, &mut out);
        }
    }
    if collection.folders.is_empty()
        && collection.requests.is_empty()
        && description.is_empty()
    {
        out.push_str("_该集合暂无描述与请求。_\n\n");
    }
    out.push_str("---\n\n*由 Apilogue 生成*\n");
    out
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn safe_href(raw: &str) -> Option<String> {
    let url = raw.trim();
    if url.is_empty() {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with('#')
    {
        Some(url.to_string())
    } else {
        None
    }
}

fn inline_html(spans: &[InlineSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        match span {
            InlineSpan::Text(text) => out.push_str(&escape_html(text)),
            InlineSpan::Bold(text) => {
                out.push_str(&format!("<strong>{}</strong>", escape_html(text)));
            }
            InlineSpan::Italic(text) => {
                out.push_str(&format!("<em>{}</em>", escape_html(text)));
            }
            InlineSpan::BoldItalic(text) => {
                out.push_str(&format!(
                    "<strong><em>{}</em></strong>",
                    escape_html(text)
                ));
            }
            InlineSpan::Strike(text) => {
                out.push_str(&format!("<del>{}</del>", escape_html(text)));
            }
            InlineSpan::Styled {
                text,
                bold,
                italic,
                strike,
            } => {
                let mut inner = escape_html(text);
                if *strike {
                    inner = format!("<del>{inner}</del>");
                }
                if *italic {
                    inner = format!("<em>{inner}</em>");
                }
                if *bold {
                    inner = format!("<strong>{inner}</strong>");
                }
                out.push_str(&inner);
            }
            InlineSpan::Code(code) => {
                out.push_str(&format!("<code>{}</code>", escape_html(code)));
            }
            InlineSpan::Link { text, url } => match safe_href(url) {
                Some(href) => out.push_str(&format!(
                    "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                    escape_html(&href),
                    escape_html(text)
                )),
                None => out.push_str(&format!(
                    "{}（{}）",
                    escape_html(text),
                    escape_html(url)
                )),
            },
        }
    }
    out
}

fn close_list(out: &mut String, list_kind: &mut Option<bool>) {
    if let Some(ordered) = list_kind.take() {
        out.push_str(if ordered { "</ol>" } else { "</ul>" });
    }
}

/// Render the lightweight Markdown subset (same parser as request descriptions)
/// into safe standalone HTML.
pub fn markdown_to_html(markdown: &str) -> String {
    let blocks = parse_markdown(markdown);
    let mut out = String::new();
    let mut list_kind: Option<bool> = None;
    for block in &blocks {
        match block {
            MarkdownBlock::Heading { level, spans } => {
                close_list(&mut out, &mut list_kind);
                let tag_level = (*level as usize + 2).clamp(3, 6);
                out.push_str(&format!(
                    "<h{tag_level}>{}</h{tag_level}>\n",
                    inline_html(spans)
                ));
            }
            MarkdownBlock::Paragraph { spans } => {
                close_list(&mut out, &mut list_kind);
                out.push_str(&format!("<p>{}</p>\n", inline_html(spans)));
            }
            MarkdownBlock::CodeBlock { language, code } => {
                close_list(&mut out, &mut list_kind);
                let lang = language
                    .as_deref()
                    .map(str::trim)
                    .filter(|lang| {
                        !lang.is_empty()
                            && lang
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
                    })
                    .map(|lang| format!(" class=\"language-{}\"", escape_html(lang)))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "<pre><code{lang}>{}</code></pre>\n",
                    escape_html(code)
                ));
            }
            MarkdownBlock::Quote { spans } => {
                close_list(&mut out, &mut list_kind);
                out.push_str(&format!("<blockquote>{}</blockquote>\n", inline_html(spans)));
            }
            MarkdownBlock::ListItem {
                ordered,
                index,
                indent,
                spans,
            } => {
                if list_kind != Some(*ordered) {
                    close_list(&mut out, &mut list_kind);
                    out.push_str(if *ordered { "<ol>" } else { "<ul>" });
                    list_kind = Some(*ordered);
                }
                let indent_class = if *indent > 0 {
                    format!(" class=\"indent-{}\"", (*indent).min(4))
                } else {
                    String::new()
                };
                if *ordered {
                    if let Some(value) = index {
                        out.push_str(&format!(
                            "<li{indent_class} value=\"{value}\">{}</li>",
                            inline_html(spans)
                        ));
                    } else {
                        out.push_str(&format!(
                            "<li{indent_class}>{}</li>",
                            inline_html(spans)
                        ));
                    }
                } else {
                    out.push_str(&format!(
                        "<li{indent_class}>{}</li>",
                        inline_html(spans)
                    ));
                }
            }
            MarkdownBlock::TaskItem {
                checked,
                indent,
                spans,
            } => {
                if list_kind != Some(false) {
                    close_list(&mut out, &mut list_kind);
                    out.push_str("<ul class=\"task-list\">");
                    list_kind = Some(false);
                }
                let indent_class = if *indent > 0 {
                    format!(" indent-{}", (*indent).min(4))
                } else {
                    String::new()
                };
                let checkbox = if *checked {
                    "<input type=\"checkbox\" disabled checked>"
                } else {
                    "<input type=\"checkbox\" disabled>"
                };
                out.push_str(&format!(
                    "<li class=\"task-item{indent_class}\">{checkbox} {}</li>",
                    inline_html(spans)
                ));
            }
            MarkdownBlock::Table {
                headers,
                aligns,
                rows,
            } => {
                close_list(&mut out, &mut list_kind);
                let align_attr = |idx: usize| -> String {
                    match aligns.get(idx).copied().unwrap_or(TableAlign::Left) {
                        TableAlign::Left => String::new(),
                        TableAlign::Center => " style=\"text-align:center\"".to_string(),
                        TableAlign::Right => " style=\"text-align:right\"".to_string(),
                    }
                };
                out.push_str("<table><thead><tr>");
                for (idx, cell) in headers.iter().enumerate() {
                    out.push_str(&format!(
                        "<th{}>{}</th>",
                        align_attr(idx),
                        inline_html(&parse_inline(cell))
                    ));
                }
                out.push_str("</tr></thead><tbody>");
                for row in rows {
                    out.push_str("<tr>");
                    for idx in 0..headers.len() {
                        let cell = row.get(idx).map(String::as_str).unwrap_or("");
                        out.push_str(&format!(
                            "<td{}>{}</td>",
                            align_attr(idx),
                            inline_html(&parse_inline(cell))
                        ));
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</tbody></table>\n");
            }
            MarkdownBlock::Rule => {
                close_list(&mut out, &mut list_kind);
                out.push_str("<hr>\n");
            }
        }
    }
    close_list(&mut out, &mut list_kind);
    out.trim_end().to_string()
}

fn method_class(method: &str) -> &'static str {
    match method.trim().to_ascii_uppercase().as_str() {
        "GET" => "get",
        "POST" => "post",
        "PUT" => "put",
        "PATCH" => "patch",
        "DELETE" => "delete",
        "HEAD" => "head",
        "OPTIONS" => "options",
        _ => "other",
    }
}

fn markdown_section_html(markdown: &str, empty_label: &str) -> String {
    let trimmed = markdown.trim();
    if trimmed.is_empty() {
        format!("<p class=\"empty\">{}</p>\n", escape_html(empty_label))
    } else {
        format!("<div class=\"markdown\">{}</div>\n", markdown_to_html(trimmed))
    }
}

fn request_html(request: &RequestData, depth: usize) -> String {
    let method = request.method.trim().to_ascii_uppercase();
    let method = if method.is_empty() {
        "GET".to_string()
    } else {
        method
    };
    let name = display_name(&request.name, "未命名请求");
    let mut out = String::new();
    out.push_str(&format!(
        "<article class=\"request depth-{}\" id=\"request-{}\">\n",
        depth.min(4),
        escape_html(&request.id)
    ));
    out.push_str(&format!(
        "<div class=\"request-head\"><span class=\"method method-{}\">{}</span><h3>{}</h3></div>\n",
        method_class(&method),
        escape_html(&method),
        escape_html(&name)
    ));
    out.push_str(&format!(
        "<div class=\"endpoint\"><code>{}</code><span class=\"auth\">授权：{}</span></div>\n",
        escape_html(&request.url),
        escape_html(&auth_type_label(&request.auth))
    ));
    out.push_str(&markdown_section_html(
        &request.description,
        "未填写请求描述",
    ));
    out.push_str("</article>\n");
    out
}

fn folder_html(
    collection: &CollectionData,
    folder: &FolderData,
    depth: usize,
    visited: &mut BTreeSet<String>,
) -> String {
    if !visited.insert(folder.id.clone()) {
        return String::new();
    }
    let name = display_name(&folder.name, "未命名文件夹");
    let mut out = String::new();
    out.push_str(&format!(
        "<section class=\"folder depth-{}\">\n<h2>{}</h2>\n",
        depth.min(4),
        escape_html(&name)
    ));
    out.push_str(&markdown_section_html(
        &folder.description,
        "未填写文件夹描述",
    ));
    for child in child_folders(collection, &folder.id) {
        out.push_str(&folder_html(collection, child, depth + 1, visited));
    }
    let requests = requests_in_folder(collection, Some(&folder.id));
    if !requests.is_empty() {
        out.push_str("<div class=\"requests\">\n");
        for request in requests {
            out.push_str(&request_html(request, depth + 1));
        }
        out.push_str("</div>\n");
    }
    out.push_str("</section>\n");
    out
}

const DOC_CSS: &str = r#":root{color-scheme:light;--bg:#f5f8f7;--panel:#ffffff;--text:#0f172a;--muted:#5b6b7a;--line:#dbe5e2;--accent:#047857;--accent-soft:#e7f7f0;--code:#f1f5f4;--get:#047857;--post:#b45309;--put:#1d4ed8;--patch:#7c3aed;--delete:#b91c1c}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--text);font-family:"Segoe UI","Microsoft YaHei UI",system-ui,-apple-system,sans-serif;line-height:1.65}
.doc{max-width:920px;margin:0 auto;padding:40px 28px 56px}
.hero{background:var(--panel);border:1px solid var(--line);border-radius:16px;padding:28px 30px;margin-bottom:22px}
.eyebrow{margin:0 0 6px;color:var(--accent);font-size:12px;font-weight:700;letter-spacing:.12em;text-transform:uppercase}
h1{margin:0 0 10px;font-size:30px;line-height:1.25}h2{margin:0 0 10px;font-size:20px}h3{margin:0;font-size:15px}
.stats{display:flex;flex-wrap:wrap;gap:8px;margin:12px 0 4px}.stats span{background:var(--accent-soft);color:var(--accent);border-radius:999px;padding:3px 10px;font-size:12px;font-weight:600}
.folder{background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:20px 22px;margin:16px 0}
.folder .folder{margin:14px 0 0;background:#fbfdfc}.requests{margin-top:12px;display:flex;flex-direction:column;gap:10px}
.request{border:1px solid var(--line);border-radius:10px;padding:14px 16px;background:#fcfefd}
.request-head{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.method{font-family:Consolas,"SFMono-Regular",monospace;font-size:11px;font-weight:700;padding:2px 8px;border-radius:6px;color:#fff;background:#475569}
.method-get{background:var(--get)}.method-post{background:var(--post)}.method-put{background:var(--put)}.method-patch{background:var(--patch)}.method-delete{background:var(--delete)}
.endpoint{margin-top:8px;display:flex;flex-wrap:wrap;align-items:center;gap:8px;font-size:12px}
.endpoint code{background:var(--code);border-radius:6px;padding:3px 7px;font-family:Consolas,monospace;word-break:break-all}
.auth{color:var(--muted)}.markdown{margin-top:10px}.markdown>:first-child{margin-top:0}.markdown>:last-child{margin-bottom:0}
.markdown h3,.markdown h4,.markdown h5,.markdown h6{margin:14px 0 6px;font-size:15px}
.markdown p{margin:8px 0}.markdown ul,.markdown ol{margin:8px 0;padding-left:22px}.markdown li{margin:3px 0}
.markdown .indent-1{margin-left:1.25em}.markdown .indent-2{margin-left:2.5em}.markdown .indent-3{margin-left:3.75em}.markdown .indent-4{margin-left:5em}
.markdown code{background:var(--code);border-radius:4px;padding:1px 5px;font-family:Consolas,monospace;font-size:.92em}
.markdown pre{background:#0f172a;color:#e2e8f0;border-radius:9px;padding:12px 14px;overflow:auto}.markdown pre code{background:transparent;padding:0;color:inherit}
.markdown blockquote{margin:8px 0;padding:4px 12px;border-left:3px solid var(--accent);color:var(--muted)}.markdown a{color:var(--accent)}
.markdown table{border-collapse:collapse;width:100%;margin:10px 0;font-size:12.5px}.markdown th,.markdown td{border:1px solid #cbd5e1;padding:6px 10px;text-align:left;vertical-align:top}.markdown th{background:#f1f5f9;font-weight:600}
.markdown ul.task-list{padding-left:4px}.markdown li.task-item{list-style:none;display:flex;align-items:flex-start;gap:6px}.markdown li.task-item input{margin-top:3px}
.empty{margin:8px 0 0;color:var(--muted);font-size:12px;font-style:italic}
footer{margin-top:24px;text-align:center;color:var(--muted);font-size:12px}
@media print{body{background:#fff}.doc{max-width:none;padding:0}.folder,.hero,.request{break-inside:avoid;box-shadow:none}}
"#;

fn collection_doc_body(collection: &CollectionData) -> String {
    let name = display_name(&collection.name, "未命名集合");
    let mut body = String::new();
    body.push_str("<header class=\"hero\">\n<p class=\"eyebrow\">Apilogue 集合文档</p>\n");
    body.push_str(&format!("<h1>{}</h1>\n", escape_html(&name)));
    body.push_str(&format!(
        "<div class=\"stats\"><span>{} 个请求</span><span>{} 个文件夹</span></div>\n",
        collection.requests.len(),
        collection.folders.len()
    ));
    body.push_str(&markdown_section_html(
        &collection.description,
        "未填写集合描述",
    ));
    body.push_str("</header>\n");

    let mut visited = BTreeSet::new();
    for folder in root_folders(collection) {
        body.push_str(&folder_html(collection, folder, 0, &mut visited));
    }
    for folder in &collection.folders {
        if !visited.contains(&folder.id) {
            body.push_str(&folder_html(collection, folder, 0, &mut visited));
        }
    }
    let root_requests = requests_in_folder(collection, None);
    if !root_requests.is_empty() {
        body.push_str("<section class=\"folder root-requests\">\n<h2>根级请求</h2>\n<div class=\"requests\">\n");
        for request in root_requests {
            body.push_str(&request_html(request, 0));
        }
        body.push_str("</div>\n</section>\n");
    }
    if collection.folders.is_empty()
        && collection.requests.is_empty()
        && collection.description.trim().is_empty()
    {
        body.push_str("<p class=\"empty\">该集合暂无描述与请求。</p>\n");
    }
    body
}

/// Build a standalone, self-contained HTML documentation page (MOCK-05).
pub fn build_collection_doc_html(collection: &CollectionData) -> String {
    let name = display_name(&collection.name, "未命名集合");
    let body = collection_doc_body(collection);
    format!(
        "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{} · Apilogue 集合文档</title>\n<style>\n{}\n</style>\n</head>\n<body>\n<main class=\"doc\">\n{}</main>\n<footer>由 Apilogue 生成</footer>\n</body>\n</html>\n",
        escape_html(&name),
        DOC_CSS,
        body
    )
}

/// Human-readable comment target label; never leaks IDs beyond names.
pub fn doc_comment_target_label(collection: &CollectionData, comment: &DocCommentData) -> String {
    match comment.target_kind.as_str() {
        "folder" => collection
            .folders
            .iter()
            .find(|folder| folder.id == comment.target_id)
            .map(|folder| format!("文件夹「{}」", display_name(&folder.name, "未命名文件夹")))
            .unwrap_or_else(|| "文件夹（已删除）".to_string()),
        "request" => collection
            .requests
            .iter()
            .find(|request| request.id == comment.target_id)
            .map(|request| format!("请求「{}」", display_name(&request.name, "未命名请求")))
            .unwrap_or_else(|| "请求（已删除）".to_string()),
        _ => "集合文档".to_string(),
    }
}

/// Comments of one collection, newest first (MOCK-06).
pub fn comments_for_collection<'a>(
    comments: &'a [DocCommentData],
    collection_id: &str,
) -> Vec<&'a DocCommentData> {
    let mut out: Vec<&DocCommentData> = comments
        .iter()
        .filter(|comment| comment.collection_id == collection_id)
        .collect();
    out.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
    out
}

pub fn format_doc_comment_time(ms: u64) -> String {
    let format = time::macros::format_description!(
        "[year]-[month]-[day] [hour]:[minute]:[second] UTC"
    );
    time::OffsetDateTime::from_unix_timestamp((ms / 1000) as i64)
        .ok()
        .and_then(|dt| dt.format(format).ok())
        .unwrap_or_else(|| format!("{ms} ms"))
}

fn comment_body_html(content: &str) -> String {
    escape_html(content.trim()).replace('\n', "<br>")
}

fn collection_comments_html(
    collection: &CollectionData,
    comments: &[DocCommentData],
    interactive_comments: bool,
) -> String {
    let items = comments_for_collection(comments, &collection.id);
    let mut out = String::new();
    out.push_str(&format!(
        "<section class=\"comments\">\n<h2>评论（{}）</h2>\n",
        items.len()
    ));
    if items.is_empty() {
        out.push_str("<p class=\"empty\">暂无评论</p>\n");
    } else {
        for comment in items {
            let target = doc_comment_target_label(collection, comment);
            let author = if comment.author.trim().is_empty() {
                "匿名".to_string()
            } else {
                comment.author.trim().to_string()
            };
            out.push_str(&format!(
                "<article class=\"comment{}\">\n<div class=\"comment-meta\"><strong>{}</strong><span class=\"target\">{}</span><span class=\"time\">{}</span>{}</div>\n<div class=\"comment-body\">{}</div>\n</article>\n",
                if comment.resolved { " resolved" } else { "" },
                escape_html(&author),
                escape_html(&target),
                escape_html(&format_doc_comment_time(comment.created_at_ms)),
                if comment.resolved {
                    "<span class=\"state\">已解决</span>"
                } else {
                    ""
                },
                comment_body_html(&comment.content)
            ));
        }
    }
    if interactive_comments {
        let mut options = format!(
            "<option value=\"collection:{}\">集合文档</option>\n",
            escape_html(&collection.id)
        );
        for folder in &collection.folders {
            options.push_str(&format!(
                "<option value=\"folder:{}\">文件夹「{}」</option>\n",
                escape_html(&folder.id),
                escape_html(&display_name(&folder.name, "未命名文件夹"))
            ));
        }
        for request in &collection.requests {
            options.push_str(&format!(
                "<option value=\"request:{}\">请求「{}」</option>\n",
                escape_html(&request.id),
                escape_html(&display_name(&request.name, "未命名请求"))
            ));
        }
        out.push_str(&format!(
            "<form class=\"comment-form\" data-collection=\"{}\">\n<div class=\"comment-form-row\"><input name=\"author\" maxlength=\"80\" placeholder=\"署名（默认：浏览器访客）\"><button type=\"submit\">提交评论</button></div>\n<select name=\"target\" aria-label=\"评论目标\">\n{}</select>\n<textarea name=\"content\" maxlength=\"4000\" rows=\"3\" required placeholder=\"添加评论（纯文本）\"></textarea>\n<p class=\"form-status\" role=\"status\"></p>\n</form>\n",
            escape_html(&collection.id),
            options
        ));
    }
    out.push_str("</section>\n");
    out
}

const SITE_CSS: &str = r#"
.site-layout{display:flex;align-items:flex-start;gap:20px;max-width:1240px;margin:0 auto;padding:24px 20px 40px}
.site-nav{position:sticky;top:20px;width:250px;flex:none;background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:18px}
.site-nav h1{font-size:18px;margin:0 0 4px}.site-nav .site-meta{color:var(--muted);font-size:12px;margin:0 0 12px}
.site-nav ul{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:4px}
.site-nav a{display:flex;justify-content:space-between;gap:8px;text-decoration:none;color:var(--text);font-size:13px;padding:6px 8px;border-radius:8px}
.site-nav a:hover{background:var(--accent-soft);color:var(--accent)}
.site-nav .count{color:var(--muted);font-size:11px;flex:none}
.site-main{flex:1;min-width:0}
.site-collection{margin-bottom:26px}
.site-main .doc{max-width:none;margin:0;padding:0}
.site-collection>.doc>.hero{padding:22px 24px}
.comments{background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:18px 20px;margin-top:14px}
.comments h2{font-size:17px;margin:0 0 10px}
.comment{border:1px solid var(--line);border-radius:10px;padding:10px 12px;margin-top:8px;background:#fcfefd}
.comment.resolved{opacity:.72;background:#f4faf7}
.comment-meta{display:flex;flex-wrap:wrap;gap:8px;align-items:center;font-size:12px;color:var(--muted)}
.comment-meta strong{color:var(--text)}.comment-meta .target{background:var(--accent-soft);color:var(--accent);border-radius:999px;padding:1px 8px}
.comment-meta .state{background:#dcfce7;color:#166534;border-radius:999px;padding:1px 8px}
.comment-body{margin-top:6px;font-size:13px;white-space:normal}
.comment-form{margin-top:12px;padding-top:12px;border-top:1px dashed var(--line);display:flex;flex-direction:column;gap:8px}
.comment-form-row{display:flex;gap:8px;align-items:center}
.comment-form input,.comment-form select,.comment-form textarea{background:#fff;border:1px solid var(--line);border-radius:8px;padding:7px 9px;font:inherit;color:var(--text);box-sizing:border-box}
.comment-form input{flex:1;max-width:240px}.comment-form select{width:100%;max-width:360px}.comment-form textarea{width:100%;resize:vertical}
.comment-form button{background:var(--accent);color:#fff;border:0;border-radius:8px;padding:7px 14px;cursor:pointer;font:inherit}
.comment-form button:hover{filter:brightness(.94)}.form-status{margin:0;font-size:12px;color:var(--muted)}
@media (max-width:860px){.site-layout{flex-direction:column}.site-nav{position:static;width:100%}}
@media print{.site-nav{display:none}.site-layout{display:block}.comments{break-inside:avoid}}
"#;

const COMMENT_FORM_SCRIPT: &str = r#"<script>
document.querySelectorAll('.comment-form').forEach(function (form) {
  form.addEventListener('submit', function (ev) {
    ev.preventDefault();
    var status = form.querySelector('.form-status');
    var author = form.querySelector('[name="author"]').value || '';
    var content = form.querySelector('[name="content"]').value || '';
    var select = form.querySelector('[name="target"]');
    var target = select ? select.value : ('collection:' + form.dataset.collection);
    var split = target.indexOf(':');
    var kind = split >= 0 ? target.slice(0, split) : 'collection';
    var targetId = split >= 0 ? target.slice(split + 1) : form.dataset.collection;
    if (kind === 'collection' || !targetId) {
      kind = 'collection';
      targetId = form.dataset.collection;
    }
    if (!content.trim()) {
      status.textContent = '请填写评论内容';
      return;
    }
    status.textContent = '提交中…';
    fetch('/api/comments', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        collection_id: form.dataset.collection,
        target_kind: kind,
        target_id: targetId,
        author: author.trim(),
        content: content.trim()
      })
    }).then(function (res) {
      if (!res.ok) throw new Error('HTTP ' + res.status);
      return res.json();
    }).then(function () {
      status.textContent = '已提交，正在刷新…';
      setTimeout(function () { location.reload(); }, 600);
    }).catch(function (err) {
      status.textContent = '提交失败：' + err.message;
    });
  });
});
</script>"#;

/// MOCK-06: build a self-contained multi-collection documentation site with
/// navigation and local review comments. When `interactive_comments` is true,
/// each collection also includes a browser comment form backed by
/// `POST /api/comments`.
pub fn build_docs_site_html(
    collections: &[CollectionData],
    comments: &[DocCommentData],
    generated_at_ms: u64,
    interactive_comments: bool,
) -> String {
    let total_comments = comments.len();
    let mut nav = String::new();
    nav.push_str("<nav class=\"site-nav\">\n<h1>Apilogue 文档站</h1>\n");
    nav.push_str(&format!(
        "<p class=\"site-meta\">{} 个集合 · {} 条评论</p>\n<ul>\n",
        collections.len(),
        total_comments
    ));
    if collections.is_empty() {
        nav.push_str("<li><span class=\"count\">暂无集合</span></li>\n");
    } else {
        for (idx, collection) in collections.iter().enumerate() {
            let name = display_name(&collection.name, "未命名集合");
            let count = comments_for_collection(comments, &collection.id).len();
            nav.push_str(&format!(
                "<li><a href=\"#site-col-{idx}\"><span>{}</span><span class=\"count\">{count} 评论</span></a></li>\n",
                escape_html(&name)
            ));
        }
    }
    nav.push_str(&format!(
        "</ul>\n<p class=\"site-meta\">生成时间：{}</p>\n</nav>\n",
        escape_html(&format_doc_comment_time(generated_at_ms))
    ));

    let mut main = String::from("<main class=\"site-main\">\n");
    if collections.is_empty() {
        main.push_str("<section class=\"site-collection\"><p class=\"empty\">暂无集合文档。</p></section>\n");
    }
    for (idx, collection) in collections.iter().enumerate() {
        main.push_str(&format!(
            "<section class=\"site-collection\" id=\"site-col-{idx}\">\n<div class=\"doc\">\n{}</div>\n{}</section>\n",
            collection_doc_body(collection),
            collection_comments_html(collection, comments, interactive_comments)
        ));
    }
    main.push_str("</main>\n");
    let script = if interactive_comments {
        COMMENT_FORM_SCRIPT
    } else {
        ""
    };

    format!(
        "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Apilogue 文档站</title>\n<style>\n{}\n{}\n</style>\n</head>\n<body>\n<div class=\"site-layout\">\n{}{}</div>\n<footer>由 Apilogue 生成本地文档站 · 凭据仅显示授权类型</footer>\n{}\n</body>\n</html>\n",
        DOC_CSS, SITE_CSS, nav, main, script
    )
}

#[cfg(test)]
mod tests {
    use super::{
        auth_type_label, build_collection_doc_html, build_collection_doc_markdown,
        build_docs_site_html, comments_for_collection, doc_comment_target_label,
        markdown_to_html,
    };
    use apilogue_storage::{AuthData, CollectionData, DocCommentData, FolderData, RequestData};

    fn sample_collection() -> CollectionData {
        CollectionData {
            id: "col-orders".into(),
            name: "订单服务".into(),
            description: "# 订单接口\n\n支持 **下单** 与 `取消` 操作，详见 [文档](https://docs.example.com/orders)。\n\n- 需要 Token\n- 支持批量查询".into(),
            auth: AuthData::default(),
            variables: Vec::new(),
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: vec![
                FolderData {
                    id: "fld-orders".into(),
                    name: "订单管理".into(),
                    description: "管理订单生命周期，包含下单与查询。".into(),
                    parent_id: None,
                    pre_request_script: String::new(),
                    test_script: String::new(),
                    favorite: false,
                    auth: Default::default(),
                },
                FolderData {
                    id: "fld-batch".into(),
                    name: "批量操作".into(),
                    description: "批量接口说明 <b>raw</b> 会转义，不允许脚本注入 <script>alert(1)</script>。".into(),
                    parent_id: Some("fld-orders".into()),
                    pre_request_script: String::new(),
                    test_script: String::new(),
                    favorite: false,
                    auth: Default::default(),
                },
            ],
            requests: vec![
                RequestData {
                    id: "req-root".into(),
                    name: "健康检查".into(),
                    folder_id: None,
                    description: "无需授权。".into(),
                    method: "GET".into(),
                    url: "https://api.example.com/health".into(),
                    auth: AuthData {
                        kind: "none".into(),
                        ..AuthData::default()
                    },
                    ..RequestData::default()
                },
                RequestData {
                    id: "req-create".into(),
                    name: "创建订单".into(),
                    folder_id: Some("fld-orders".into()),
                    description: "## 请求说明\n\n调用 `POST /orders`，危险链接 [x](javascript:alert) 不应成为链接。\n\n```json\n{\"a\":\"<tag>\"}\n```\n\n> 注意幂等键".into(),
                    method: "POST".into(),
                    url: "https://api.example.com/orders?tenant=acme&limit=10".into(),
                    auth: AuthData {
                        kind: "inherit".into(),
                        token: "literal-secret-token".into(),
                        ..AuthData::default()
                    },
                    ..RequestData::default()
                },
                RequestData {
                    id: "req-batch".into(),
                    name: "批量取消".into(),
                    folder_id: Some("fld-batch".into()),
                    description: String::new(),
                    method: "DELETE".into(),
                    url: "https://api.example.com/orders/batch".into(),
                    auth: AuthData {
                        kind: "api_key".into(),
                        api_key_in: "query".into(),
                        api_key_value: "literal-api-key".into(),
                        ..AuthData::default()
                    },
                    ..RequestData::default()
                },
            ],
            favorite: false,
        }
    }

    #[test]
    fn collection_doc_markdown_aggregates_descriptions_and_order() {
        let collection = sample_collection();
        let markdown = build_collection_doc_markdown(&collection);
        assert_eq!(markdown, build_collection_doc_markdown(&collection));
        assert!(markdown.starts_with("# 订单服务\n\n> Apilogue 集合文档 · 3 个请求 · 2 个文件夹\n"));
        assert!(markdown.contains("支持 **下单** 与 `取消` 操作"));
        let pos_collection = markdown.find("# 订单服务").unwrap();
        let pos_folder = markdown.find("## 订单管理").unwrap();
        let pos_child = markdown.find("### 批量操作").unwrap();
        let pos_batch = markdown.find("#### DELETE 批量取消").unwrap();
        let pos_create = markdown.find("### POST 创建订单").unwrap();
        let pos_root_section = markdown.find("## 根级请求").unwrap();
        let pos_root = markdown.find("### GET 健康检查").unwrap();
        assert!(pos_collection < pos_folder);
        assert!(pos_folder < pos_child);
        // Subfolders are documented before the parent folder's own requests.
        assert!(pos_child < pos_batch && pos_batch < pos_create);
        assert!(pos_create < pos_root_section && pos_root_section < pos_root);
        assert!(markdown.contains("- **方法**：`POST`"));
        assert!(markdown.contains("- **URL**：`https://api.example.com/orders?tenant=acme&limit=10`"));
        assert!(markdown.contains("- **授权**：继承集合"));
        assert!(markdown.contains("- **授权**：API Key（Query）"));
        assert!(markdown.contains("管理订单生命周期"));
        assert!(markdown.contains("### GET 健康检查"));
        assert!(!markdown.contains("literal-secret-token"));
        assert!(!markdown.contains("literal-api-key"));
        assert!(markdown.ends_with("*由 Apilogue 生成*\n"));
        assert_eq!(auth_type_label(&AuthData { kind: "bearer".into(), ..AuthData::default() }), "Bearer Token");
        assert_eq!(auth_type_label(&AuthData { kind: "basic".into(), ..AuthData::default() }), "Basic Auth");
    }

    #[test]
    fn collection_doc_html_is_safe_and_self_contained() {
        let collection = sample_collection();
        let html = build_collection_doc_html(&collection);
        assert_eq!(html, build_collection_doc_html(&collection));
        assert!(html.starts_with("<!DOCTYPE html>\n<html lang=\"zh-CN\">"));
        assert!(html.ends_with("</html>\n"));
        assert!(html.contains("<title>订单服务 · Apilogue 集合文档</title>"));
        assert!(html.contains("<style>"));
        assert!(html.contains("<span class=\"stats\">") || html.contains("<div class=\"stats\"><span>3 个请求</span><span>2 个文件夹</span></div>"));
        assert!(html.contains("<span class=\"method method-post\">POST</span>"));
        assert!(html.contains("<span class=\"method method-delete\">DELETE</span>"));
        assert!(html.contains("https://api.example.com/orders?tenant=acme&amp;limit=10"));
        assert!(html.contains("<strong>下单</strong>"));
        assert!(html.contains("<a href=\"https://docs.example.com/orders\""));
        // Raw HTML in descriptions must be escaped, not executed.
        assert!(html.contains("&lt;b&gt;raw&lt;/b&gt;"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(!html.contains("<b>raw</b>"));
        // Unsafe javascript: URLs are rendered as text, never as href.
        assert!(!html.contains("href=\"javascript:"));
        assert!(html.contains("x（javascript:alert）"));
        assert!(html.contains("<pre><code class=\"language-json\">"));
        assert!(html.contains("{&quot;a&quot;:&quot;&lt;tag&gt;&quot;}"));
        assert!(html.contains("<blockquote>注意幂等键</blockquote>"));
        assert!(html.contains("<li>需要 Token</li>"));
        // Credentials are never included.
        assert!(!html.contains("literal-secret-token"));
        assert!(!html.contains("literal-api-key"));
        // Markdown helper handles headings, ordered lists, rules and indentation.
        let md = markdown_to_html("# 标题\n\n1. 第一\n2. 第二\n\n---\n\n- 子项");
        assert!(md.contains("<h3>标题</h3>"));
        assert!(md.contains("<ol><li value=\"1\">第一</li><li value=\"2\">第二</li></ol>"));
        assert!(md.contains("<hr>"));
        assert!(md.contains("<ul><li>子项</li></ul>"));
    }

    #[test]
    fn markdown_to_html_renders_tables_task_lists_and_nested_emphasis() {
        let html = markdown_to_html(
            "| 名称 | 价格 |\n| :--- | ---: |\n| **苹果** | *12* |\n\n- [ ] 待办\n- [x] 完成 ~~旧~~\n\n**粗 *斜* 尾** ***粗斜*** <script>x</script>",
        );
        assert!(html.contains(
            "<table><thead><tr><th>名称</th><th style=\"text-align:right\">价格</th></tr></thead>"
        ));
        assert!(html.contains("<td><strong>苹果</strong></td>"));
        assert!(html.contains("<td style=\"text-align:right\"><em>12</em></td>"));
        assert!(html.contains(
            "<ul class=\"task-list\"><li class=\"task-item\"><input type=\"checkbox\" disabled> 待办</li>"
        ));
        assert!(html.contains(
            "<input type=\"checkbox\" disabled checked> 完成 <del>旧</del>"
        ));
        assert!(html.contains(
            "<strong>粗 </strong><strong><em>斜</em></strong><strong> 尾</strong>"
        ));
        assert!(html.contains("<strong><em>粗斜</em></strong>"));
        assert!(!html.contains("<script>x</script>"));
        assert!(html.contains("&lt;script&gt;x&lt;/script&gt;"));
    }

    #[test]
    fn docs_site_includes_navigation_comments_and_escapes_content() {
        let collection = sample_collection();
        let second = CollectionData {
            id: "col-auth".into(),
            name: "认证服务".into(),
            description: "登录与刷新令牌".into(),
            ..CollectionData::default()
        };
        let comments = vec![
            DocCommentData {
                id: "c1".into(),
                collection_id: "col-orders".into(),
                target_kind: "request".into(),
                target_id: "req-create".into(),
                author: "Alice <admin>".into(),
                content: "请补充 <script>alert(1)</script>\n第二行".into(),
                created_at_ms: 1_700_000_200_000,
                resolved: false,
            },
            DocCommentData {
                id: "c2".into(),
                collection_id: "col-orders".into(),
                target_kind: "collection".into(),
                target_id: String::new(),
                author: "Bob".into(),
                content: "整体描述清晰".into(),
                created_at_ms: 1_700_000_100_000,
                resolved: true,
            },
            DocCommentData {
                id: "c3".into(),
                collection_id: "col-auth".into(),
                target_kind: "folder".into(),
                target_id: "missing".into(),
                author: "".into(),
                content: "找不到文件夹".into(),
                created_at_ms: 1_700_000_300_000,
                resolved: false,
            },
        ];
        let html = build_docs_site_html(
            &[collection.clone(), second],
            &comments,
            1_700_000_400_000,
            true,
        );
        assert!(html.starts_with("<!DOCTYPE html>\n<html lang=\"zh-CN\">"));
        assert!(html.contains("Apilogue 文档站"));
        assert!(html.contains("订单服务"));
        assert!(html.contains("认证服务"));
        assert!(html.contains("href=\"#site-col-0\""));
        assert!(html.contains("href=\"#site-col-1\""));
        assert!(html.contains("2 评论"));
        assert!(html.contains("评论（2）"));
        assert!(html.contains("<strong>Alice &lt;admin&gt;</strong>"));
        assert!(html.contains("请求「创建订单」"));
        assert!(html.contains("集合文档"));
        assert!(html.contains("第二行"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("<span class=\"state\">已解决</span>"));
        assert!(html.contains("<strong>匿名</strong>"));
        assert!(html.contains("文件夹（已删除）"));
        // Credentials never leak into the site.
        assert!(!html.contains("literal-secret-token"));
        assert!(!html.contains("literal-api-key"));
        let listed = comments_for_collection(&comments, "col-orders");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "c1");
        assert_eq!(
            doc_comment_target_label(&collection, &comments[0]),
            "请求「创建订单」"
        );
        assert_eq!(
            doc_comment_target_label(&collection, &comments[1]),
            "集合文档"
        );
        assert!(html.contains(&super::format_doc_comment_time(1_700_000_100_000)));
        assert!(super::format_doc_comment_time(1_700_000_100_000).ends_with(" UTC"));
        assert!(html.contains("class=\"comment-form\""));
        assert!(html.contains("data-collection=\"col-orders\""));
        assert!(html.contains("<select name=\"target\" aria-label=\"评论目标\">"));
        assert!(html.contains("<option value=\"collection:col-orders\">集合文档</option>"));
        assert!(html.contains("<option value=\"folder:fld-orders\">文件夹「订单管理」</option>"));
        assert!(html.contains("<option value=\"request:req-create\">请求「创建订单」</option>"));
        assert!(html.contains("var kind = split >= 0 ? target.slice(0, split) : 'collection';"));
        assert!(html.contains("target_kind: kind,"));
        assert!(html.contains("target_id: targetId,"));
        assert!(html.contains("fetch('/api/comments'"));
        let static_html = build_docs_site_html(
            &[collection],
            &comments,
            1_700_000_400_000,
            false,
        );
        assert!(!static_html.contains("class=\"comment-form\""));
        assert!(!static_html.contains("fetch('/api/comments'"));
    }
}
