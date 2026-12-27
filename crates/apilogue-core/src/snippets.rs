//! Runnable code snippet generation for the current request (REQ-20).
//!
//! The app resolves `{{variables}}`, path variables and auth before calling
//! [`generate_snippet`], so every language only has to turn the final request
//! (method / URL / headers / body / timeout / redirects) into idiomatic code.

use crate::model::FormField;

/// Target language / client library for generated code snippets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnippetLanguage {
    RustReqwest,
    JavaScriptFetch,
    JavaScriptAxios,
    PythonRequests,
    GoNetHttp,
    JavaOkHttp,
}

impl SnippetLanguage {
    pub const ALL: [SnippetLanguage; 6] = [
        SnippetLanguage::RustReqwest,
        SnippetLanguage::JavaScriptFetch,
        SnippetLanguage::JavaScriptAxios,
        SnippetLanguage::PythonRequests,
        SnippetLanguage::GoNetHttp,
        SnippetLanguage::JavaOkHttp,
    ];

    pub fn id(self) -> &'static str {
        match self {
            SnippetLanguage::RustReqwest => "rust_reqwest",
            SnippetLanguage::JavaScriptFetch => "js_fetch",
            SnippetLanguage::JavaScriptAxios => "js_axios",
            SnippetLanguage::PythonRequests => "python_requests",
            SnippetLanguage::GoNetHttp => "go_net_http",
            SnippetLanguage::JavaOkHttp => "java_okhttp",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SnippetLanguage::RustReqwest => "Rust · reqwest",
            SnippetLanguage::JavaScriptFetch => "JS · fetch",
            SnippetLanguage::JavaScriptAxios => "JS · axios",
            SnippetLanguage::PythonRequests => "Python · requests",
            SnippetLanguage::GoNetHttp => "Go · net/http",
            SnippetLanguage::JavaOkHttp => "Java · OkHttp",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|lang| lang.id() == id)
    }
}

/// Body payload of a snippet. Values are already template-resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnippetBody {
    None,
    Raw {
        content_type: String,
        content: String,
    },
    FormData {
        fields: Vec<FormField>,
    },
    UrlEncoded {
        fields: Vec<FormField>,
    },
    Binary {
        path: String,
        content_type: String,
    },
}

/// Final resolved request used to render code snippets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnippetRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: SnippetBody,
    /// Request timeout in milliseconds (None = library default).
    pub timeout_ms: Option<u64>,
    pub follow_redirects: bool,
}

/// Render runnable code for `lang`.
pub fn generate_snippet(req: &SnippetRequest, lang: SnippetLanguage) -> String {
    match lang {
        SnippetLanguage::RustReqwest => rust_snippet(req),
        SnippetLanguage::JavaScriptFetch => js_fetch_snippet(req),
        SnippetLanguage::JavaScriptAxios => js_axios_snippet(req),
        SnippetLanguage::PythonRequests => python_snippet(req),
        SnippetLanguage::GoNetHttp => go_snippet(req),
        SnippetLanguage::JavaOkHttp => java_snippet(req),
    }
}

fn normalized_method(req: &SnippetRequest) -> String {
    let method = req.method.trim().to_ascii_uppercase();
    if method.is_empty() {
        "GET".to_string()
    } else {
        method
    }
}

fn body_content_type(body: &SnippetBody) -> Option<&str> {
    match body {
        SnippetBody::Raw { content_type, .. } => Some(content_type.as_str()),
        SnippetBody::UrlEncoded { .. } => Some("application/x-www-form-urlencoded"),
        SnippetBody::Binary { content_type, .. } => Some(content_type.as_str()),
        SnippetBody::None | SnippetBody::FormData { .. } => None,
    }
}

fn normalized_headers(req: &SnippetRequest) -> Vec<(String, String)> {
    let mut headers = req.headers.clone();
    if let Some(content_type) = body_content_type(&req.body) {
        if !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        {
            headers.push(("Content-Type".to_string(), content_type.to_string()));
        }
    }
    headers
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn enabled_fields(fields: &[FormField]) -> impl Iterator<Item = &FormField> {
    fields
        .iter()
        .filter(|field| field.enabled && !field.name.trim().is_empty())
}

fn file_name_from_path(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("file")
        .to_string()
}

fn timeout_seconds(ms: u64) -> String {
    if ms % 1000 == 0 {
        (ms / 1000).to_string()
    } else {
        let text = format!("{:.3}", ms as f64 / 1000.0);
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn urlencoded_body(fields: &[FormField]) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for field in enabled_fields(fields) {
        serializer.append_pair(&field.name, &field.value);
    }
    serializer.finish()
}

fn double_quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let code = c as u32;
                if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    out.push('?');
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Rust string literal: multi-line bodies use a raw string when safe, otherwise
/// an escaped double-quoted literal (always valid Rust syntax).
fn rust_string(value: &str) -> String {
    let raw_safe = value.contains('\n')
        && !value.contains('\r')
        && !value.contains("\"#")
        && !value
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t');
    if raw_safe {
        format!("r#\"{value}\"#")
    } else {
        double_quoted(value)
    }
}

/// Go string literal: raw backtick string for clean multi-line bodies, else
/// an interpreted double-quoted literal.
fn go_string(value: &str) -> String {
    if value.contains('\n')
        && !value.contains('\r')
        && !value.contains('`')
        && !value.contains('\0')
    {
        format!("`{value}`")
    } else {
        double_quoted(value)
    }
}

fn js_string(value: &str) -> String {
    double_quoted(value)
}

fn python_string(value: &str) -> String {
    double_quoted(value)
}

fn java_string(value: &str) -> String {
    double_quoted(value)
}

/* ------------------------------- Rust reqwest ------------------------------- */

fn rust_snippet(req: &SnippetRequest) -> String {
    let method = normalized_method(req);
    let headers = normalized_headers(req);
    let mut out = String::new();
    out.push_str(
        "// Cargo.toml: reqwest = { version = \"0.12\", features = [\"blocking\", \"multipart\"] }\n\n",
    );
    out.push_str("fn main() -> Result<(), Box<dyn std::error::Error>> {\n");
    out.push_str("    let client = reqwest::blocking::Client::builder()\n");
    if let Some(ms) = req.timeout_ms.filter(|ms| *ms > 0) {
        out.push_str(&format!(
            "        .timeout(std::time::Duration::from_millis({ms}))\n"
        ));
    }
    if !req.follow_redirects {
        out.push_str("        .redirect(reqwest::redirect::Policy::none())\n");
    }
    out.push_str("        .build()?;\n\n");
    out.push_str("    let response = client\n");
    out.push_str(&format!(
        "        .request(reqwest::Method::from_bytes(b{})?, {})\n",
        rust_string(&method),
        rust_string(&req.url)
    ));
    for (name, value) in &headers {
        out.push_str(&format!(
            "        .header({}, {})\n",
            rust_string(name),
            rust_string(value)
        ));
    }
    match &req.body {
        SnippetBody::None => {}
        SnippetBody::Raw { content, .. } => {
            out.push_str(&format!("        .body({})\n", rust_string(content)));
        }
        SnippetBody::FormData { fields } => {
            out.push_str("        .multipart(reqwest::blocking::multipart::Form::new()\n");
            for field in enabled_fields(fields) {
                if field.is_file {
                    out.push_str(&format!(
                        "            .part({}, reqwest::blocking::multipart::Part::file({})?)\n",
                        rust_string(&field.name),
                        rust_string(&field.value)
                    ));
                } else {
                    out.push_str(&format!(
                        "            .text({}, {})\n",
                        rust_string(&field.name),
                        rust_string(&field.value)
                    ));
                }
            }
            out.push_str("        )\n");
        }
        SnippetBody::UrlEncoded { fields } => {
            out.push_str("        .form(&[\n");
            for field in enabled_fields(fields) {
                out.push_str(&format!(
                    "            ({}, {}),\n",
                    rust_string(&field.name),
                    rust_string(&field.value)
                ));
            }
            out.push_str("        ])\n");
        }
        SnippetBody::Binary { path, .. } => {
            out.push_str(&format!("        .body(std::fs::read({})?)\n", rust_string(path)));
        }
    }
    out.push_str("        .send()?;\n\n");
    out.push_str("    println!(\"Status: {}\", response.status());\n");
    out.push_str("    println!(\"{}\", response.text()?);\n");
    out.push_str("    Ok(())\n}\n");
    out
}

/* ----------------------------- JavaScript fetch ---------------------------- */

fn js_fetch_snippet(req: &SnippetRequest) -> String {
    let method = normalized_method(req);
    let headers = normalized_headers(req);
    let mut out = String::from("(async () => {\n");
    if let SnippetBody::FormData { fields } = &req.body {
        out.push_str("  const form = new FormData();\n");
        for field in enabled_fields(fields) {
            if field.is_file {
                out.push_str(&format!(
                    "  form.append({}, new Blob([require(\"fs\").readFileSync({})]), {});\n",
                    js_string(&field.name),
                    js_string(&field.value),
                    js_string(&file_name_from_path(&field.value))
                ));
            } else {
                out.push_str(&format!(
                    "  form.append({}, {});\n",
                    js_string(&field.name),
                    js_string(&field.value)
                ));
            }
        }
    }
    out.push_str(&format!(
        "  const response = await fetch({}, {{\n",
        js_string(&req.url)
    ));
    out.push_str(&format!("    method: {},\n", js_string(&method)));
    if !headers.is_empty() {
        out.push_str("    headers: {\n");
        for (name, value) in &headers {
            out.push_str(&format!(
                "      {}: {},\n",
                js_string(name),
                js_string(value)
            ));
        }
        out.push_str("    },\n");
    }
    match &req.body {
        SnippetBody::None => {}
        SnippetBody::Raw { content, .. } => {
            out.push_str(&format!("    body: {},\n", js_string(content)));
        }
        SnippetBody::FormData { .. } => {
            out.push_str("    body: form,\n");
        }
        SnippetBody::UrlEncoded { fields } => {
            out.push_str("    body: new URLSearchParams([\n");
            for field in enabled_fields(fields) {
                out.push_str(&format!(
                    "      [{}, {}],\n",
                    js_string(&field.name),
                    js_string(&field.value)
                ));
            }
            out.push_str("    ]),\n");
        }
        SnippetBody::Binary { path, .. } => {
            out.push_str(&format!(
                "    body: require(\"fs\").readFileSync({}),\n",
                js_string(path)
            ));
        }
    }
    if !req.follow_redirects {
        out.push_str("    redirect: \"manual\",\n");
    }
    if let Some(ms) = req.timeout_ms.filter(|ms| *ms > 0) {
        out.push_str(&format!("    signal: AbortSignal.timeout({ms}),\n"));
    }
    out.push_str("  });\n\n  console.log(response.status, await response.text());\n})();\n");
    out
}

/* ----------------------------- JavaScript axios ---------------------------- */

fn js_axios_snippet(req: &SnippetRequest) -> String {
    let method = normalized_method(req);
    let headers = normalized_headers(req);
    let is_form = matches!(req.body, SnippetBody::FormData { .. });
    let needs_fs = matches!(req.body, SnippetBody::Binary { .. })
        || matches!(&req.body, SnippetBody::FormData { fields }
            if fields.iter().any(|f| f.enabled && f.is_file));
    let mut out = String::from("(async () => {\n  const axios = require(\"axios\");\n");
    if needs_fs {
        out.push_str("  const fs = require(\"fs\");\n");
    }
    if is_form {
        out.push_str("  const FormData = require(\"form-data\");\n  const form = new FormData();\n");
        if let SnippetBody::FormData { fields } = &req.body {
            for field in enabled_fields(fields) {
                if field.is_file {
                    out.push_str(&format!(
                        "  form.append({}, fs.createReadStream({}));\n",
                        js_string(&field.name),
                        js_string(&field.value)
                    ));
                } else {
                    out.push_str(&format!(
                        "  form.append({}, {});\n",
                        js_string(&field.name),
                        js_string(&field.value)
                    ));
                }
            }
        }
    }
    out.push_str("  const response = await axios({\n");
    out.push_str(&format!(
        "    method: {},\n",
        js_string(&method.to_ascii_lowercase())
    ));
    out.push_str(&format!("    url: {},\n", js_string(&req.url)));
    if !headers.is_empty() || is_form {
        out.push_str("    headers: {\n");
        if is_form {
            out.push_str("      ...form.getHeaders(),\n");
        }
        for (name, value) in &headers {
            out.push_str(&format!(
                "      {}: {},\n",
                js_string(name),
                js_string(value)
            ));
        }
        out.push_str("    },\n");
    }
    match &req.body {
        SnippetBody::None => {}
        SnippetBody::Raw { content, .. } => {
            out.push_str(&format!("    data: {},\n", js_string(content)));
        }
        SnippetBody::FormData { .. } => {
            out.push_str("    data: form,\n");
        }
        SnippetBody::UrlEncoded { fields } => {
            out.push_str("    data: new URLSearchParams([\n");
            for field in enabled_fields(fields) {
                out.push_str(&format!(
                    "      [{}, {}],\n",
                    js_string(&field.name),
                    js_string(&field.value)
                ));
            }
            out.push_str("    ]),\n");
        }
        SnippetBody::Binary { path, .. } => {
            out.push_str(&format!(
                "    data: fs.readFileSync({}),\n",
                js_string(path)
            ));
        }
    }
    if let Some(ms) = req.timeout_ms.filter(|ms| *ms > 0) {
        out.push_str(&format!("    timeout: {ms},\n"));
    }
    if !req.follow_redirects {
        out.push_str("    maxRedirects: 0,\n");
    }
    out.push_str("  });\n\n  console.log(response.status, response.data);\n})();\n");
    out
}

/* ------------------------------ Python requests ----------------------------- */

fn python_snippet(req: &SnippetRequest) -> String {
    let method = normalized_method(req);
    let headers = normalized_headers(req);
    let mut out = String::from("import requests\n\n");
    out.push_str(&format!("url = {}\n", python_string(&req.url)));
    if !headers.is_empty() {
        out.push_str("headers = {\n");
        for (name, value) in &headers {
            out.push_str(&format!(
                "    {}: {},\n",
                python_string(name),
                python_string(value)
            ));
        }
        out.push_str("}\n");
    }
    let body_arg = match &req.body {
        SnippetBody::None => None,
        SnippetBody::Raw { content, .. } => {
            out.push_str(&format!("data = {}\n", python_string(content)));
            Some("data=data")
        }
        SnippetBody::FormData { fields } => {
            out.push_str("files = [\n");
            for field in enabled_fields(fields) {
                if field.is_file {
                    out.push_str(&format!(
                        "    ({}, open({}, \"rb\")),\n",
                        python_string(&field.name),
                        python_string(&field.value)
                    ));
                } else {
                    out.push_str(&format!(
                        "    ({}, (None, {})),\n",
                        python_string(&field.name),
                        python_string(&field.value)
                    ));
                }
            }
            out.push_str("]\n");
            Some("files=files")
        }
        SnippetBody::UrlEncoded { fields } => {
            out.push_str("data = [\n");
            for field in enabled_fields(fields) {
                out.push_str(&format!(
                    "    ({}, {}),\n",
                    python_string(&field.name),
                    python_string(&field.value)
                ));
            }
            out.push_str("]\n");
            Some("data=data")
        }
        SnippetBody::Binary { path, .. } => {
            out.push_str(&format!(
                "data = open({}, \"rb\").read()\n",
                python_string(path)
            ));
            Some("data=data")
        }
    };
    let mut args: Vec<String> = vec![python_string(&method), "url".to_string()];
    if !headers.is_empty() {
        args.push("headers=headers".to_string());
    }
    if let Some(body_arg) = body_arg {
        args.push(body_arg.to_string());
    }
    if let Some(ms) = req.timeout_ms.filter(|ms| *ms > 0) {
        args.push(format!("timeout={}", timeout_seconds(ms)));
    }
    if !req.follow_redirects {
        args.push("allow_redirects=False".to_string());
    }
    out.push_str("\nresponse = requests.request(\n");
    for arg in &args {
        out.push_str(&format!("    {arg},\n"));
    }
    out.push_str(")\n\nprint(response.status_code)\nprint(response.text)\n");
    out
}

/* --------------------------------- Go net/http ------------------------------ */

fn go_snippet(req: &SnippetRequest) -> String {
    let method = normalized_method(req);
    let headers = normalized_headers(req);
    let timeout = req.timeout_ms.filter(|ms| *ms > 0);
    let mut imports: Vec<&str> = vec!["fmt", "io", "net/http"];
    if timeout.is_some() {
        imports.push("time");
    }
    let mut body_code = String::new();
    let mut header_extra: Option<String> = None;
    match &req.body {
        SnippetBody::None => {
            body_code.push_str("    var body io.Reader\n");
        }
        SnippetBody::Raw { content, .. } => {
            imports.push("strings");
            body_code.push_str(&format!(
                "    body := strings.NewReader({})\n",
                go_string(content)
            ));
        }
        SnippetBody::UrlEncoded { fields } => {
            imports.push("strings");
            let encoded = urlencoded_body(fields);
            body_code.push_str(&format!(
                "    body := strings.NewReader({})\n",
                go_string(&encoded)
            ));
        }
        SnippetBody::Binary { path, .. } => {
            imports.push("os");
            imports.push("bytes");
            body_code.push_str(&format!(
                "    fileBytes, err := os.ReadFile({})\n    if err != nil {{\n        panic(err)\n    }}\n    body := bytes.NewReader(fileBytes)\n",
                go_string(path)
            ));
        }
        SnippetBody::FormData { fields } => {
            imports.push("bytes");
            imports.push("mime/multipart");
            let has_file = fields.iter().any(|f| f.enabled && f.is_file);
            if has_file {
                imports.push("os");
                imports.push("path/filepath");
            }
            body_code.push_str(
                "    var bodyBuf bytes.Buffer\n    writer := multipart.NewWriter(&bodyBuf)\n",
            );
            for (index, field) in enabled_fields(fields).enumerate() {
                if field.is_file {
                    body_code.push_str(&format!(
                        "    part{index}, err := writer.CreateFormFile({}, filepath.Base({}))\n    if err != nil {{\n        panic(err)\n    }}\n    file{index}, err := os.Open({})\n    if err != nil {{\n        panic(err)\n    }}\n    _, err = io.Copy(part{index}, file{index})\n    if err != nil {{\n        panic(err)\n    }}\n    file{index}.Close()\n",
                        go_string(&field.name),
                        go_string(&field.value),
                        go_string(&field.value)
                    ));
                } else {
                    body_code.push_str(&format!(
                        "    writer.WriteField({}, {})\n",
                        go_string(&field.name),
                        go_string(&field.value)
                    ));
                }
            }
            body_code.push_str("    writer.Close()\n    body := &bodyBuf\n");
            header_extra =
                Some("    req.Header.Set(\"Content-Type\", writer.FormDataContentType())\n".to_string());
        }
    }
    imports.sort_unstable();
    imports.dedup();

    let mut out = String::from("package main\n\nimport (\n");
    for import in imports {
        out.push_str(&format!("    \"{import}\"\n"));
    }
    out.push_str(")\n\nfunc main() {\n");
    out.push_str(&format!(
        "    url := {}\n    method := {}\n\n",
        go_string(&req.url),
        go_string(&method)
    ));
    out.push_str(&body_code);
    out.push_str(
        "\n    req, err := http.NewRequest(method, url, body)\n    if err != nil {\n        panic(err)\n    }\n",
    );
    for (name, value) in &headers {
        out.push_str(&format!(
            "    req.Header.Set({}, {})\n",
            go_string(name),
            go_string(value)
        ));
    }
    if let Some(extra) = header_extra {
        out.push_str(&extra);
    }
    let mut client_fields = String::new();
    if let Some(ms) = timeout {
        client_fields.push_str(&format!("        Timeout: {ms} * time.Millisecond,\n"));
    }
    if !req.follow_redirects {
        client_fields.push_str(
            "        CheckRedirect: func(req *http.Request, via []*http.Request) error {\n            return http.ErrUseLastResponse\n        },\n",
        );
    }
    if client_fields.is_empty() {
        out.push_str("\n    client := &http.Client{}\n");
    } else {
        out.push_str("\n    client := &http.Client{\n");
        out.push_str(&client_fields);
        out.push_str("    }\n");
    }
    out.push_str(
        "\n    resp, err := client.Do(req)\n    if err != nil {\n        panic(err)\n    }\n    defer resp.Body.Close()\n\n    fmt.Println(resp.Status)\n    respBody, _ := io.ReadAll(resp.Body)\n    fmt.Println(string(respBody))\n}\n",
    );
    out
}

/* -------------------------------- Java OkHttp ------------------------------- */

fn java_snippet(req: &SnippetRequest) -> String {
    let method = normalized_method(req);
    let headers = normalized_headers(req);
    let timeout = req.timeout_ms.filter(|ms| *ms > 0);
    let needs_file = matches!(req.body, SnippetBody::Binary { .. })
        || matches!(&req.body, SnippetBody::FormData { fields }
            if fields.iter().any(|f| f.enabled && f.is_file));
    let mut out = String::from("import java.io.IOException;\n");
    if needs_file {
        out.push_str("import java.io.File;\n");
    }
    if timeout.is_some() {
        out.push_str("import java.util.concurrent.TimeUnit;\n");
    }
    out.push_str("import okhttp3.*;\n\npublic class Main {\n    public static void main(String[] args) throws IOException {\n");

    let mut client_options = String::new();
    if !req.follow_redirects {
        client_options.push_str("                .followRedirects(false)\n");
    }
    if let Some(ms) = timeout {
        client_options.push_str(&format!(
            "                .connectTimeout({ms}, TimeUnit.MILLISECONDS)\n                .readTimeout({ms}, TimeUnit.MILLISECONDS)\n                .writeTimeout({ms}, TimeUnit.MILLISECONDS)\n"
        ));
    }
    if client_options.is_empty() {
        out.push_str("        OkHttpClient client = new OkHttpClient();\n");
    } else {
        out.push_str("        OkHttpClient client = new OkHttpClient.Builder()\n");
        out.push_str(&client_options);
        out.push_str("                .build();\n");
    }

    let mut has_body = false;
    let mut body_media_type = false;
    match &req.body {
        SnippetBody::None => {}
        SnippetBody::Raw {
            content,
            content_type,
        } => {
            has_body = true;
            body_media_type = true;
            let ct = header_value(&headers, "content-type").unwrap_or(content_type.as_str());
            out.push_str(&format!(
                "\n        MediaType mediaType = MediaType.parse({});\n",
                java_string(ct)
            ));
            out.push_str(&format!(
                "        RequestBody body = RequestBody.create(mediaType, {});\n",
                java_string(content)
            ));
        }
        SnippetBody::UrlEncoded { fields } => {
            has_body = true;
            body_media_type = true;
            let ct = header_value(&headers, "content-type")
                .unwrap_or("application/x-www-form-urlencoded");
            let encoded = urlencoded_body(fields);
            out.push_str(&format!(
                "\n        MediaType mediaType = MediaType.parse({});\n",
                java_string(ct)
            ));
            out.push_str(&format!(
                "        RequestBody body = RequestBody.create(mediaType, {});\n",
                java_string(&encoded)
            ));
        }
        SnippetBody::Binary {
            path,
            content_type,
        } => {
            has_body = true;
            body_media_type = true;
            let ct = header_value(&headers, "content-type").unwrap_or(content_type.as_str());
            out.push_str(&format!(
                "\n        MediaType mediaType = MediaType.parse({});\n",
                java_string(ct)
            ));
            out.push_str(&format!(
                "        RequestBody body = RequestBody.create(mediaType, new File({}));\n",
                java_string(path)
            ));
        }
        SnippetBody::FormData { fields } => {
            has_body = true;
            body_media_type = true;
            out.push_str(
                "\n        RequestBody body = new MultipartBody.Builder()\n                .setType(MultipartBody.FORM)\n",
            );
            for field in enabled_fields(fields) {
                if field.is_file {
                    out.push_str(&format!(
                        "                .addFormDataPart({}, {}, RequestBody.create(MediaType.parse(\"application/octet-stream\"), new File({})))\n",
                        java_string(&field.name),
                        java_string(&file_name_from_path(&field.value)),
                        java_string(&field.value)
                    ));
                } else {
                    out.push_str(&format!(
                        "                .addFormDataPart({}, {})\n",
                        java_string(&field.name),
                        java_string(&field.value)
                    ));
                }
            }
            out.push_str("                .build();\n");
        }
    }

    let body_expr = if has_body {
        "body".to_string()
    } else if matches!(method.as_str(), "GET" | "HEAD") {
        "null".to_string()
    } else {
        out.push_str(
            "\n        RequestBody body = RequestBody.create(null, new byte[0]);\n",
        );
        "body".to_string()
    };
    out.push_str("\n        Request request = new Request.Builder()\n");
    out.push_str(&format!("                .url({})\n", java_string(&req.url)));
    out.push_str(&format!(
        "                .method({}, {})\n",
        java_string(&method),
        body_expr
    ));
    for (name, value) in &headers {
        if body_media_type && name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "                .addHeader({}, {})\n",
            java_string(name),
            java_string(value)
        ));
    }
    out.push_str("                .build();\n\n");
    out.push_str(
        "        try (Response response = client.newCall(request).execute()) {\n            System.out.println(response.code());\n            System.out.println(response.body() != null ? response.body().string() : \"\");\n        }\n    }\n}\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_post() -> SnippetRequest {
        SnippetRequest {
            method: "POST".into(),
            url: "https://api.example.com/v1/users?active=true".into(),
            headers: vec![
                ("Accept".into(), "application/json".into()),
                ("Authorization".into(), "Bearer tok\"en".into()),
            ],
            body: SnippetBody::Raw {
                content_type: "application/json".into(),
                content: "{\n  \"name\": \"林知夏\"\n}".into(),
            },
            timeout_ms: Some(30_000),
            follow_redirects: false,
        }
    }

    #[test]
    fn snippet_rust_and_python_include_headers_body_and_options() {
        let req = json_post();
        let rust = generate_snippet(&req, SnippetLanguage::RustReqwest);
        assert!(rust.contains("reqwest::Method::from_bytes(b\"POST\")?"));
        assert!(rust.contains(".request(reqwest::Method::from_bytes(b\"POST\")?, \"https://api.example.com/v1/users?active=true\")"));
        assert!(rust.contains(".header(\"Accept\", \"application/json\")"));
        assert!(rust.contains(".header(\"Authorization\", \"Bearer tok\\\"en\")"));
        assert!(rust.contains(".timeout(std::time::Duration::from_millis(30000))"));
        assert!(rust.contains(".redirect(reqwest::redirect::Policy::none())"));
        assert!(rust.contains(".body(r#\"{\n  \"name\": \"林知夏\"\n}\"#)"));
        assert!(rust.contains(".send()?;"));

        let python = generate_snippet(&req, SnippetLanguage::PythonRequests);
        assert!(python.contains("import requests"));
        assert!(python.contains("url = \"https://api.example.com/v1/users?active=true\""));
        assert!(python.contains("    \"Authorization\": \"Bearer tok\\\"en\","));
        assert!(python.contains("data = \"{\\n  \\\"name\\\": \\\"林知夏\\\"\\n}\""));
        assert!(python.contains("    \"POST\","));
        assert!(python.contains("    timeout=30,"));
        assert!(python.contains("    allow_redirects=False,"));
        assert!(python.contains("print(response.text)"));
    }

    #[test]
    fn snippet_js_fetch_and_axios_handle_form_data_files() {
        let req = SnippetRequest {
            method: "POST".into(),
            url: "https://api.example.com/upload".into(),
            headers: vec![("X-Trace".into(), "abc".into())],
            body: SnippetBody::FormData {
                fields: vec![
                    FormField::text("title", "报告"),
                    FormField::file("attachment", "C:\\tmp\\a.png"),
                ],
            },
            timeout_ms: Some(5_000),
            follow_redirects: false,
        };

        let fetch = generate_snippet(&req, SnippetLanguage::JavaScriptFetch);
        assert!(fetch.contains("const form = new FormData();"));
        assert!(fetch.contains("form.append(\"title\", \"报告\");"));
        assert!(fetch.contains("form.append(\"attachment\", new Blob([require(\"fs\").readFileSync(\"C:\\\\tmp\\\\a.png\")]), \"a.png\");"));
        assert!(fetch.contains("body: form,"));
        assert!(fetch.contains("redirect: \"manual\","));
        assert!(fetch.contains("signal: AbortSignal.timeout(5000),"));
        assert!(!fetch.contains("Content-Type"));

        let axios = generate_snippet(&req, SnippetLanguage::JavaScriptAxios);
        assert!(axios.contains("const axios = require(\"axios\");"));
        assert!(axios.contains("const fs = require(\"fs\");"));
        assert!(axios.contains("const FormData = require(\"form-data\");"));
        assert!(axios.contains("form.append(\"attachment\", fs.createReadStream(\"C:\\\\tmp\\\\a.png\"));"));
        assert!(axios.contains("...form.getHeaders(),"));
        assert!(axios.contains("data: form,"));
        assert!(axios.contains("timeout: 5000,"));
        assert!(axios.contains("maxRedirects: 0,"));
    }

    #[test]
    fn snippet_go_and_java_handle_urlencoded_binary_and_redirects() {
        let req = SnippetRequest {
            method: "PUT".into(),
            url: "https://api.example.com/search".into(),
            headers: vec![("Accept".into(), "application/json".into())],
            body: SnippetBody::UrlEncoded {
                fields: vec![
                    FormField::text("name", "a b"),
                    FormField::text("tag", "a&b"),
                ],
            },
            timeout_ms: Some(1_500),
            follow_redirects: false,
        };
        let go = generate_snippet(&req, SnippetLanguage::GoNetHttp);
        assert!(go.contains("    \"strings\"\n"));
        assert!(go.contains("    \"time\"\n"));
        assert!(go.contains("body := strings.NewReader(\"name=a+b&tag=a%26b\")"));
        assert!(go.contains("Timeout: 1500 * time.Millisecond,"));
        assert!(go.contains("return http.ErrUseLastResponse"));
        assert!(go.contains("req.Header.Set(\"Content-Type\", \"application/x-www-form-urlencoded\")"));

        let java = generate_snippet(&req, SnippetLanguage::JavaOkHttp);
        assert!(java.contains("import java.util.concurrent.TimeUnit;"));
        assert!(java.contains(".followRedirects(false)"));
        assert!(java.contains(".connectTimeout(1500, TimeUnit.MILLISECONDS)"));
        assert!(java.contains("MediaType.parse(\"application/x-www-form-urlencoded\")"));
        assert!(java.contains("RequestBody.create(mediaType, \"name=a+b&tag=a%26b\")"));
        assert!(java.contains(".method(\"PUT\", body)"));
        assert!(!java.contains(".addHeader(\"Content-Type\""));
        assert!(java.contains("        }\n    }\n}\n"));

        let binary = SnippetRequest {
            method: "POST".into(),
            url: "https://api.example.com/blob".into(),
            headers: Vec::new(),
            body: SnippetBody::Binary {
                path: "C:\\Users\\me\\blob.bin".into(),
                content_type: "application/octet-stream".into(),
            },
            timeout_ms: None,
            follow_redirects: true,
        };
        let go = generate_snippet(&binary, SnippetLanguage::GoNetHttp);
        assert!(go.contains("    \"bytes\"\n"));
        assert!(go.contains("    \"os\"\n"));
        assert!(go.contains("fileBytes, err := os.ReadFile(\"C:\\\\Users\\\\me\\\\blob.bin\")"));
        assert!(go.contains("body := bytes.NewReader(fileBytes)"));
        assert!(go.contains("client := &http.Client{}"));
        assert!(!go.contains("\"time\""));
        let java = generate_snippet(&binary, SnippetLanguage::JavaOkHttp);
        assert!(java.contains("import java.io.File;"));
        assert!(java.contains("RequestBody.create(mediaType, new File(\"C:\\\\Users\\\\me\\\\blob.bin\"))"));
        assert!(java.contains("OkHttpClient client = new OkHttpClient();"));
        assert!(java.contains(".method(\"POST\", body)"));
        assert!(!java.contains("TimeUnit"));
    }

    #[test]
    fn snippet_get_without_body_escapes_literals_and_exposes_languages() {
        let req = SnippetRequest {
            method: "get".into(),
            url: "https://api.example.com/items".into(),
            headers: Vec::new(),
            body: SnippetBody::None,
            timeout_ms: None,
            follow_redirects: true,
        };
        let fetch = generate_snippet(&req, SnippetLanguage::JavaScriptFetch);
        assert!(fetch.contains("method: \"GET\","));
        assert!(!fetch.contains("body:"));
        let axios = generate_snippet(&req, SnippetLanguage::JavaScriptAxios);
        assert!(axios.contains("method: \"get\","));
        assert!(!axios.contains("data:"));
        let python = generate_snippet(&req, SnippetLanguage::PythonRequests);
        assert!(python.contains("response = requests.request(\n    \"GET\",\n    url,\n)"));
        assert!(!python.contains("headers="));
        assert!(!python.contains("timeout="));
        let go = generate_snippet(&req, SnippetLanguage::GoNetHttp);
        assert!(go.contains("    var body io.Reader\n"));
        assert!(go.contains("resp, err := client.Do(req)"));
        let java = generate_snippet(&req, SnippetLanguage::JavaOkHttp);
        assert!(java.contains(".method(\"GET\", null)"));

        // Bodies with quotes / CRLF / raw-string delimiters must stay escaped.
        let tricky = SnippetRequest {
            method: "POST".into(),
            url: "https://api.example.com/echo".into(),
            headers: Vec::new(),
            body: SnippetBody::Raw {
                content_type: "text/plain".into(),
                content: "line1\r\n\"#`end".into(),
            },
            timeout_ms: None,
            follow_redirects: true,
        };
        let rust = generate_snippet(&tricky, SnippetLanguage::RustReqwest);
        assert!(rust.contains(".body(\"line1\\r\\n\\\"#`end\")"));
        assert!(!rust.contains("r#\""));
        let go = generate_snippet(&tricky, SnippetLanguage::GoNetHttp);
        assert!(go.contains("strings.NewReader(\"line1\\r\\n\\\"#`end\")"));
        let python = generate_snippet(&tricky, SnippetLanguage::PythonRequests);
        assert!(python.contains("data = \"line1\\r\\n\\\"#`end\""));

        let ids: Vec<&str> = SnippetLanguage::ALL.iter().map(|lang| lang.id()).collect();
        assert_eq!(ids.len(), 6);
        assert_eq!(SnippetLanguage::from_id("python_requests"), Some(SnippetLanguage::PythonRequests));
        assert_eq!(SnippetLanguage::from_id("unknown"), None);
        assert_eq!(SnippetLanguage::ALL[2].label(), "JS · axios");
    }
}
