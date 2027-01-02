//! apilogue-cli：Apilogue 本地命令行集合运行器（AUTO-01 / AUTO-02）。
//!
//! 直接读取本地数据目录中的 `state.json`（集合 / 环境 / 全局变量），
//! 按桌面端 Runner 的语义顺序执行集合请求，支持数据文件迭代、失败重试、
//! 请求间隔、JSON 报告与 JUnit 报告。

mod report;
mod run;

use std::path::PathBuf;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

enum Command {
    Help,
    Version,
    Run(run::RunOptions),
    List { data_dir: Option<PathBuf> },
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_command(&args) {
        Ok(Command::Help) => {
            println!("{}", help_text());
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("apilogue-cli {VERSION}");
            ExitCode::SUCCESS
        }
        Ok(Command::List { data_dir }) => match list_command(data_dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("错误：{message}");
                ExitCode::from(2)
            }
        },
        Ok(Command::Run(options)) => match run::run_command(options) {
            Ok(code) => ExitCode::from(code),
            Err(message) => {
                eprintln!("错误：{message}");
                ExitCode::from(2)
            }
        },
        Err(message) => {
            eprintln!("错误：{message}\n\n运行 `apilogue-cli --help` 查看用法。");
            ExitCode::from(2)
        }
    }
}

fn help_text() -> String {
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

fn parse_command(args: &[String]) -> Result<Command, String> {
    let Some(first) = args.first() else {
        return Err("缺少命令（可用命令：run、list、--help、--version）".to_string());
    };
    match first.as_str() {
        "--help" | "-h" | "help" => Ok(Command::Help),
        "--version" | "-V" => Ok(Command::Version),
        "run" => parse_run(&args[1..]),
        "list" => parse_list(&args[1..]),
        other => Err(format!(
            "未知命令「{other}」（可用命令：run、list、--help、--version）"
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
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value);
    }
    let Some(next) = args.get(*index + 1) else {
        return Err(format!("选项 {key} 缺少参数值"));
    };
    if next.starts_with("--") {
        return Err(format!("选项 {key} 缺少参数值"));
    }
    *index += 1;
    Ok(next.clone())
}

fn non_empty(key: &str, value: String) -> Result<PathBuf, String> {
    if value.trim().is_empty() {
        return Err(format!("选项 {key} 的值不能为空"));
    }
    Ok(PathBuf::from(value))
}

fn parse_clamped(key: &str, raw: &str, min: i64, max: i64) -> Result<i64, String> {
    let trimmed = raw.trim();
    let value: i64 = trimmed
        .parse()
        .map_err(|_| format!("选项 {key} 的值「{raw}」不是有效整数"))?;
    Ok(value.clamp(min, max))
}

fn parse_run(args: &[String]) -> Result<Command, String> {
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
            return Err(format!("无法识别的参数「{arg}」"));
        }
        match key.as_str() {
            "--data-dir" => {
                let value = take_value(args, &mut index, &key, inline)?;
                data_dir = Some(non_empty(&key, value)?);
            }
            "--collection" => {
                collection = Some(take_value(args, &mut index, &key, inline)?);
            }
            "--environment" => {
                environment = Some(take_value(args, &mut index, &key, inline)?);
            }
            "--iterations" => {
                let raw = take_value(args, &mut index, &key, inline)?;
                iterations = Some(parse_clamped(&key, &raw, 1, 10_000)? as usize);
            }
            "--data" => {
                let value = take_value(args, &mut index, &key, inline)?;
                data_file = Some(non_empty(&key, value)?);
            }
            "--delay-ms" => {
                let raw = take_value(args, &mut index, &key, inline)?;
                delay_ms = parse_clamped(&key, &raw, 0, 60_000)? as u64;
            }
            "--retries" => {
                let raw = take_value(args, &mut index, &key, inline)?;
                retries = parse_clamped(&key, &raw, 0, 10)? as u32;
            }
            "--stop-on-error" => {
                if inline.is_some() {
                    return Err("选项 --stop-on-error 是开关，不接受参数值".to_string());
                }
                stop_on_error = true;
            }
            "--script-timeout-ms" => {
                let raw = take_value(args, &mut index, &key, inline)?;
                script_timeout_ms = parse_clamped(&key, &raw, 50, 600_000)? as u64;
            }
            "--report-json" => {
                let value = take_value(args, &mut index, &key, inline)?;
                report_json = Some(non_empty(&key, value)?);
            }
            "--report-junit" => {
                let value = take_value(args, &mut index, &key, inline)?;
                report_junit = Some(non_empty(&key, value)?);
            }
            other => return Err(format!("未知选项「{other}」（run 命令）")),
        }
        index += 1;
    }

    let collection = match collection {
        Some(value) if !value.trim().is_empty() => value,
        Some(_) => return Err("选项 --collection 的值不能为空".to_string()),
        None => return Err("run 命令缺少必填选项 --collection".to_string()),
    };
    if let Some(value) = &environment
        && value.trim().is_empty()
    {
        return Err("选项 --environment 的值不能为空".to_string());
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
    }))
}

fn parse_list(args: &[String]) -> Result<Command, String> {
    let mut data_dir: Option<PathBuf> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "-h" || arg == "--help" {
            return Ok(Command::Help);
        }
        let (key, inline) = split_option(arg);
        if !key.starts_with("--") {
            return Err(format!("无法识别的参数「{arg}」"));
        }
        match key.as_str() {
            "--data-dir" => {
                let value = take_value(args, &mut index, &key, inline)?;
                data_dir = Some(non_empty(&key, value)?);
            }
            other => return Err(format!("未知选项「{other}」（list 命令）")),
        }
        index += 1;
    }
    Ok(Command::List { data_dir })
}

fn list_command(data_dir: Option<PathBuf>) -> Result<(), String> {
    let dir = data_dir.unwrap_or_else(apilogue_storage::default_data_dir);
    let state = apilogue_storage::load_state(&dir).ok_or_else(|| {
        format!(
            "无法读取状态文件：{}（文件不存在或已损坏）",
            apilogue_storage::state_path(&dir).display()
        )
    })?;

    println!("数据目录：{}", dir.display());
    println!();
    println!("集合（{}）：", state.collections.len());
    if state.collections.is_empty() {
        println!("  （无）");
    }
    for collection in &state.collections {
        println!(
            "  {}  [{}]  {} 个请求",
            collection.name,
            collection.id,
            collection.requests.len()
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
    println!("环境（{}）：", state.environments.len());
    if state.environments.is_empty() {
        println!("  （无）");
    }
    for environment in &state.environments {
        let active = if !environment.id.is_empty() && environment.id == state.active_environment
        {
            "  （当前）"
        } else {
            ""
        };
        println!("  {}  [{}]{active}", environment.name, environment.id);
    }
    Ok(())
}
