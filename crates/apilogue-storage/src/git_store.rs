//! Git-friendly workspace mirror (AUTO-04 / AUTO-06).
//!
//! Writes collections, environments and globals as one deterministic,
//! pretty-printed JSON file per item under `<data_dir>/git/`. The mirror is
//! derived from `state.json` (the source of truth), is safe to commit to Git
//! (no timestamps, fixed key order, trailing newline) and never contains
//! literal credentials or secret variable values.

use crate::{atomic_write, stable_pretty_json, AppStateData, AuthData, CollectionData, EnvironmentData, VariableData};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const GIT_STORE_DIR: &str = "git";
pub const GIT_STORE_FORMAT: &str = "apilogue-git-store";
pub const GIT_STORE_VERSION: u32 = 1;

const README: &str = "# Apilogue Git 友好存储\n\
\n\
本目录由 Apilogue 自动生成，用于 Git 版本管理与可读 diff：\n\
\n\
- `collections/<id>.json`：每个集合一个文件（含文件夹、请求与脚本）\n\
- `environments/<id>.json`：每个环境一个文件\n\
- `globals.json`：全局变量\n\
- `manifest.json`：当前文件清单（无时间戳）\n\
\n\
说明：\n\
\n\
- 真实数据源是同目录上一级的 `state.json`；修改本目录文件不会回写应用。\n\
- 输出使用 2 空格缩进、固定字段顺序与结尾换行，相同数据重复写入字节完全一致。\n\
- 凭据安全：Auth Token / 密码 / API Key 字面量、Secret 变量值、敏感请求头与敏感 URL 查询参数会被清空或替换为 `***`；`{{变量}}` 模板保留。\n\
- 请求体、脚本源码与 Markdown 描述不做静态脱敏，请勿把含硬编码密钥的正文提交到公共仓库。\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitStoreSummary {
    pub directory: PathBuf,
    pub collections: usize,
    pub environments: usize,
    pub globals: usize,
    pub files: usize,
    pub removed_stale: usize,
}

#[derive(Serialize)]
struct GitStoreManifest {
    format: String,
    version: u32,
    collections: Vec<String>,
    environments: Vec<String>,
    globals: String,
}

fn is_template_value(value: &str) -> bool {
    value.contains("{{") && value.contains("}}")
}

fn scrub_auth(auth: &mut AuthData) {
    for field in [
        &mut auth.token,
        &mut auth.password,
        &mut auth.api_key_value,
        &mut auth.oauth_client_secret,
        &mut auth.oauth_access_token,
        &mut auth.oauth_refresh_token,
        &mut auth.aws_secret_access_key,
        &mut auth.aws_session_token,
        &mut auth.oauth1_consumer_secret,
        &mut auth.oauth1_token,
        &mut auth.oauth1_token_secret,
        &mut auth.hawk_key,
    ] {
        if !field.trim().is_empty() && !is_template_value(field) {
            field.clear();
        }
    }
}

fn scrub_variables(variables: &mut [VariableData]) {
    for variable in variables {
        if variable.secret {
            variable.value.clear();
            variable.initial_value = None;
        } else if let Some(initial) = &variable.initial_value {
            // ENV-10: Git mirrors persist the initial value, not local overrides.
            variable.value = initial.clone();
        }
    }
}

fn header_name_is_sensitive(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "authorization"
            | "proxy-authorization"
            | "cookie"
            | "set-cookie"
            | "x-api-key"
            | "api-key"
    ) || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("password")
        || lower.contains("apikey")
        || lower.contains("api-key")
}

pub(crate) fn scrub_headers_text_for_git(text: &str) -> String {
    text.lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return line.to_string();
            }
            let Some((name, value)) = line.split_once(':') else {
                return line.to_string();
            };
            if header_name_is_sensitive(name)
                && !value.trim().is_empty()
                && !is_template_value(value)
            {
                format!("{}: ***", name.trim())
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn sensitive_query_key(key: &str) -> bool {
    const SENSITIVE: &[&str] = &[
        "token",
        "access_token",
        "refresh_token",
        "id_token",
        "api_key",
        "apikey",
        "key",
        "secret",
        "client_secret",
        "password",
        "passwd",
        "pwd",
        "authorization",
        "auth",
        "session",
        "sid",
        "jwt",
        "signature",
        "sig",
    ];
    let lower = key.trim().to_ascii_lowercase();
    SENSITIVE.contains(&lower.as_str())
        || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("password")
        || lower.contains("apikey")
        || lower.contains("api_key")
}

pub(crate) fn scrub_url_for_git(url: &str) -> String {
    let (main, fragment) = match url.split_once('#') {
        Some((main, fragment)) => (main, Some(fragment)),
        None => (url, None),
    };
    let (before_query, query) = match main.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (main, None),
    };

    let (scheme, rest) = match before_query.find("://") {
        Some(idx) => before_query.split_at(idx + 3),
        None => ("", before_query),
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => rest.split_at(idx),
        None => (rest, ""),
    };
    let scrubbed_authority = match authority.rsplit_once('@') {
        Some((userinfo, host)) => match userinfo.split_once(':') {
            Some((user, pass)) if !pass.is_empty() && !is_template_value(pass) => {
                format!("{user}:***@{host}")
            }
            _ => authority.to_string(),
        },
        None => authority.to_string(),
    };

    let mut output = format!("{scheme}{scrubbed_authority}{path}");
    if let Some(query) = query {
        let scrubbed_query = query
            .split('&')
            .map(|pair| match pair.split_once('=') {
                Some((key, value))
                    if sensitive_query_key(key)
                        && !value.is_empty()
                        && !is_template_value(value) =>
                {
                    format!("{key}=***")
                }
                _ => pair.to_string(),
            })
            .collect::<Vec<_>>()
            .join("&");
        output.push('?');
        output.push_str(&scrubbed_query);
    }
    if let Some(fragment) = fragment {
        output.push('#');
        output.push_str(fragment);
    }
    output
}

fn redact_collection(collection: &CollectionData) -> CollectionData {
    let mut copy = collection.clone();
    scrub_auth(&mut copy.auth);
    for folder in &mut copy.folders {
        scrub_auth(&mut folder.auth);
    }
    scrub_variables(&mut copy.variables);
    for request in &mut copy.requests {
        scrub_auth(&mut request.auth);
        request.headers_text = scrub_headers_text_for_git(&request.headers_text);
        request.url = scrub_url_for_git(&request.url);
        for example in &mut request.examples {
            for (name, value) in &mut example.headers {
                if header_name_is_sensitive(name)
                    && !value.trim().is_empty()
                    && !is_template_value(value)
                {
                    *value = "***".to_string();
                }
            }
        }
    }
    copy
}

fn redact_environment(env: &EnvironmentData) -> EnvironmentData {
    let mut copy = env.clone();
    scrub_variables(&mut copy.variables);
    copy
}

fn redact_globals(globals: &[VariableData]) -> Vec<VariableData> {
    let mut copy = globals.to_vec();
    scrub_variables(&mut copy);
    copy
}

fn sanitize_git_file_stem(id: &str) -> String {
    let mapped: String = id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = mapped.trim_matches(|c| c == '.' || c == '_');
    if trimmed.is_empty() {
        "unnamed".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

fn unique_git_file_name(id: &str, used: &mut BTreeSet<String>) -> String {
    let base = sanitize_git_file_stem(id);
    let mut candidate = format!("{base}.json");
    let mut suffix = 2;
    while used.contains(&candidate.to_ascii_lowercase()) {
        candidate = format!("{base}-{suffix}.json");
        suffix += 1;
    }
    used.insert(candidate.to_ascii_lowercase());
    candidate
}

fn remove_stale_json(dir: &Path, expected_file_names: &BTreeSet<String>) -> io::Result<usize> {
    let mut removed = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_json = path
            .extension()
            .map(|ext| ext.eq_ignore_ascii_case("json"))
            .unwrap_or(false);
        if !is_json {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !expected_file_names.contains(&name) {
            fs::remove_file(&path)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Write the Git-friendly workspace mirror under `<data_dir>/git/`.
/// Idempotent: unchanged workspace data produces byte-identical files and no
/// timestamps are written. Stale per-item JSON files are removed.
pub fn write_git_friendly_store(
    data_dir: &Path,
    state: &AppStateData,
) -> io::Result<GitStoreSummary> {
    let root = data_dir.join(GIT_STORE_DIR);
    let collections_dir = root.join("collections");
    let environments_dir = root.join("environments");
    fs::create_dir_all(&collections_dir)?;
    fs::create_dir_all(&environments_dir)?;

    let mut collections: Vec<&CollectionData> = state.collections.iter().collect();
    collections.sort_by(|a, b| a.id.cmp(&b.id));
    let mut collection_files: BTreeSet<String> = BTreeSet::new();
    let mut collection_manifest: Vec<String> = Vec::new();
    let mut used = BTreeSet::new();
    for collection in &collections {
        let file = unique_git_file_name(&collection.id, &mut used);
        let clean = redact_collection(collection);
        let body = stable_pretty_json(&clean).map_err(io::Error::other)?;
        atomic_write(&collections_dir.join(&file), body.as_bytes())?;
        collection_manifest.push(format!("collections/{file}"));
        collection_files.insert(file);
    }
    collection_manifest.sort();

    let mut environments: Vec<&EnvironmentData> = state.environments.iter().collect();
    environments.sort_by(|a, b| a.id.cmp(&b.id));
    let mut environment_files: BTreeSet<String> = BTreeSet::new();
    let mut environment_manifest: Vec<String> = Vec::new();
    let mut used = BTreeSet::new();
    for env in &environments {
        let file = unique_git_file_name(&env.id, &mut used);
        let clean = redact_environment(env);
        let body = stable_pretty_json(&clean).map_err(io::Error::other)?;
        atomic_write(&environments_dir.join(&file), body.as_bytes())?;
        environment_manifest.push(format!("environments/{file}"));
        environment_files.insert(file);
    }
    environment_manifest.sort();

    let mut removed_stale = remove_stale_json(&collections_dir, &collection_files)?;
    removed_stale += remove_stale_json(&environments_dir, &environment_files)?;

    let globals = redact_globals(&state.globals);
    let globals_body = stable_pretty_json(&globals).map_err(io::Error::other)?;
    atomic_write(&root.join("globals.json"), globals_body.as_bytes())?;

    let manifest = GitStoreManifest {
        format: GIT_STORE_FORMAT.to_string(),
        version: GIT_STORE_VERSION,
        collections: collection_manifest,
        environments: environment_manifest,
        globals: "globals.json".to_string(),
    };
    let manifest_body = stable_pretty_json(&manifest).map_err(io::Error::other)?;
    atomic_write(&root.join("manifest.json"), manifest_body.as_bytes())?;
    atomic_write(&root.join("README.md"), README.as_bytes())?;

    Ok(GitStoreSummary {
        directory: root,
        collections: collections.len(),
        environments: environments.len(),
        globals: globals.len(),
        files: 3 + collection_files.len() + environment_files.len(),
        removed_stale,
    })
}
