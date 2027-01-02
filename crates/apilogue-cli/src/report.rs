//! 运行结果模型与报告生成（JSON / JUnit XML）。

use crate::lang::CliLang;

/// 单条断言（`pm.test` / `pm.test.skip`）结果。
#[derive(Clone, Debug)]
pub struct AssertionResult {
    pub name: String,
    pub passed: bool,
    pub skipped: bool,
    pub error: Option<String>,
}

/// 一次请求尝试（含最终重试）的结果。
#[derive(Clone, Debug)]
pub struct RequestResult {
    pub iteration: usize,
    pub attempt: u32,
    pub request: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub elapsed_ms: u64,
    pub error: Option<String>,
    pub assertions: Vec<AssertionResult>,
    /// True when Pre-request script called `pm.execution.skipRequest()`.
    pub skipped: bool,
}

impl RequestResult {
    /// 通过判定：无错误且所有断言通过（跳过的断言不计入失败）。
    pub fn passed(&self) -> bool {
        self.error.is_none()
            && self
                .assertions
                .iter()
                .all(|a| a.passed || a.skipped)
    }

    /// 第一条失败原因，用于进度行与 JUnit `message` 属性。
    pub fn failure_reason(&self, lang: CliLang) -> String {
        if let Some(error) = &self.error {
            let first = first_line(error);
            if !first.is_empty() {
                return first;
            }
        }
        let failed: Vec<String> = self
            .assertions
            .iter()
            .filter(|a| !a.passed && !a.skipped)
            .map(|a| match &a.error {
                Some(err) if !first_line(err).is_empty() => lang.m(
                    format!("{}：{}", a.name, first_line(err)),
                    format!("{}: {}", a.name, first_line(err)),
                ),
                _ => a.name.clone(),
            })
            .collect();
        if !failed.is_empty() {
            return lang.m(
                format!("断言失败：{}", failed.join("；")),
                format!("Assertion failed: {}", failed.join("; ")),
            );
        }
        lang.m("请求未通过", "Request failed")
    }
}

/// 完整失败文本，用于 JUnit `<failure>` 内容。
fn failure_details(result: &RequestResult, lang: CliLang) -> String {
    let mut lines: Vec<String> = Vec::new();
    if let Some(error) = &result.error {
        let error = error.trim();
        if !error.is_empty() {
            lines.push(lang.m(format!("错误：{error}"), format!("Error: {error}")));
        }
    }
    for assertion in result
        .assertions
        .iter()
        .filter(|a| !a.passed && !a.skipped)
    {
        match &assertion.error {
            Some(error) if !error.trim().is_empty() => {
                lines.push(lang.m(
                    format!("断言失败「{}」：{}", assertion.name, error.trim()),
                    format!("Assertion failed \"{}\": {}", assertion.name, error.trim()),
                ));
            }
            _ => lines.push(lang.m(
                format!("断言失败「{}」", assertion.name),
                format!("Assertion failed \"{}\"", assertion.name),
            )),
        }
    }
    if lines.is_empty() {
        lines.push(lang.m("请求未通过", "Request failed"));
    }
    lines.join("\n")
}

/// 汇总统计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunSummary {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub assertions_total: usize,
    pub assertions_passed: usize,
    pub avg_elapsed_ms: u64,
}

pub fn summarize(results: &[RequestResult]) -> RunSummary {
    let total = results.len();
    let passed = results.iter().filter(|r| r.passed()).count();
    let assertions_total: usize = results.iter().map(|r| r.assertions.len()).sum();
    let assertions_passed: usize = results
        .iter()
        .map(|r| {
            r.assertions
                .iter()
                .filter(|a| a.passed && !a.skipped)
                .count()
        })
        .sum();
    let avg_elapsed_ms = if total == 0 {
        0
    } else {
        results.iter().map(|r| r.elapsed_ms).sum::<u64>() / total as u64
    };
    RunSummary {
        total,
        passed,
        failed: total - passed,
        assertions_total,
        assertions_passed,
        avg_elapsed_ms,
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or(text).trim().to_string()
}

/// 构造 JSON 报告值（`results` 按执行顺序）。
pub fn build_json_report(
    collection: &str,
    environment: &str,
    iterations: usize,
    results: &[RequestResult],
) -> serde_json::Value {
    let summary = summarize(results);
    let result_values: Vec<serde_json::Value> = results
        .iter()
        .map(|r| {
            let assertions: Vec<serde_json::Value> = r
                .assertions
                .iter()
                .map(|a| {
                    serde_json::json!({
                        "name": a.name,
                        "passed": a.passed,
                        "skipped": a.skipped,
                        "error": a.error,
                    })
                })
                .collect();
            serde_json::json!({
                "iteration": r.iteration,
                "attempt": r.attempt,
                "request": r.request,
                "method": r.method,
                "url": r.url,
                "status": r.status,
                "ok": r.passed(),
                "skipped": r.skipped,
                "elapsed_ms": r.elapsed_ms,
                "error": r.error,
                "assertions": assertions,
            })
        })
        .collect();
    serde_json::json!({
        "app": "apilogue-cli",
        "version": env!("CARGO_PKG_VERSION"),
        "collection": collection,
        "environment": environment,
        "iterations": iterations,
        "summary": {
            "total": summary.total,
            "passed": summary.passed,
            "failed": summary.failed,
            "assertions_total": summary.assertions_total,
            "assertions_passed": summary.assertions_passed,
            "avg_elapsed_ms": summary.avg_elapsed_ms,
        },
        "results": result_values,
    })
}

/// 秒数文本，保留三位小数（`elapsed_ms / 1000.0`）。
pub fn format_seconds(elapsed_ms: u64) -> String {
    format!("{:.3}", elapsed_ms as f64 / 1000.0)
}

/// XML 转义：`& < > " '` 转义为实体，控制字符替换为空格（保留换行与制表符）。
pub fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' | '\t' => out.push(ch),
            '\r' => {}
            c if (c as u32) < 0x20 || c == '\u{7f}' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// 构造 JUnit XML 报告。
pub fn build_junit_report(
    collection: &str,
    environment: &str,
    results: &[RequestResult],
    lang: CliLang,
) -> String {
    let summary = summarize(results);
    let total_time = format_seconds(results.iter().map(|r| r.elapsed_ms).sum());
    let suite_name = xml_escape(&format!("{collection} · {environment}"));
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<testsuites name=\"Apilogue CLI Runner\" tests=\"{}\" failures=\"{}\" time=\"{total_time}\">\n",
        summary.total, summary.failed
    ));
    out.push_str(&format!(
        "  <testsuite name=\"{suite_name}\" tests=\"{}\" failures=\"{}\" time=\"{total_time}\">\n",
        summary.total, summary.failed
    ));
    for result in results {
        let classname = xml_escape(&format!("{collection}.{}", result.request));
        let name = xml_escape(&lang.m(
            format!("{} [迭代 {}]", result.request, result.iteration),
            format!("{} [iteration {}]", result.request, result.iteration),
        ));
        let time = format_seconds(result.elapsed_ms);
        if result.skipped {
            out.push_str(&format!(
                "    <testcase classname=\"{classname}\" name=\"{name}\" time=\"{time}\">\n      <skipped/>\n    </testcase>\n"
            ));
        } else if result.passed() {
            out.push_str(&format!(
                "    <testcase classname=\"{classname}\" name=\"{name}\" time=\"{time}\"/>\n"
            ));
        } else {
            out.push_str(&format!(
                "    <testcase classname=\"{classname}\" name=\"{name}\" time=\"{time}\">\n"
            ));
            out.push_str(&format!(
                "      <failure message=\"{}\">{}</failure>\n",
                xml_escape(&result.failure_reason(lang)),
                xml_escape(&failure_details(result, lang))
            ));
            out.push_str("    </testcase>\n");
        }
    }
    out.push_str("  </testsuite>\n");
    out.push_str("</testsuites>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::{
        build_json_report, build_junit_report, format_seconds, summarize, xml_escape,
        AssertionResult, RequestResult,
    };
    use crate::lang::CliLang;

    fn sample_results() -> Vec<RequestResult> {
        vec![
            RequestResult {
                iteration: 1,
                attempt: 1,
                request: "获取用户".into(),
                method: "GET".into(),
                url: "http://127.0.0.1/a".into(),
                status: Some(200),
                elapsed_ms: 12,
                error: None,
                assertions: vec![AssertionResult {
                    name: "Status code is 200".into(),
                    passed: true,
                    skipped: false,
                    error: None,
                }],
                skipped: false,
            },
            RequestResult {
                iteration: 2,
                attempt: 1,
                request: "创建<用户> & \"检查\"".into(),
                method: "POST".into(),
                url: "http://127.0.0.1/b".into(),
                status: Some(500),
                elapsed_ms: 20,
                error: None,
                assertions: vec![
                    AssertionResult {
                        name: "Status code is 200".into(),
                        passed: false,
                        skipped: false,
                        error: Some("expected 200 but got 500".into()),
                    },
                    AssertionResult {
                        name: "跳过项".into(),
                        passed: true,
                        skipped: true,
                        error: None,
                    },
                ],
                skipped: false,
            },
        ]
    }

    #[test]
    fn summary_and_json_report_match_contract() {
        let results = sample_results();
        let summary = summarize(&results);
        assert_eq!(summary.total, 2);
        assert_eq!(summary.passed, 1);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.assertions_total, 3);
        assert_eq!(summary.assertions_passed, 1);
        assert_eq!(summary.avg_elapsed_ms, 16);

        let report = build_json_report("集合", "环境", 2, &results);
        assert_eq!(report["app"], "apilogue-cli");
        assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(report["collection"], "集合");
        assert_eq!(report["environment"], "环境");
        assert_eq!(report["iterations"], 2);
        assert_eq!(report["summary"]["total"], 2);
        assert_eq!(report["summary"]["failed"], 1);
        assert_eq!(report["summary"]["assertions_total"], 3);
        assert_eq!(report["summary"]["assertions_passed"], 1);
        assert_eq!(report["results"][0]["ok"], true);
        assert_eq!(report["results"][0]["status"], 200);
        assert_eq!(report["results"][0]["error"], serde_json::Value::Null);
        assert_eq!(
            report["results"][0]["assertions"][0]["name"],
            "Status code is 200"
        );
        assert_eq!(report["results"][1]["ok"], false);
        assert_eq!(report["results"][1]["status"], 500);
        assert_eq!(report["results"][1]["assertions"][1]["skipped"], true);
        assert_eq!(
            report["results"][1]["assertions"][0]["error"],
            "expected 200 but got 500"
        );
    }

    #[test]
    fn junit_report_escapes_and_marks_failures() {
        assert_eq!(
            xml_escape("a & b < c > d \"e\" 'f'\u{0001}"),
            "a &amp; b &lt; c &gt; d &quot;e&quot; &apos;f&apos; "
        );
        assert_eq!(format_seconds(12), "0.012");
        assert_eq!(format_seconds(1500), "1.500");

        let xml = build_junit_report("集合", "环境", &sample_results(), CliLang::ZhCn);
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
        assert!(xml.contains(
            "<testsuites name=\"Apilogue CLI Runner\" tests=\"2\" failures=\"1\" time=\"0.032\">"
        ));
        assert!(xml.contains("<testsuite name=\"集合 · 环境\" tests=\"2\" failures=\"1\" time=\"0.032\">"));
        assert!(xml.contains(
            "    <testcase classname=\"集合.获取用户\" name=\"获取用户 [迭代 1]\" time=\"0.012\"/>"
        ));
        assert!(xml.contains("创建&lt;用户&gt; &amp; &quot;检查&quot; [迭代 2]"));
        assert!(xml.contains("<failure message=\"断言失败：Status code is 200：expected 200 but got 500\">"));
        assert!(xml.contains("断言失败「Status code is 200」：expected 200 but got 500"));
        assert!(xml.contains("</testsuite>"));
    }
}
