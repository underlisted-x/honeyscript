use crate::ast::{Expr, HtmlNode, Stmt};
use crate::codegen_web::{escape_attr, escape_html};
use crate::dom::{DomNode, HoneyDom, NodeId};
use crate::parser::parse_honey_document;
use crate::security::{
    is_dangerous_html_tag, is_safe_url, is_valid_html_ident, resolve_confined_path, SandboxPolicy,
    MAX_INCLUDE_DEPTH,
};
use crate::vm::HoneyRuntime;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Compiles a `.hny` / `.htmp` document into a **Gmail, Apple Mail, and Outlook-compatible HTML Email**:
/// - Resolves all `<link rel="include">` partials, `<define>` custom tags, `<each>` loops, `if="..."`, and `$var` values at build time.
/// - Inlines every CSS rule directly onto `style="..."` attributes (no external stylesheets required).
/// - Wraps layout cleanly in email-safe `<table>` markup with **zero `<script>` tags**.
pub fn compile_to_email_html(src: &str, base_dir: Option<&Path>) -> Result<String, String> {
    let doc = parse_honey_document(src).map_err(|e| e.to_string())?;
    let rt = HoneyRuntime::from_source_with_policy(src, base_dir, SandboxPolicy::Sandboxed)
        .map_err(|e| e.to_string())?;

    // Collect static CSS selector rules from `<style>` and linked stylesheets
    let mut rules: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut visited = BTreeSet::new();
    extract_css_rules(&doc.style_blocks, &mut rules);
    extract_nested_css_rules(&doc.roots, base_dir, &mut visited, &mut rules);

    let title = rt
        .dom
        .nodes
        .iter()
        .find(|n| !n.removed && n.tag.eq_ignore_ascii_case("title"))
        .map(|n| n.text.clone())
        .unwrap_or_else(|| "HoneyScript Email".to_string());

    // Extract body background color if specified in CSS
    let mut body_bg = "#f4f5f7".to_string();
    let mut body_fg = "#111827".to_string();
    let mut body_font = "Arial, Helvetica, sans-serif".to_string();
    for (sel, props) in &rules {
        if sel.eq_ignore_ascii_case("body") {
            if let Some(bg) = props.get("background").or_else(|| props.get("background-color")) {
                body_bg = bg.clone();
            }
            if let Some(fg) = props.get("color") {
                body_fg = fg.clone();
            }
            if let Some(ff) = props.get("font-family") {
                body_font = ff.clone();
            }
        }
    }

    let mut inner_rows = String::new();
    if let Some(body_node) = rt
        .dom
        .nodes
        .iter()
        .find(|n| !n.removed && n.tag.eq_ignore_ascii_case("body"))
    {
        for &cid in &body_node.children {
            render_email_node(&rt.dom, cid, &rules, 4, &mut inner_rows);
        }
    } else {
        for &r in &rt.dom.roots {
            render_email_node(&rt.dom, r, &rules, 4, &mut inner_rows);
        }
    }

    let mut out = String::new();
    out.push_str("<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">\n");
    out.push_str("<html xmlns=\"http://www.w3.org/1999/xhtml\">\n<head>\n");
    out.push_str("  <meta http-equiv=\"Content-Type\" content=\"text/html; charset=UTF-8\" />\n");
    out.push_str("  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(&title)));
    out.push_str("</head>\n");
    out.push_str(&format!(
        "<body style=\"margin:0; padding:0; background-color:{}; color:{}; font-family:{};\">\n",
        escape_attr(&body_bg),
        escape_attr(&body_fg),
        escape_attr(&body_font)
    ));
    out.push_str(&format!(
        "  <table role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" width=\"100%\" style=\"background-color:{};\">\n",
        escape_attr(&body_bg)
    ));
    out.push_str("    <tr>\n      <td align=\"center\" style=\"padding:24px 12px;\">\n");
    out.push_str("        <table role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" width=\"600\" style=\"max-width:600px; width:100%; border-collapse:collapse;\">\n");
    out.push_str(&inner_rows);
    out.push_str("        </table>\n      </td>\n    </tr>\n  </table>\n</body>\n</html>\n");
    Ok(out)
}

fn extract_css_rules(stmts: &[Stmt], out: &mut Vec<(String, BTreeMap<String, String>)>) {
    for st in stmts {
        if let Stmt::SelectorBlock { selector, body, .. } = st {
            let mut map = BTreeMap::new();
            for s in body {
                if let Stmt::Property { name, value, .. } = s {
                    let v = match value {
                        Expr::Literal(hv) => hv.to_display_string(),
                        Expr::RawTokens(t) | Expr::SelectorRef(t) | Expr::Var(t) => t.clone(),
                        _ => continue,
                    };
                    map.insert(name.clone(), v);
                }
            }
            if !map.is_empty() {
                for part in selector.split(',') {
                    let p = part.trim();
                    if !p.is_empty() {
                        out.push((p.to_string(), map.clone()));
                    }
                }
            }
        }
    }
}

fn extract_nested_css_rules(
    nodes: &[HtmlNode],
    base_dir: Option<&Path>,
    visited: &mut BTreeSet<PathBuf>,
    out: &mut Vec<(String, BTreeMap<String, String>)>,
) {
    if visited.len() >= MAX_INCLUDE_DEPTH {
        return;
    }
    for n in nodes {
        if n.tag.eq_ignore_ascii_case("style") {
            extract_css_rules(&n.inline_stmts, out);
        } else if n.tag.eq_ignore_ascii_case("link") {
            if let (Some(rel), Some(href)) = (n.attrs.get("rel"), n.attrs.get("href")) {
                if let Some(dir) = base_dir {
                    if let Ok(path) = resolve_confined_path(dir, href) {
                        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                        if !visited.insert(canon) {
                            continue;
                        }
                        if rel.eq_ignore_ascii_case("stylesheet") {
                            if let Ok(css) = std::fs::read_to_string(&path) {
                                if let Ok(stmts) = crate::parser::parse_style_block(&css, 1) {
                                    extract_css_rules(&stmts, out);
                                }
                            }
                        } else if matches!(
                            rel.to_ascii_lowercase().as_str(),
                            "honey" | "include" | "html+" | "htmp"
                        ) {
                            if let Ok(sub_src) = std::fs::read_to_string(&path) {
                                if let Ok(sub_doc) = parse_honey_document(&sub_src) {
                                    extract_css_rules(&sub_doc.style_blocks, out);
                                    extract_nested_css_rules(
                                        &sub_doc.roots,
                                        path.parent(),
                                        visited,
                                        out,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        extract_nested_css_rules(&n.children, base_dir, visited, out);
    }
}

fn compute_inline_styles(
    node: &DomNode,
    rules: &[(String, BTreeMap<String, String>)],
) -> BTreeMap<String, String> {
    let mut merged = BTreeMap::new();
    for (sel, props) in rules {
        let matched = if let Some(id) = sel.strip_prefix('#') {
            node.id.as_deref() == Some(id)
        } else if let Some(cls) = sel.strip_prefix('.') {
            node.has_class(cls)
        } else {
            node.tag.eq_ignore_ascii_case(sel)
        };
        if matched {
            for (k, v) in props {
                merged.insert(k.clone(), v.clone());
            }
        }
    }
    for (k, v) in &node.styles {
        merged.insert(k.clone(), v.to_display_string());
    }
    merged
}

fn render_email_node(
    dom: &HoneyDom,
    uid: NodeId,
    rules: &[(String, BTreeMap<String, String>)],
    depth: usize,
    out: &mut String,
) {
    let Some(n) = dom.get(uid) else { return };
    if !n.visible {
        return;
    }
    let tl = n.tag.to_ascii_lowercase();
    if is_dangerous_html_tag(&tl)
        || matches!(
            tl.as_str(),
            "head" | "title" | "meta" | "link" | "style" | "rules" | "function" | "fn" | "define"
                | "route" | "fetch" | "var" | "const" | "array" | "object" | "input" | "template"
                | "file" | "db" | "test" | "eval" | "tensor" | "model" | "agent" | "tool"
                | "shader" | "socket" | "thread" | "unsafe" | "struct" | "arena"
                | "buffer" | "channel" | "extern" | "asm" | "__php__"
        )
    {
        return;
    }
    if tl == "html" || tl == "body" || tl == "each" {
        for &cid in &n.children {
            render_email_node(dom, cid, rules, depth, out);
        }
        return;
    }

    let pad = "  ".repeat(depth);
    let styles = compute_inline_styles(n, rules);
    let style_str: String = styles
        .iter()
        .map(|(k, v)| format!("{}:{};", k, v))
        .collect::<Vec<_>>()
        .join(" ");

    // Top-level email sections become table rows (`<tr><td>...</td></tr>`) for bulletproof Outlook/Gmail rendering
    if depth == 4 {
        out.push_str(&format!(
            "{}<tr>\n{}  <td style=\"padding:8px 16px; {}\">\n",
            pad,
            pad,
            escape_attr(&style_str)
        ));
        render_email_inner(dom, n, rules, &style_str, depth + 2, out);
        out.push_str(&format!("{}  </td>\n{}</tr>\n", pad, pad));
    } else {
        render_email_inner(dom, n, rules, &style_str, depth, out);
    }
}

fn render_email_inner(
    dom: &HoneyDom,
    n: &DomNode,
    rules: &[(String, BTreeMap<String, String>)],
    style_str: &str,
    depth: usize,
    out: &mut String,
) {
    let pad = "  ".repeat(depth);
    let tl = n.tag.to_ascii_lowercase();
    let tag = match tl.as_str() {
        "button" => "a", // Email-safe CTA button link!
        "section" | "header" | "footer" | "main" | "article" | "nav" => "div",
        t if t.contains('-') || t == "ui" || !is_valid_html_ident(&n.tag) => "div",
        _ => n.tag.as_str(),
    };

    out.push_str(&format!("{}<{}", pad, tag));
    if tag == "a" {
        let raw_href = n.attrs.get("href").map(|s| s.as_str()).unwrap_or("#");
        let safe_href = if is_safe_url(raw_href) { raw_href } else { "#" };
        out.push_str(&format!(" href=\"{}\"", escape_attr(safe_href)));
    }
    if tag == "img" {
        if let Some(src) = n.attrs.get("src") {
            if is_safe_url(src) {
                out.push_str(&format!(" src=\"{}\"", escape_attr(src)));
            }
        }
        if let Some(alt) = n.attrs.get("alt") {
            out.push_str(&format!(" alt=\"{}\"", escape_attr(alt)));
        }
    }
    if !style_str.is_empty() {
        out.push_str(&format!(" style=\"{}\"", escape_attr(style_str)));
    }
    if matches!(tag, "img" | "br" | "hr") {
        out.push_str(" />\n");
        return;
    }
    out.push('>');
    if !n.text.is_empty() {
        out.push_str(&escape_html(&n.text));
    }
    if !n.children.is_empty() {
        out.push('\n');
        for &cid in &n.children {
            render_email_node(dom, cid, rules, depth + 1, out);
        }
        out.push_str(&pad);
    }
    out.push_str(&format!("</{}>\n", tag));
}
