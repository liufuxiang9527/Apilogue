//! `{{variable}}` template resolution (ENV-04 / ENV-12).
//!
//! Undefined variables are kept verbatim and reported once so the UI can warn
//! before sending the request.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateResult {
    pub text: String,
    /// Names of undefined variables, in first-appearance order (duplicates removed).
    pub missing: Vec<String>,
}

pub fn resolve_template(input: &str, vars: &BTreeMap<String, String>) -> TemplateResult {
    if !input.contains("{{") {
        return TemplateResult {
            text: input.to_string(),
            missing: Vec::new(),
        };
    }

    let mut text = String::with_capacity(input.len() + 16);
    let mut missing: Vec<String> = Vec::new();
    let mut rest = input;

    while let Some(start) = rest.find("{{") {
        text.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            // Unclosed placeholder: keep the remainder untouched.
            text.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let raw = &after_open[..end];
        let name = raw.trim();
        if name.is_empty() {
            text.push_str("{{");
            text.push_str(raw);
            text.push_str("}}");
        } else if let Some(value) = vars.get(name) {
            text.push_str(value);
        } else {
            text.push_str("{{");
            text.push_str(raw);
            text.push_str("}}");
            if !missing.iter().any(|m| m == name) {
                missing.push(name.to_string());
            }
        }
        rest = &after_open[end + 2..];
    }
    text.push_str(rest);

    TemplateResult { text, missing }
}
