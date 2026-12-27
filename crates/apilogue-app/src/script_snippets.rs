//! Built-in one-click script snippets for the Pre-request / Tests editors
//! (SCR-11). Snippets only use the `pm.*` APIs supported by `prelude.js`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptSnippetTarget {
    PreRequest,
    Tests,
}

impl ScriptSnippetTarget {
    pub fn label(self) -> &'static str {
        match self {
            ScriptSnippetTarget::PreRequest => "Pre-request",
            ScriptSnippetTarget::Tests => "Tests",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptSnippet {
    pub id: &'static str,
    pub title: &'static str,
    pub target: ScriptSnippetTarget,
    pub code: &'static str,
}

/// Append `snippet` to existing script text, separated by blank lines so
/// repeated insertions stay readable.
pub fn merge_script_snippet(existing: &str, snippet: &str) -> String {
    if existing.trim().is_empty() {
        return snippet.to_string();
    }
    let trimmed = existing.trim_end();
    format!("{trimmed}\n\n{snippet}")
}

pub const SCRIPT_SNIPPETS: &[ScriptSnippet] = &[
    ScriptSnippet {
        id: "pre-set-environment",
        title: "设置环境变量",
        target: ScriptSnippetTarget::PreRequest,
        code: "pm.environment.set(\"variable_key\", \"variable_value\");",
    },
    ScriptSnippet {
        id: "pre-get-environment",
        title: "读取环境变量",
        target: ScriptSnippetTarget::PreRequest,
        code: "const value = pm.environment.get(\"variable_key\");\nconsole.log(value);",
    },
    ScriptSnippet {
        id: "pre-set-collection",
        title: "设置集合变量",
        target: ScriptSnippetTarget::PreRequest,
        code: "pm.collectionVariables.set(\"variable_key\", \"variable_value\");",
    },
    ScriptSnippet {
        id: "pre-request-json",
        title: "读取请求体 JSON",
        target: ScriptSnippetTarget::PreRequest,
        code: "const payload = JSON.parse(pm.request.body);\nconsole.log(payload);",
    },
    ScriptSnippet {
        id: "pre-send-request",
        title: "发送辅助请求",
        target: ScriptSnippetTarget::PreRequest,
        code: "pm.sendRequest(\"https://example.com/api\", (err, res) => {\n    if (err) {\n        console.error(err);\n        return;\n    }\n    console.log(res.code, res.json());\n});",
    },
    ScriptSnippet {
        id: "test-status-code",
        title: "断言状态码 200",
        target: ScriptSnippetTarget::Tests,
        code: "pm.test(\"Status code is 200\", function () {\n    pm.response.to.have.status(200);\n});",
    },
    ScriptSnippet {
        id: "test-json-field",
        title: "断言 JSON 字段",
        target: ScriptSnippetTarget::Tests,
        code: "pm.test(\"JSON field matches\", function () {\n    const data = pm.response.json();\n    pm.expect(data.id).to.eql(\"value\");\n});",
    },
    ScriptSnippet {
        id: "test-header",
        title: "断言响应头存在",
        target: ScriptSnippetTarget::Tests,
        code: "pm.test(\"Content-Type is present\", function () {\n    pm.response.to.have.header(\"Content-Type\");\n});",
    },
    ScriptSnippet {
        id: "test-response-time",
        title: "断言响应耗时",
        target: ScriptSnippetTarget::Tests,
        code: "pm.test(\"Response time is less than 200ms\", function () {\n    pm.expect(pm.response.responseTime).to.be.below(200);\n});",
    },
    ScriptSnippet {
        id: "test-save-field",
        title: "保存响应字段到变量",
        target: ScriptSnippetTarget::Tests,
        code: "pm.environment.set(\"user_id\", pm.response.json().id);",
    },
    ScriptSnippet {
        id: "test-cookie",
        title: "断言响应 Cookie",
        target: ScriptSnippetTarget::Tests,
        code: "pm.test(\"Cookie is set\", function () {\n    pm.expect(pm.cookies.has(\"session_id\")).to.be.true;\n});",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn script_snippets_are_unique_and_merge_cleanly() {
        let mut ids = BTreeSet::new();
        for snippet in SCRIPT_SNIPPETS {
            assert!(ids.insert(snippet.id), "duplicate snippet id {}", snippet.id);
            assert!(!snippet.title.is_empty());
            assert!(snippet.code.contains("pm."), "snippet {} should use pm APIs", snippet.id);
        }
        assert!(SCRIPT_SNIPPETS
            .iter()
            .filter(|snippet| snippet.target == ScriptSnippetTarget::PreRequest)
            .count()
            >= 4);
        let tests: Vec<&str> = SCRIPT_SNIPPETS
            .iter()
            .filter(|snippet| snippet.target == ScriptSnippetTarget::Tests)
            .map(|snippet| snippet.id)
            .collect();
        assert!(tests.contains(&"test-status-code"));
        assert!(tests.contains(&"test-json-field"));
        assert!(tests.contains(&"test-save-field"));

        assert_eq!(merge_script_snippet("", "code()"), "code()");
        assert_eq!(merge_script_snippet("  \n", "code()"), "code()");
        assert_eq!(
            merge_script_snippet("const a = 1;\n", "second();"),
            "const a = 1;\n\nsecond();"
        );
        assert_eq!(
            merge_script_snippet("const a = 1;", "second();"),
            "const a = 1;\n\nsecond();"
        );
        assert_eq!(ScriptSnippetTarget::PreRequest.label(), "Pre-request");
        assert_eq!(ScriptSnippetTarget::Tests.label(), "Tests");
    }
}
