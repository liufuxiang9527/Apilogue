//! apilogue-cli：Apilogue 本地命令行集合运行器（AUTO-01 / AUTO-02）。
//!
//! 直接读取本地数据目录中的 `state.json`（集合 / 环境 / 全局变量），
//! 按桌面端 Runner 的语义顺序执行集合请求，支持数据文件迭代、失败重试、
//! 请求间隔、JSON 报告与 JUnit 报告。

mod lang;
mod report;
mod run;

use crate::lang::CliLang;
use std::path::PathBuf;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

enum Command {
    Help,
    Version,
    Run(run::RunOptions),
    List {
        data_dir: Option<PathBuf>,
        lang: CliLang,
    },
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let env_lang = std::env::var("APILOGUE_LANG").ok();
    let default_lang = CliLang::detect(env_lang.as_deref());
    let (lang, args) = match extract_lang(&raw_args, default_lang) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{}", format_error(default_lang, &message));
            return ExitCode::from(2);
        }
    };
    match parse_command(&args, lang) {
        Ok(Command::Help) => {
            println!("{}", help_text(lang));
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("apilogue-cli {VERSION}");
            ExitCode::SUCCESS
        }
        Ok(Command::List { data_dir, lang }) => match list_command(data_dir, lang) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{}", format_error(lang, &message));
                ExitCode::from(2)
            }
        },
        Ok(Command::Run(options)) => {
            let lang = options.lang;
            match run::run_command(options) {
                Ok(code) => ExitCode::from(code),
                Err(message) => {
                    eprintln!("{}", format_error(lang, &message));
                    ExitCode::from(2)
                }
            }
        }
        Err(message) => {
            eprintln!(
                "{}",
                lang.m(
                    format!("错误：{message}\n\n运行 `apilogue-cli --help` 查看用法。"),
                    format!("Error: {message}\n\nRun `apilogue-cli --help` for usage."),
                )
            );
            ExitCode::from(2)
        }
    }
}

fn format_error(lang: CliLang, message: &str) -> String {
    lang.m(format!("错误：{message}"), format!("Error: {message}"))
}

/// Extract `--lang <id>` / `--lang=<id>` anywhere in the argument list.
fn extract_lang(
    args: &[String],
    default_lang: CliLang,
) -> Result<(CliLang, Vec<String>), String> {
    let mut lang = default_lang;
    let mut rest = Vec::with_capacity(args.len());
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--lang" {
            let Some(value) = args.get(index + 1) else {
                return Err(parse_language_error(default_lang, "--lang", None));
            };
            if value.starts_with("--") {
                return Err(parse_language_error(default_lang, "--lang", None));
            }
            lang = parse_language_value(value, default_lang)?;
            index += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--lang=") {
            lang = parse_language_value(value, default_lang)?;
            index += 1;
            continue;
        }
        rest.push(args[index].clone());
        index += 1;
    }
    Ok((lang, rest))
}

fn parse_language_error(lang: CliLang, key: &str, value: Option<&str>) -> String {
    match value {
        Some(value) => lang.m(
            format!("选项 {key} 的值「{value}」无效（可选：zh-CN、en-US）"),
            format!("Invalid value \"{value}\" for {key} (supported: zh-CN, en-US)"),
        ),
        None => lang.m(
            format!("选项 {key} 缺少参数值"),
            format!("Option {key} requires a value"),
        ),
    }
}

fn parse_language_value(raw: &str, lang: CliLang) -> Result<CliLang, String> {
    CliLang::from_id(raw).ok_or_else(|| parse_language_error(lang, "--lang", Some(raw)))
}

fn help_text(lang: CliLang) -> String {
    if lang.is_en() {
        return format!(
            "Apilogue CLI Runner (apilogue-cli {VERSION})

Usage:
  apilogue-cli run --data-dir <dir> --collection <id-or-name> [options]
  apilogue-cli list --data-dir <dir>
  apilogue-cli --version
  apilogue-cli --help | -h

run options:
  --data-dir <dir>            Data directory (defaults to the Apilogue data directory)
  --collection <id-or-name>   Collection to run (required; exact id or name match)
  --environment <id-or-name>  Environment (defaults to the active environment)
  --iterations <N>            Iterations (1–10000, default 1; capped by data rows when provided)
  --data <csv|json>           Runner data file (CSV / JSON, UTF-8 or GBK)
  --delay-ms <ms>             Delay between requests (0–60000, default 0)
  --retries <N>               Failure retries (0–10, default 0; total attempts = 1 + N)
  --stop-on-error             Stop remaining requests and iterations after a final failure
  --script-timeout-ms <ms>    Per-script timeout (50–600000, default 5000)
  --report-json <file>        Write a JSON run report
  --report-junit <file>       Write a JUnit XML run report

list options:
  --data-dir <dir>            Data directory (defaults to the Apilogue data directory)

Other:
  --lang <zh-CN|en-US>        Output language (default zh-CN; APILOGUE_LANG is also honored)
  --version                   Print version (apilogue-cli <version>)
  --help, -h                  Show this help

Notes:
  - Options accept both `--key value` and `--key=value` forms.
  - Variable precedence: globals < collection < environment < current data row < APILOGUE_BASE_URL (overrides base_url).
  - Each request runs Pre-request scripts (collection → folder ancestors → request), sends the HTTP request,
    then runs Tests scripts (same inheritance order); scripts run in a QuickJS sandbox (default timeout 5000 ms).
  - Supports setNextRequest (jump by request name / id or stop with null), skipRequest and an in-run Cookie Jar
    (automatic Cookie sending / Set-Cookie capture across requests, shared with pm.sendRequest).
  - Reuses state.json global proxy / bypass / PAC script / TLS verification / custom CA and client certificates;
    expired OAuth2 tokens are refreshed in memory only (not written back to state.json).

Exit codes:
  0  All requests passed
  1  One or more requests failed (HTTP error, script error or failed assertion)
  2  Usage or configuration error (state read failure, missing collection / environment, data parse failure, report write failure, etc.)"
        );
    }
    format!(
        "Apilogue CLI Runner（apilogue-cli {VERSION}）

用法：
  apilogue-cli run --data-dir <目录> --collection <id或名称> [选项]
  apilogue-cli list --data-dir <目录>
  apilogue-cli --version
  apilogue-cli --help | -h

run 选项：
  --data-dir <目录>         数据目录（省略时使用 Apilogue 默认数据目录）
  --collection <id或名称>   要运行的集合（必填；按 id 或名称精确匹配）
  --environment <id或名称>  环境（省略时使用当前激活环境）
  --iterations <N>          迭代次数（1–10000，默认 1；提供数据文件时取与行数的较小值）
  --data <csv|json>         运行数据文件（CSV / JSON，支持 UTF-8 与 GBK）
  --delay-ms <毫秒>         请求之间的间隔（0–60000，默认 0）
  --retries <N>             失败重试次数（0–10，默认 0；总尝试次数为 1 + N）
  --stop-on-error           请求最终失败后停止后续请求与迭代
  --script-timeout-ms <毫秒> 单脚本超时（50–600000，默认 5000）
  --report-json <文件>      写出 JSON 运行报告
  --report-junit <文件>     写出 JUnit XML 运行报告

list 选项：
  --data-dir <目录>         数据目录（省略时使用 Apilogue 默认数据目录）

其他：
  --lang <zh-CN|en-US>      输出语言（默认 zh-CN；也可用环境变量 APILOGUE_LANG）
  --version                 打印版本（apilogue-cli <版本>）
  --help, -h                显示本帮助

说明：
  - 选项同时支持 `--key value` 与 `--key=value` 两种写法。
  - 变量优先级：全局变量 < 集合变量 < 环境变量 < 数据文件当前行 < APILOGUE_BASE_URL（覆盖 base_url）。
  - 每个请求先执行 Pre-request 脚本（集合 → 文件夹祖先链 → 请求），再发送 HTTP 请求，
    最后执行 Tests 脚本（同一继承顺序）；脚本在 QuickJS 沙箱中运行，单脚本超时默认 5000 ms。
  - 支持 setNextRequest（按请求名称 / id 跳转或 null 停止）、skipRequest（跳过当前请求）与
    运行内 Cookie Jar（跨请求自动携带 / 回写 Set-Cookie，pm.sendRequest 共享）。
  - 沿用 state.json 的全局代理 / 代理绕过 / PAC 脚本 / TLS 校验 / 自定义 CA 与客户端证书；
    OAuth2 过期令牌在运行中自动刷新（仅内存缓存，不写回 state.json）。

退出码：
  0  全部请求通过
  1  存在失败的请求（HTTP 错误、脚本错误或断言失败）
  2  用法或配置错误（状态文件读取失败、集合 / 环境不存在、数据文件解析失败、报告写入失败等）"
    )
}

fn parse_command(args: &[String], lang: CliLang) -> Result<Command, String> {
    let Some(first) = args.first() else {
        return Err(lang.m(
            "缺少命令（可用命令：run、list、--help、--version）",
            "Missing command (available: run, list, --help, --version)",
        ));
    };
    match first.as_str() {
        "--help" | "-h" | "help" => Ok(Command::Help),
        "--version" | "-V" => Ok(Command::Version),
        "run" => parse_run(&args[1..], lang),
        "list" => parse_list(&args[1..], lang),
        other => Err(lang.m(
            format!("未知命令「{other}」（可用命令：run、list、--help、--version）"),
            format!("Unknown command \"{other}\" (available: run, list, --help, --version)"),
        )),
    }
}

/// 把 `--key=value` 拆为 `(key, Some(value))`，其余原样返回 `(arg, None)`。
fn split_option(arg: &str) -> (String, Option<String>) {
    if arg.starts_with("--")
        && let Some((key, value)) = arg.split_once('=')
    {
        return (key.to_string(), Some(value.to_string()));
    }
    (arg.to_string(), None)
}

fn take_value(
    args: &[String],
    index: &mut usize,
    key: &str,
    inline: Option<String>,
    lang: CliLang,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value);
    }
    let Some(next) = args.get(*index + 1) else {
        return Err(lang.m(
            format!("选项 {key} 缺少参数值"),
            format!("Option {key} requires a value"),
        ));
    };
    if next.starts_with("--") {
        return Err(lang.m(
            format!("选项 {key} 缺少参数值"),
            format!("Option {key} requires a value"),
        ));
    }
    *index += 1;
    Ok(next.clone())
}

fn non_empty(key: &str, value: String, lang: CliLang) -> Result<PathBuf, String> {
    if value.trim().is_empty() {
        return Err(lang.m(
            format!("选项 {key} 的值不能为空"),
            format!("Option {key} value cannot be empty"),
        ));
    }
    Ok(PathBuf::from(value))
}

fn parse_clamped(key: &str, raw: &str, min: i64, max: i64, lang: CliLang) -> Result<i64, String> {
    let trimmed = raw.trim();
    let value: i64 = trimmed.parse().map_err(|_| {
        lang.m(
            format!("选项 {key} 的值「{raw}」不是有效整数"),
            format!("Invalid integer for option {key}: \"{raw}\""),
        )
    })?;
    Ok(value.clamp(min, max))
}

fn parse_run(args: &[String], lang: CliLang) -> Result<Command, String> {
    let mut data_dir: Option<PathBuf> = None;
    let mut collection: Option<String> = None;
    let mut environment: Option<String> = None;
    let mut iterations: Option<usize> = None;
    let mut data_file: Option<PathBuf> = None;
    let mut delay_ms: u64 = 0;
    let mut retries: u32 = 0;
    let mut stop_on_error = false;
    let mut script_timeout_ms: u64 = 0;
    let mut report_json: Option<PathBuf> = None;
    let mut report_junit: Option<PathBuf> = None;

    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (key, inline) = split_option(arg);
        if !key.starts_with("--") {
            return Err(lang.m(
                format!("无法识别的参数「{arg}」"),
                format!("Unrecognized argument \"{arg}\""),
            ));
        }
        match key.as_str() {
            "--data-dir" => {
                let value = take_value(args, &mut index, &key, inline, lang)?;
                data_dir = Some(non_empty(&key, value, lang)?);
            }
            "--collection" => {
                collection = Some(take_value(args, &mut index, &key, inline, lang)?);
            }
            "--environment" => {
                environment = Some(take_value(args, &mut index, &key, inline, lang)?);
            }
            "--iterations" => {
                let raw = take_value(args, &mut index, &key, inline, lang)?;
                iterations = Some(parse_clamped(&key, &raw, 1, 10_000, lang)? as usize);
            }
            "--data" => {
                let value = take_value(args, &mut index, &key, inline, lang)?;
                data_file = Some(non_empty(&key, value, lang)?);
            }
            "--delay-ms" => {
                let raw = take_value(args, &mut index, &key, inline, lang)?;
                delay_ms = parse_clamped(&key, &raw, 0, 60_000, lang)? as u64;
            }
            "--retries" => {
                let raw = take_value(args, &mut index, &key, inline, lang)?;
                retries = parse_clamped(&key, &raw, 0, 10, lang)? as u32;
            }
            "--stop-on-error" => {
                if inline.is_some() {
                    return Err(lang.m(
                        "选项 --stop-on-error 是开关，不接受参数值",
                        "Option --stop-on-error is a flag and does not take a value",
                    ));
                }
                stop_on_error = true;
            }
            "--script-timeout-ms" => {
                let raw = take_value(args, &mut index, &key, inline, lang)?;
                script_timeout_ms = parse_clamped(&key, &raw, 50, 600_000, lang)? as u64;
            }
            "--report-json" => {
                let value = take_value(args, &mut index, &key, inline, lang)?;
                report_json = Some(non_empty(&key, value, lang)?);
            }
            "--report-junit" => {
                let value = take_value(args, &mut index, &key, inline, lang)?;
                report_junit = Some(non_empty(&key, value, lang)?);
            }
            other => {
                return Err(lang.m(
                    format!("未知选项「{other}」（run 命令）"),
                    format!("Unknown option \"{other}\" (command: run)"),
                ))
            }
        }
        index += 1;
    }

    let collection = match collection {
        Some(value) if !value.trim().is_empty() => value,
        Some(_) => {
            return Err(lang.m(
                "选项 --collection 的值不能为空",
                "Option --collection value cannot be empty",
            ))
        }
        None => {
            return Err(lang.m(
                "run 命令缺少必填选项 --collection",
                "The run command requires --collection",
            ))
        }
    };
    if let Some(value) = &environment
        && value.trim().is_empty()
    {
        return Err(lang.m(
            "选项 --environment 的值不能为空",
            "Option --environment value cannot be empty",
        ));
    }

    Ok(Command::Run(run::RunOptions {
        data_dir,
        collection,
        environment,
        iterations,
        data_file,
        delay_ms,
        retries,
        stop_on_error,
        report_json,
        report_junit,
        script_timeout_ms,
        lang,
    }))
}

fn parse_list(args: &[String], lang: CliLang) -> Result<Command, String> {
    let mut data_dir: Option<PathBuf> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (key, inline) = split_option(arg);
        if !key.starts_with("--") {
            return Err(lang.m(
                format!("无法识别的参数「{arg}」"),
                format!("Unrecognized argument \"{arg}\""),
            ));
        }
        match key.as_str() {
            "--data-dir" => {
                let value = take_value(args, &mut index, &key, inline, lang)?;
                data_dir = Some(non_empty(&key, value, lang)?);
            }
            other => {
                return Err(lang.m(
                    format!("未知选项「{other}」（list 命令）"),
                    format!("Unknown option \"{other}\" (command: list)"),
                ))
            }
        }
        index += 1;
    }
    Ok(Command::List { data_dir, lang })
}

fn list_command(data_dir: Option<PathBuf>, lang: CliLang) -> Result<(), String> {
    let dir = data_dir.unwrap_or_else(apilogue_storage::default_data_dir);
    let state = apilogue_storage::load_state(&dir).ok_or_else(|| {
        let path = apilogue_storage::state_path(&dir);
        lang.m(
            format!("无法读取状态文件：{}（文件不存在或已损坏）", path.display()),
            format!(
                "Unable to read state file: {} (missing or corrupted)",
                path.display()
            ),
        )
    })?;

    println!(
        "{}",
        lang.m(
            format!("数据目录：{}", dir.display()),
            format!("Data directory: {}", dir.display())
        )
    );
    println!();
    println!(
        "{}",
        lang.m(
            format!("集合（{}）：", state.collections.len()),
            format!("Collections ({}):", state.collections.len())
        )
    );
    if state.collections.is_empty() {
        println!("  {}", lang.m("（无）", "(none)"));
    }
    for collection in &state.collections {
        println!(
            "  {}  [{}]  {}",
            collection.name,
            collection.id,
            lang.m(
                format!("{} 个请求", collection.requests.len()),
                format!("{} request(s)", collection.requests.len())
            )
        );
        for request in &collection.requests {
            let method = request.method.trim().to_ascii_uppercase();
            let method = if method.is_empty() {
                "GET".to_string()
            } else {
                method
            };
            println!("    {method:<6} {}", request.name);
        }
    }
    println!();
    println!(
        "{}",
        lang.m(
            format!("环境（{}）：", state.environments.len()),
            format!("Environments ({}):", state.environments.len())
        )
    );
    if state.environments.is_empty() {
        println!("  {}", lang.m("（无）", "(none)"));
    }
    for environment in &state.environments {
        let active = if !environment.id.is_empty() && environment.id == state.active_environment
        {
            lang.m("  （当前）", "  (active)")
        } else {
            String::new()
        };
        println!("  {}  [{}]{active}", environment.name, environment.id);
    }
    Ok(())
}
