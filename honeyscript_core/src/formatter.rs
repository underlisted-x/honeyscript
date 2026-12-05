//! Canonical auto-formatter for HoneyScript / HTML+ (`.hny` and `.htmp`) files (`honey fmt`).
//!
//! Guarantees clean 2-space indentation across HTML+ tags, `<style>` CSS+ blocks,
//! `<function>`/`<fn>` bodies, and `<test>` blocks, canonical `<!DOCTYPE html+>`,
//! trimmed trailing whitespace, and idempotent LF output.

const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr", "var", "const", "array", "object", "slot", "fetch", "route", "file", "db",
    "struct", "arena", "buffer", "channel", "socket", "extern", "thumbstick", "road", "checkpoint",
    "model", "camera", "light", "tensor", "agent", "tool", "physics", "mesh",
];

/// Formats a `.hny` / `.htmp` source file canonically and idempotently.
pub fn format_honey_source(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n").replace('\r', "\n");
    let mut out_lines: Vec<String> = Vec::new();
    let mut html_indent: usize = 0;
    let mut brace_indent: usize = 0;
    let mut in_code_block = false;
    let mut blank_run = 0usize;

    for raw_line in normalized.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !out_lines.is_empty() {
                out_lines.push(String::new());
            }
            continue;
        }
        blank_run = 0;

        // Canonicalize doctype
        if trimmed.eq_ignore_ascii_case("<!DOCTYPE honey>")
            || trimmed.eq_ignore_ascii_case("<!DOCTYPE html+>")
        {
            out_lines.push("<!DOCTYPE html+>".to_string());
            continue;
        }

        let lower = trimmed.to_ascii_lowercase();

        // Closing code-block tags (`</style>`, `</rules>`, `</function>`, `</fn>`, `</test>`, `</eval>`, `</shader>`)
        if in_code_block
            && (lower.starts_with("</style>")
                || lower.starts_with("</rules>")
                || lower.starts_with("</function>")
                || lower.starts_with("</fn>")
                || lower.starts_with("</test>")
                || lower.starts_with("</eval>")
                || lower.starts_with("</shader>"))
        {
            in_code_block = false;
            brace_indent = 0;
            html_indent = html_indent.saturating_sub(1);
            out_lines.push(format!("{}{}", "  ".repeat(html_indent), trimmed));
            continue;
        }

        if in_code_block {
            let leading_closes = trimmed.chars().take_while(|&c| c == '}').count();
            let line_brace_indent = brace_indent.saturating_sub(leading_closes);
            let total_indent = html_indent + line_brace_indent;
            out_lines.push(format!("{}{}", "  ".repeat(total_indent), trimmed));

            let (opens, closes) = count_braces_outside_strings(trimmed);
            brace_indent = brace_indent
                .saturating_add(opens)
                .saturating_sub(closes);
            continue;
        }

        // Closing HTML tag on this line
        if trimmed.starts_with("</") {
            html_indent = html_indent.saturating_sub(1);
            out_lines.push(format!("{}{}", "  ".repeat(html_indent), trimmed));
            continue;
        }

        // Opening code-block tag (`<style>`, `<function ...>`, `<fn ...>`, `<test ...>`)
        if let Some(tag) = extract_open_tag_name(trimmed) {
            let is_single_line = trimmed.ends_with("/>")
                || lower.contains(&format!("</{}>", tag));
            out_lines.push(format!("{}{}", "  ".repeat(html_indent), trimmed));
            if !is_single_line {
                if matches!(tag.as_str(), "style" | "rules" | "function" | "fn" | "test" | "eval" | "shader") {
                    html_indent += 1;
                    brace_indent = 0;
                    in_code_block = true;
                } else if !VOID_TAGS.contains(&tag.as_str()) {
                    html_indent += 1;
                }
            }
            continue;
        }

        // Plain text or comment line
        out_lines.push(format!("{}{}", "  ".repeat(html_indent), trimmed));
    }

    while out_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        out_lines.pop();
    }
    let mut res = out_lines.join("\n");
    res.push('\n');
    res
}

fn extract_open_tag_name(line: &str) -> Option<String> {
    if !line.starts_with('<') || line.starts_with("</") || line.starts_with("<!") {
        return None;
    }
    let rest = &line[1..];
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if name.is_empty() {
        None
    } else {
        Some(name.to_ascii_lowercase())
    }
}

fn count_braces_outside_strings(line: &str) -> (usize, usize) {
    let mut opens = 0usize;
    let mut closes = 0usize;
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = in_quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            break;
        }
        if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
        } else if ch == '{' {
            opens += 1;
        } else if ch == '}' {
            closes += 1;
        }
        i += 1;
    }
    (opens, closes)
}
