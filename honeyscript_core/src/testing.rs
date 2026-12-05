//! Built-in declarative test runner (`<test name="..."> ... </test>` + `honey test`).
//!
//! Runs each `<test>` block in a fresh, isolated `HoneyRuntime` instance and verifies
//! state mutations, event triggers (`:click`, `:submit`, `:enter`), timers (`tick:`),
//! DOM text output, element visibility, and form validation.

use crate::ast::HtmlNode;
use crate::parser::parse_honey_document;
use crate::security::SandboxPolicy;
use crate::value::HoneyValue;
use crate::vm::HoneyRuntime;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct TestCaseResult {
    pub name: String,
    pub passed: bool,
    pub message: Option<String>,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct TestSuiteReport {
    pub file: String,
    pub results: Vec<TestCaseResult>,
}

impl TestSuiteReport {
    pub fn passed_count(&self) -> usize {
        self.results.iter().filter(|r| r.passed).count()
    }
    pub fn failed_count(&self) -> usize {
        self.results.iter().filter(|r| !r.passed).count()
    }
}

/// Runs all `<test name="...">` blocks defined in a `.hny` / `.htmp` source string.
pub fn run_tests_in_source(src: &str, base_dir: Option<&Path>, label: &str) -> Result<TestSuiteReport, String> {
    run_blocks_in_source(src, base_dir, label, "test")
}

/// Runs all `<eval name="...">` AI/ML & graphics benchmark blocks defined in a `.hny` / `.htmp` source string.
pub fn run_evals_in_source(src: &str, base_dir: Option<&Path>, label: &str) -> Result<TestSuiteReport, String> {
    run_blocks_in_source(src, base_dir, label, "eval")
}

fn run_blocks_in_source(
    src: &str,
    base_dir: Option<&Path>,
    label: &str,
    tag_name: &str,
) -> Result<TestSuiteReport, String> {
    let doc = parse_honey_document(src).map_err(|e| e.to_string())?;
    let mut test_nodes = Vec::new();
    collect_named_nodes(&doc.roots, tag_name, &mut test_nodes);

    let mut results = Vec::new();
    for (idx, tn) in test_nodes.iter().enumerate() {
        let name = tn
            .attrs
            .get("name")
            .cloned()
            .unwrap_or_else(|| format!("{} #{}", tag_name, idx + 1));
        let start = Instant::now();

        let mut rt = HoneyRuntime::new();
        rt.sandbox = SandboxPolicy::ProjectConfined { allow_env: false };
        rt.base_dir = base_dir.map(|p| p.to_path_buf());
        rt.load_document(&doc);

        let res = exec_test_body(&mut rt, &tn.text, tn.line);
        let elapsed_ms = start.elapsed().as_millis();
        match res {
            Ok(()) => results.push(TestCaseResult {
                name,
                passed: true,
                message: None,
                elapsed_ms,
            }),
            Err(msg) => results.push(TestCaseResult {
                name,
                passed: false,
                message: Some(msg),
                elapsed_ms,
            }),
        }
    }

    Ok(TestSuiteReport {
        file: label.to_string(),
        results,
    })
}

/// Runs all `<test>` blocks in a file from disk.
pub fn run_tests_in_file(path: &Path) -> Result<TestSuiteReport, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    run_tests_in_source(&src, path.parent(), &path.display().to_string())
}

/// Runs all `<eval>` blocks in a file from disk.
pub fn run_evals_in_file(path: &Path) -> Result<TestSuiteReport, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    run_evals_in_source(&src, path.parent(), &path.display().to_string())
}

fn collect_named_nodes(nodes: &[HtmlNode], target_tag: &str, out: &mut Vec<HtmlNode>) {
    for n in nodes {
        if n.tag.eq_ignore_ascii_case(target_tag) {
            out.push(n.clone());
        } else {
            collect_named_nodes(&n.children, target_tag, out);
        }
    }
}

fn exec_test_body(rt: &mut HoneyRuntime, raw_body: &str, base_line: usize) -> Result<(), String> {
    for (offset, raw_line) in raw_body.lines().enumerate() {
        let line_no = base_line + offset;
        let line = strip_line_comment(raw_line).trim().trim_end_matches(';').trim();
        if line.is_empty() {
            continue;
        }
        let (cmd, rest) = line.split_once(':').ok_or_else(|| {
            format!("Line {}: invalid test directive '{}' (expected `cmd: ...;`).", line_no, line)
        })?;
        let cmd_l = cmd.trim().to_ascii_lowercase();
        let arg = rest.trim();

        match cmd_l.as_str() {
            "set" => {
                let (lhs, rhs) = arg.split_once('=').ok_or_else(|| {
                    format!("Line {}: `set:` expects `$var = value;`.", line_no)
                })?;
                let var = lhs.trim().trim_start_matches('$');
                let val = rt.eval_expr_str(rhs.trim())?;
                rt.set_var_checked(var, val)?;
                rt.refresh_reactive_dom();
            }
            "trigger" => {
                let (sel, ev) = arg.rsplit_once(':').ok_or_else(|| {
                    format!("Line {}: `trigger:` expects `#selector:event;`.", line_no)
                })?;
                rt.trigger_event(sel.trim(), ev.trim());
                rt.refresh_reactive_dom();
            }
            "tick" => {
                let secs = parse_duration_secs(arg).ok_or_else(|| {
                    format!("Line {}: invalid `tick:` duration '{}'.", line_no, arg)
                })?;
                rt.tick(secs);
                rt.refresh_reactive_dom();
            }
            "call" => {
                let (fname, fargs) = parse_call_invocation(arg, rt)?;
                rt.call_fn_public(&fname, fargs)?;
                rt.refresh_reactive_dom();
            }
            "assert" => {
                let v = rt.eval_expr_str(arg)?;
                if !v.is_truthy() {
                    return Err(format!(
                        "Line {}: assertion failed (`{}` evaluated to `{}`).",
                        line_no,
                        arg,
                        v.to_display_string()
                    ));
                }
            }
            "assert-text" => {
                let (sel, expected_raw) = arg.split_once("==").ok_or_else(|| {
                    format!("Line {}: `assert-text:` expects `#sel == \"expected\";`.", line_no)
                })?;
                let expected = rt.eval_expr_str(expected_raw.trim())?.to_display_string();
                let uids = rt.dom.query(sel.trim(), None);
                let actual = uids
                    .first()
                    .and_then(|u| rt.dom.get(*u))
                    .map(|n| n.text.clone())
                    .ok_or_else(|| format!("Line {}: element '{}' not found.", line_no, sel.trim()))?;
                if actual != expected {
                    return Err(format!(
                        "Line {}: assert-text `{}` failed: expected {:?}, got {:?}.",
                        line_no,
                        sel.trim(),
                        expected,
                        actual
                    ));
                }
            }
            "assert-contains" => {
                let (sel, needle_raw) = split_selector_and_expr(arg).ok_or_else(|| {
                    format!("Line {}: `assert-contains:` expects `#sel \"substring\";`.", line_no)
                })?;
                let needle = rt.eval_expr_str(needle_raw)?.to_display_string();
                let uids = rt.dom.query(sel, None);
                let actual = uids
                    .first()
                    .and_then(|u| rt.dom.get(*u))
                    .map(|n| n.text.clone())
                    .ok_or_else(|| format!("Line {}: element '{}' not found.", line_no, sel))?;
                if !actual.contains(&needle) {
                    return Err(format!(
                        "Line {}: assert-contains `{}` failed: {:?} does not contain {:?}.",
                        line_no, sel, actual, needle
                    ));
                }
            }
            "assert-valid" => {
                let sel = unquote(arg);
                if let Err(err_msg) = rt.validate_form_selector(sel) {
                    return Err(format!(
                        "Line {}: assert-valid `{}` failed: {}",
                        line_no, sel, err_msg
                    ));
                }
            }
            "assert-invalid" => {
                let sel = unquote(arg);
                if rt.validate_form_selector(sel).is_ok() {
                    return Err(format!(
                        "Line {}: assert-invalid `{}` failed: form was unexpectedly valid.",
                        line_no, sel
                    ));
                }
            }
            "assert-visible" => {
                let sel = unquote(arg);
                let uids = rt.dom.query(sel, None);
                let visible = uids
                    .first()
                    .and_then(|u| rt.dom.get(*u))
                    .map(|n| n.visible)
                    .unwrap_or(false);
                if !visible {
                    return Err(format!(
                        "Line {}: assert-visible `{}` failed (element hidden or missing).",
                        line_no, sel
                    ));
                }
            }
            "assert-hidden" => {
                let sel = unquote(arg);
                let uids = rt.dom.query(sel, None);
                let visible = uids
                    .first()
                    .and_then(|u| rt.dom.get(*u))
                    .map(|n| n.visible)
                    .unwrap_or(false);
                if visible {
                    return Err(format!(
                        "Line {}: assert-hidden `{}` failed (element is visible).",
                        line_no, sel
                    ));
                }
            }
            "assert-close" => {
                let parts: Vec<&str> = arg.split_whitespace().collect();
                if parts.len() < 3 {
                    return Err(format!(
                        "Line {}: `assert-close:` expects `<expr> <expected> <epsilon>;`.",
                        line_no
                    ));
                }
                let actual = rt.eval_expr_str(parts[0])?.as_f64();
                let expected = rt.eval_expr_str(parts[1])?.as_f64();
                let eps = rt.eval_expr_str(parts[2])?.as_f64().abs();
                if (actual - expected).abs() > eps {
                    return Err(format!(
                        "Line {}: assert-close failed: {} vs {} (diff {} > eps {}).",
                        line_no,
                        actual,
                        expected,
                        (actual - expected).abs(),
                        eps
                    ));
                }
            }
            "assert-gt" => {
                let (lhs, rhs) = split_selector_and_expr(arg).ok_or_else(|| {
                    format!("Line {}: `assert-gt:` expects `<expr> <min>;`.", line_no)
                })?;
                let a = rt.eval_expr_str(lhs)?.as_f64();
                let b = rt.eval_expr_str(rhs)?.as_f64();
                if !(a > b) {
                    return Err(format!(
                        "Line {}: assert-gt failed: {} is not > {}.",
                        line_no, a, b
                    ));
                }
            }
            "assert-lt" => {
                let (lhs, rhs) = split_selector_and_expr(arg).ok_or_else(|| {
                    format!("Line {}: `assert-lt:` expects `<expr> <max>;`.", line_no)
                })?;
                let a = rt.eval_expr_str(lhs)?.as_f64();
                let b = rt.eval_expr_str(rhs)?.as_f64();
                if !(a < b) {
                    return Err(format!(
                        "Line {}: assert-lt failed: {} is not < {}.",
                        line_no, a, b
                    ));
                }
            }
            other => {
                return Err(format!("Line {}: unknown test command '{}'.", line_no, other));
            }
        }
    }
    Ok(())
}

fn strip_line_comment(line: &str) -> &str {
    let mut in_q: Option<char> = None;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i] as char;
        if let Some(q) = in_q {
            if b == '\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_q = None;
            }
        } else if b == '"' || b == '\'' {
            in_q = Some(b);
        } else if b == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn parse_duration_secs(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if let Some(ms) = t.strip_suffix("ms") {
        ms.trim().parse::<f64>().ok().map(|v| v / 1000.0)
    } else if let Some(s) = t.strip_suffix('s') {
        s.trim().parse::<f64>().ok()
    } else {
        t.parse::<f64>().ok()
    }
}

fn unquote(s: &str) -> &str {
    let t = s.trim();
    if (t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')) {
        &t[1..t.len() - 1]
    } else {
        t
    }
}

fn split_selector_and_expr(arg: &str) -> Option<(&str, &str)> {
    let t = arg.trim();
    let sp = t.find(char::is_whitespace)?;
    Some((t[..sp].trim(), t[sp..].trim()))
}

fn parse_call_invocation(raw: &str, rt: &mut HoneyRuntime) -> Result<(String, Vec<HoneyValue>), String> {
    let t = raw.trim();
    if let Some(open) = t.find('(') {
        let close = t.rfind(')').unwrap_or(t.len());
        let name = t[..open].trim().to_string();
        let inner = t[open + 1..close].trim();
        let mut args = Vec::new();
        if !inner.is_empty() {
            for part in inner.split(',') {
                args.push(rt.eval_expr_str(part.trim())?);
            }
        }
        Ok((name, args))
    } else {
        Ok((t.to_string(), Vec::new()))
    }
}
