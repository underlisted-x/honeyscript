use crate::ast::{
    ArrayMutOp, AssignOp, BinOp, ChannelOpKind, Expr, ExternDecl, HoneyDocument, HoneyLink,
    HtmlNode, RouteDecl, Stmt, StructDecl, UnaryOp,
};
use crate::value::HoneyValue;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct ParseError {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Line {}, Col {}: {}", self.line, self.col, self.message)
    }
}

/// Parses a complete `.hny`, `.htmp`, or `.honey` document (HTML + CSS logic + `<function>`/`<fn>` + `<link>`).
pub fn parse_honey_document(src: &str) -> Result<HoneyDocument, ParseError> {
    if src.len() > crate::security::MAX_SOURCE_BYTES {
        return Err(ParseError {
            line: 1,
            col: 1,
            message: format!(
                "Document exceeds maximum allowed size ({} bytes).",
                crate::security::MAX_SOURCE_BYTES
            ),
        });
    }
    let clean = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut p = HtmlParser::new(clean);
    p.parse_document()
}

/// Parses an HTML fragment (used by DOM `add: <actor id="..." />;`).
pub fn parse_html_fragment(src: &str) -> Result<Vec<HtmlNode>, ParseError> {
    let doc = parse_honey_document(src)?;
    Ok(doc.roots)
}

/// Parses a standalone HoneyCSS statement block (used by `<style>`, `<function>`, `<fn>`, and inline `style="..."`).
pub fn parse_style_block(src: &str, base_line: usize) -> Result<Vec<Stmt>, ParseError> {
    if src.len() > crate::security::MAX_SOURCE_BYTES {
        return Err(ParseError {
            line: base_line,
            col: 1,
            message: "Style block exceeds maximum allowed size.".into(),
        });
    }
    let clean = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut sp = StyleParser::new(clean, base_line);
    sp.parse_stmt_list(false)
}

// =========================================================================
// HTML / .HNY DOCUMENT PARSER
// =========================================================================
const HTML_VOID_TAGS: &[&str] = &[
    "meta", "link", "input", "br", "hr", "img", "source", "area", "base", "col", "embed", "param",
    "track", "wbr", "slot",
];

/// HTSL declaration tags that may omit `/>` when written without children by beginners.
const HTSL_OPTIONAL_VOID_TAGS: &[&str] = &[
    "var", "const", "array", "object", "fetch", "route", "struct", "arena", "buffer", "channel",
    "extern", "file", "db", "socket", "stream", "supervisor", "import", "import-wasm", "type",
    "schema", "model", "tool", "agent", "tensor",
];

/// HTML tags whose inner content is pure CSS / reactive rules logic (not child HTML tags).
fn is_css_body_tag(tag: &str) -> bool {
    tag.eq_ignore_ascii_case("style")
        || tag.eq_ignore_ascii_case("rules")
        || tag.eq_ignore_ascii_case("function")
        || tag.eq_ignore_ascii_case("fn")
}

/// HTML tags whose inner content is raw text (not child HTML tags).
fn is_raw_text_tag(tag: &str) -> bool {
    tag.eq_ignore_ascii_case("asm")
        || tag.eq_ignore_ascii_case("test")
        || tag.eq_ignore_ascii_case("eval")
        || tag.eq_ignore_ascii_case("shader")
        || tag.eq_ignore_ascii_case("compute")
        || tag.eq_ignore_ascii_case("script")
}

struct HtmlParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
    depth: usize,
}

impl<'a> HtmlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
            depth: 0,
        }
    }

    fn advance_char(&mut self) {
        if let Some(ch) = self.src[self.pos..].chars().next() {
            for _ in 0..ch.len_utf8() {
                self.advance();
            }
        } else {
            self.advance();
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        self.bytes[self.pos..].starts_with(s.as_bytes())
    }

    fn starts_with_ignore_ascii_case(&self, s: &str) -> bool {
        let sb = s.as_bytes();
        self.bytes.len().saturating_sub(self.pos) >= sb.len()
            && self.bytes[self.pos..self.pos + sb.len()].eq_ignore_ascii_case(sb)
    }

    fn advance(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(b)
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if self.starts_with("<!--") {
                for _ in 0..4 {
                    self.advance();
                }
                while !self.eof() && !self.starts_with("-->") {
                    self.advance();
                }
                if self.starts_with("-->") {
                    for _ in 0..3 {
                        self.advance();
                    }
                }
            } else if self.starts_with_ignore_ascii_case("<!doctype") {
                while !self.eof() && self.peek() != Some(b'>') {
                    self.advance();
                }
                self.advance();
            } else if self.starts_with("//") {
                while !self.eof() && self.peek() != Some(b'\n') {
                    self.advance();
                }
            } else {
                break;
            }
        }
    }

    fn parse_document(&mut self) -> Result<HoneyDocument, ParseError> {
        let mut imports = Vec::new();
        let mut roots = Vec::new();
        let mut style_blocks = Vec::new();

        loop {
            self.skip_ws_and_comments();
            if self.eof() {
                break;
            }
            if self.starts_with("@import") {
                let imp = self.parse_import()?;
                imports.push(imp);
                continue;
            }
            if self.starts_with_ignore_ascii_case("<style")
                && matches!(
                    self.bytes.get(self.pos + 6),
                    Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')
                )
            {
                let stmts = self.parse_style_tag()?;
                style_blocks.extend(stmts);
                continue;
            }
            if self.peek() == Some(b'<') {
                if self.starts_with("</") {
                    // Stray closing tag at root: consume gracefully
                    while !self.eof() && self.peek() != Some(b'>') {
                        self.advance();
                    }
                    self.advance();
                    continue;
                }
                let node = self.parse_element()?;
                if node.tag.eq_ignore_ascii_case("style") || node.tag.eq_ignore_ascii_case("rules")
                {
                    style_blocks.extend(node.inline_stmts);
                } else {
                    roots.push(node);
                }
            } else {
                // Allow top-level HoneyCSS directly (for pure `.hny` / `.honey` scripts!)
                let start_line = self.line;
                let rest_start = self.pos;
                while !self.eof() && self.peek() != Some(b'<') {
                    self.advance();
                }
                let raw = self.src[rest_start..self.pos].trim();
                if !raw.is_empty() {
                    let stmts = parse_style_block(raw, start_line)?;
                    style_blocks.extend(stmts);
                }
            }
        }

        let mut links = Vec::new();
        let mut routes = Vec::new();
        let mut structs = Vec::new();
        let mut externs = Vec::new();
        for r in &roots {
            collect_doc_decls(r, &mut links, &mut routes, &mut structs, &mut externs);
        }

        Ok(HoneyDocument {
            imports,
            links,
            routes,
            structs,
            externs,
            roots,
            style_blocks,
        })
    }

    fn parse_import(&mut self) -> Result<String, ParseError> {
        for _ in 0.."@import".len() {
            self.advance();
        }
        self.skip_ws_and_comments();
        let q = self.peek().unwrap_or(b'"');
        let out = if q == b'"' || q == b'\'' {
            self.advance();
            let start = self.pos;
            while let Some(b) = self.peek() {
                if b == q {
                    break;
                }
                self.advance();
            }
            let s = self.src[start..self.pos].to_string();
            if self.peek() == Some(q) {
                self.advance();
            }
            s
        } else {
            let start = self.pos;
            while let Some(b) = self.peek() {
                if b == b';' || b == b'\n' {
                    break;
                }
                self.advance();
            }
            self.src[start..self.pos].to_string()
        };
        self.skip_ws_and_comments();
        if self.peek() == Some(b';') {
            self.advance();
        }
        Ok(out.trim().to_string())
    }

    fn parse_style_tag(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let start_line = self.line;
        while !self.eof() && self.peek() != Some(b'>') {
            self.advance();
        }
        self.advance(); // '>'
        let body_start = self.pos;
        let body_line = self.line;
        while !self.eof() && !self.starts_with_ignore_ascii_case("</style>") {
            self.advance();
        }
        let css = &self.src[body_start..self.pos];
        if self.starts_with_ignore_ascii_case("</style>") {
            for _ in 0..8 {
                self.advance();
            }
        } else {
            return Err(ParseError {
                line: start_line,
                col: 1,
                message: "Unclosed <style> tag — add </style> at the end of your style block.".into(),
            });
        }
        parse_style_block(css, body_line)
    }

    fn parse_ident(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' {
                self.advance();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn has_closing_tag_ahead(&self, tag: &str) -> bool {
        // Zero-allocation ASCII-case-insensitive scan (prevents O(N^2) allocations on large docs!)
        let close = format!("</{}>", tag.to_ascii_lowercase());
        let open = format!("<{}", tag.to_ascii_lowercase());
        let cb = close.as_bytes();
        let ob = open.as_bytes();
        let hay = &self.bytes[self.pos..];
        let limit = hay.len().min(32 * 1024);
        let mut i = 0;
        while i < limit {
            if hay[i] == b'<' {
                if i + cb.len() <= hay.len() && hay[i..i + cb.len()].eq_ignore_ascii_case(cb) {
                    return true;
                }
                if i + ob.len() <= hay.len()
                    && hay[i..i + ob.len()].eq_ignore_ascii_case(ob)
                    && matches!(
                        hay.get(i + ob.len()),
                        Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'>') | Some(b'/')
                    )
                {
                    return false;
                }
            }
            i += 1;
        }
        false
    }

    fn parse_element(&mut self) -> Result<HtmlNode, ParseError> {
        if self.depth >= crate::security::MAX_PARSE_DEPTH {
            return Err(ParseError {
                line: self.line,
                col: self.col,
                message: format!(
                    "HTML nesting exceeds maximum allowed depth ({}).",
                    crate::security::MAX_PARSE_DEPTH
                ),
            });
        }
        self.depth += 1;
        let res = self.parse_element_inner();
        self.depth -= 1;
        res
    }

    fn parse_element_inner(&mut self) -> Result<HtmlNode, ParseError> {
        let start_line = self.line;
        // Native PHP processing instruction passthrough (`<?php ... ?>` and `<?= ... ?>`)
        if self.starts_with_ignore_ascii_case("<?php") || self.starts_with("<?=") {
            let start = self.pos;
            self.advance(); // '<'
            self.advance(); // '?'
            while !self.eof() && !self.starts_with("?>") {
                self.advance();
            }
            if self.starts_with("?>") {
                self.advance();
                self.advance();
            }
            return Ok(HtmlNode {
                tag: "__php__".to_string(),
                attrs: BTreeMap::new(),
                attr_order: Vec::new(),
                inline_stmts: Vec::new(),
                text: self.src[start..self.pos].to_string(),
                children: Vec::new(),
                line: start_line,
            });
        }
        self.advance(); // '<'
        let tag = self.parse_ident();
        if tag.is_empty() {
            return Err(ParseError {
                line: start_line,
                col: self.col,
                message: "Expected an HTML tag name right after '<' (like <div>, <var>, or <function>).".into(),
            });
        }

        let mut attrs = BTreeMap::new();
        let mut attr_order = Vec::new();
        let mut inline_stmts = Vec::new();
        let mut self_closing = false;

        loop {
            self.skip_ws_and_comments();
            if self.eof() {
                return Err(ParseError {
                    line: start_line,
                    col: self.col,
                    message: format!("Tag <{}> was never closed with '>' or '/>'.", tag),
                });
            }
            if self.starts_with("/>") {
                self.advance();
                self.advance();
                self_closing = true;
                break;
            }
            if self.peek() == Some(b'>') {
                self.advance();
                break;
            }
            let attr_name = self.parse_ident();
            if attr_name.is_empty() {
                self.advance_char();
                continue;
            }
            self.skip_ws_and_comments();
            let mut val = String::from("true");
            let val_line = self.line;
            if self.peek() == Some(b'=') {
                self.advance();
                self.skip_ws_and_comments();
                if let Some(q @ (b'"' | b'\'')) = self.peek() {
                    self.advance();
                    let vstart = self.pos;
                    while let Some(b) = self.peek() {
                        if b == b'\\' && self.pos + 1 < self.bytes.len() {
                            self.advance();
                            self.advance();
                            continue;
                        }
                        if b == q {
                            break;
                        }
                        self.advance();
                    }
                    val = self.src[vstart..self.pos].to_string();
                    if self.peek() == Some(q) {
                        self.advance();
                    }
                } else {
                    let vstart = self.pos;
                    while let Some(b) = self.peek() {
                        if b.is_ascii_whitespace() || b == b'>' || b == b'/' {
                            break;
                        }
                        self.advance();
                    }
                    val = self.src[vstart..self.pos].to_string();
                }
            }
            if attr_name.eq_ignore_ascii_case("style") {
                let stmts = parse_style_block(&val, val_line)?;
                inline_stmts.extend(stmts);
            }
            if !attrs.contains_key(&attr_name) {
                attr_order.push(attr_name.clone());
            }
            attrs.insert(attr_name, val);
        }

        let tag_lower = tag.to_ascii_lowercase();
        if !self_closing {
            if HTML_VOID_TAGS.contains(&tag_lower.as_str()) {
                self_closing = true;
            } else if HTSL_OPTIONAL_VOID_TAGS.contains(&tag_lower.as_str())
                && !self.has_closing_tag_ahead(&tag_lower)
            {
                self_closing = true;
            }
        }

        let mut text = String::new();
        let mut children = Vec::new();

        if !self_closing && (is_css_body_tag(&tag) || is_raw_text_tag(&tag)) {
            let close_pat = format!("</{}>", tag_lower);
            let body_start = self.pos;
            let body_line = self.line;
            while !self.eof() && !self.starts_with_ignore_ascii_case(&close_pat) {
                self.advance();
            }
            let raw_body = &self.src[body_start..self.pos];
            if self.starts_with_ignore_ascii_case(&close_pat) {
                for _ in 0..close_pat.len() {
                    self.advance();
                }
            } else {
                return Err(ParseError {
                    line: start_line,
                    col: 1,
                    message: format!("Tag <{}> is missing its closing </{}> tag.", tag, tag),
                });
            }
            text = raw_body.trim().to_string();
            if is_css_body_tag(&tag) {
                let stmts = parse_style_block(raw_body, body_line)?;
                inline_stmts.extend(stmts);
            }
            return Ok(HtmlNode {
                tag,
                attrs,
                attr_order,
                inline_stmts,
                text,
                children,
                line: start_line,
            });
        }

        if !self_closing {
            loop {
                if self.eof() {
                    return Err(ParseError {
                        line: start_line,
                        col: 1,
                        message: format!(
                            "Tag <{}> is missing its closing </{}> tag (or end it with '/>').",
                            tag, tag
                        ),
                    });
                }
                if self.starts_with("<!--") {
                    self.skip_ws_and_comments();
                    continue;
                }
                if self.starts_with("</") {
                    self.advance();
                    self.advance();
                    let close_tag = self.parse_ident();
                    while !self.eof() && self.peek() != Some(b'>') {
                        self.advance();
                    }
                    self.advance();
                    if !close_tag.eq_ignore_ascii_case(&tag) {
                        return Err(ParseError {
                            line: self.line,
                            col: self.col,
                            message: format!(
                                "Expected closing tag </{}>, but found </{}>.",
                                tag, close_tag
                            ),
                        });
                    }
                    break;
                }
                if self.peek() == Some(b'<') {
                    let child = self.parse_element()?;
                    children.push(child);
                } else {
                    let tstart = self.pos;
                    while !self.eof() && self.peek() != Some(b'<') {
                        self.advance();
                    }
                    let chunk = &self.src[tstart..self.pos];
                    if !chunk.trim().is_empty() {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(chunk.trim());
                    }
                }
            }
        }

        Ok(HtmlNode {
            tag,
            attrs,
            attr_order,
            inline_stmts,
            text,
            children,
            line: start_line,
        })
    }
}

fn collect_doc_decls(
    node: &HtmlNode,
    links: &mut Vec<HoneyLink>,
    routes: &mut Vec<RouteDecl>,
    structs: &mut Vec<StructDecl>,
    externs: &mut Vec<ExternDecl>,
) {
    match node.tag.to_ascii_lowercase().as_str() {
        "link" => {
            if let (Some(rel), Some(href)) = (node.attrs.get("rel"), node.attrs.get("href")) {
                links.push(HoneyLink {
                    rel: rel.to_ascii_lowercase(),
                    href: href.clone(),
                    integrity: node.attrs.get("integrity").cloned(),
                    line: node.line,
                });
            }
        }
        "route" => {
            if let Some(path) = node.attrs.get("path") {
                routes.push(RouteDecl {
                    path: path.clone(),
                    href: node.attrs.get("href").cloned(),
                    id: node.attrs.get("id").cloned(),
                    guard: node.attrs.get("guard").cloned(),
                    line: node.line,
                });
            }
        }
        "struct" => {
            if let Some(name) = node.attrs.get("name") {
                let packed = node
                    .attrs
                    .get("packed")
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
                let generic = node.attrs.get("generic").cloned();
                let mut fields = Vec::new();
                for key in &node.attr_order {
                    if matches!(key.as_str(), "name" | "packed" | "generic" | "id" | "class") {
                        continue;
                    }
                    if let Some(ty) = node.attrs.get(key) {
                        fields.push((key.clone(), ty.clone()));
                    }
                }
                structs.push(StructDecl {
                    name: name.clone(),
                    fields,
                    packed,
                    generic,
                    line: node.line,
                });
            }
        }
        "extern" => {
            if let Some(fn_name) = node.attrs.get("fn").or_else(|| node.attrs.get("name")) {
                let returns = node.attrs.get("returns").cloned();
                let mut args = Vec::new();
                if let Some(raw_args) = node.attrs.get("args") {
                    for part in raw_args.split(',') {
                        let p = part.trim();
                        if p.is_empty() {
                            continue;
                        }
                        if let Some((an, at)) = p.split_once(':') {
                            args.push((
                                an.trim().trim_start_matches('$').to_string(),
                                at.trim().to_string(),
                            ));
                        } else {
                            args.push((p.trim_start_matches('$').to_string(), "i32".to_string()));
                        }
                    }
                }
                externs.push(ExternDecl {
                    fn_name: fn_name.clone(),
                    args,
                    returns,
                    line: node.line,
                });
            }
        }
        _ => {}
    }

    for ch in &node.children {
        collect_doc_decls(ch, links, routes, structs, externs);
    }
}

// =========================================================================
// HONEYCSS / REACTIVE LOGIC PARSER
// =========================================================================
const PSEUDO_EVENTS: &[&str] = &[
    "click", "hover", "input", "enter", "change", "submit", "load", "loading", "error", "interact",
    "connect", "disconnect", "message", "close", "drop", "keydown", "keyup", "request", "get",
    "post", "press", "release",
];

fn split_pseudo_event_selector(selector: &str) -> Option<(String, String)> {
    let trimmed = selector.trim();
    // Skip comma-separated multi-selectors unless single event
    if trimmed.contains(',') {
        return None;
    }
    let colon = trimmed.rfind(':')?;
    let base = trimmed[..colon].trim();
    let pseudo = trimmed[colon + 1..].trim().to_ascii_lowercase();
    if !base.is_empty() && PSEUDO_EVENTS.contains(&pseudo.as_str()) {
        Some((base.to_string(), pseudo))
    } else {
        None
    }
}

struct StyleParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    depth: usize,
}

impl<'a> StyleParser<'a> {
    fn new(src: &'a str, base_line: usize) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: base_line,
            depth: 0,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        self.bytes[self.pos..].starts_with(s.as_bytes())
    }

    fn advance(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    fn skip_ws(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if self.starts_with("/*") {
                self.advance();
                self.advance();
                while !self.eof() && !self.starts_with("*/") {
                    self.advance();
                }
                if self.starts_with("*/") {
                    self.advance();
                    self.advance();
                }
            } else if self.starts_with("//") {
                while !self.eof() && self.peek() != Some(b'\n') {
                    self.advance();
                }
            } else {
                break;
            }
        }
    }

    fn parse_stmt_list(&mut self, stop_at_brace: bool) -> Result<Vec<Stmt>, ParseError> {
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.eof() {
                break;
            }
            if stop_at_brace && self.peek() == Some(b'}') {
                self.advance();
                break;
            }
            if self.peek() == Some(b';') {
                self.advance();
                continue;
            }
            if let Some(stmt) = self.parse_stmt()? {
                out.push(stmt);
            }
        }
        Ok(out)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        if self.depth >= crate::security::MAX_PARSE_DEPTH {
            return Err(ParseError {
                line: self.line,
                col: 1,
                message: format!(
                    "CSS block nesting exceeds maximum allowed depth ({}).",
                    crate::security::MAX_PARSE_DEPTH
                ),
            });
        }
        self.skip_ws();
        if self.peek() != Some(b'{') {
            return Err(ParseError {
                line: self.line,
                col: 1,
                message: "Expected '{' to start a block.".into(),
            });
        }
        self.advance();
        self.depth += 1;
        let res = self.parse_stmt_list(true);
        self.depth -= 1;
        res
    }

    fn read_balanced_parens(&mut self) -> Result<String, ParseError> {
        self.skip_ws();
        if self.peek() != Some(b'(') {
            return Err(ParseError {
                line: self.line,
                col: 1,
                message: "Expected '(' here.".into(),
            });
        }
        self.advance();
        let start = self.pos;
        let mut depth = 1usize;
        let mut in_quote: Option<u8> = None;
        while let Some(b) = self.peek() {
            if let Some(q) = in_quote {
                self.advance();
                if b == b'\\' && self.peek().is_some() {
                    self.advance();
                    continue;
                }
                if b == q {
                    in_quote = None;
                }
                continue;
            }
            if b == b'"' || b == b'\'' {
                in_quote = Some(b);
                self.advance();
                continue;
            }
            if b == b'(' {
                depth += 1;
            } else if b == b')' {
                depth -= 1;
                if depth == 0 {
                    let s = self.src[start..self.pos].trim().to_string();
                    self.advance();
                    return Ok(s);
                }
            }
            self.advance();
        }
        Err(ParseError {
            line: self.line,
            col: 1,
            message: "Unclosed '(' — missing ')'.".into(),
        })
    }

    fn read_ident(&mut self) -> String {
        let start = self.pos;
        let is_var = self.peek() == Some(b'$');
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric()
                || b == b'-'
                || b == b'_'
                || b == b'$'
                || (is_var && b == b'.')
            {
                self.advance();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn read_until_stmt_end(&mut self) -> String {
        let start = self.pos;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = 0usize;
        let mut in_quote: Option<u8> = None;
        while let Some(b) = self.peek() {
            if let Some(q) = in_quote {
                self.advance();
                if b == b'\\' && self.peek().is_some() {
                    self.advance();
                    continue;
                }
                if b == q {
                    in_quote = None;
                }
                continue;
            }
            if b == b'"' || b == b'\'' {
                in_quote = Some(b);
                self.advance();
                continue;
            }
            match b {
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b'{' => brace += 1,
                b'}' => {
                    if paren == 0 && bracket == 0 && brace == 0 {
                        break;
                    }
                    brace = brace.saturating_sub(1);
                }
                b';' if paren == 0 && bracket == 0 && brace == 0 => {
                    let s = self.src[start..self.pos].trim().to_string();
                    self.advance();
                    return s;
                }
                _ => {}
            }
            self.advance();
        }
        self.src[start..self.pos].trim().to_string()
    }

    fn parse_stmt(&mut self) -> Result<Option<Stmt>, ParseError> {
        self.skip_ws();
        let line = self.line;
        let Some(b) = self.peek() else { return Ok(None) };

        // 1. At-rules: @state, @if, @switch, @for, @each, @while, @try, @fn, @on, @after, @every
        if b == b'@' {
            self.advance();
            let kw = self.read_ident().to_ascii_lowercase();
            match kw.as_str() {
                "state" => {
                    let body = self.parse_block()?;
                    let mut pairs = Vec::new();
                    for s in body {
                        match s {
                            Stmt::Property { name, value, .. } => pairs.push((name, value)),
                            Stmt::VarAssign { target, value, .. } => pairs.push((target, value)),
                            Stmt::Assign { name, value, .. } => pairs.push((name, value)),
                            _ => {}
                        }
                    }
                    return Ok(Some(Stmt::StateBlock(pairs)));
                }
                "if" => {
                    let cond_raw = self.read_balanced_parens()?;
                    let cond = parse_expr(&cond_raw)?;
                    let then_body = self.parse_block()?;
                    let mut branches = vec![(cond, then_body)];
                    let mut else_body = Vec::new();
                    loop {
                        self.skip_ws();
                        if self.starts_with("@else") {
                            for _ in 0..5 {
                                self.advance();
                            }
                            self.skip_ws();
                            if self.starts_with("if") || self.starts_with("@if") {
                                if self.starts_with("@if") {
                                    for _ in 0..3 {
                                        self.advance();
                                    }
                                } else {
                                    for _ in 0..2 {
                                        self.advance();
                                    }
                                }
                                let c2_raw = self.read_balanced_parens()?;
                                let c2 = parse_expr(&c2_raw)?;
                                let b2 = self.parse_block()?;
                                branches.push((c2, b2));
                            } else {
                                else_body = self.parse_block()?;
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    return Ok(Some(Stmt::If {
                        branches,
                        else_body,
                        line,
                    }));
                }
                "switch" => {
                    let expr_raw = self.read_balanced_parens()?;
                    let expr = parse_expr(&expr_raw)?;
                    self.skip_ws();
                    if self.peek() != Some(b'{') {
                        return Err(ParseError {
                            line,
                            col: 1,
                            message: "Expected '{' after @switch(...).".into(),
                        });
                    }
                    self.advance(); // '{'
                    let mut cases = Vec::new();
                    let mut default_body = Vec::new();
                    loop {
                        self.skip_ws();
                        if self.eof() || self.peek() == Some(b'}') {
                            if self.peek() == Some(b'}') {
                                self.advance();
                            }
                            break;
                        }
                        if self.starts_with("@case") {
                            for _ in 0..5 {
                                self.advance();
                            }
                            self.skip_ws();
                            let cstart = self.pos;
                            let mut in_q: Option<u8> = None;
                            while let Some(ch) = self.peek() {
                                if let Some(q) = in_q {
                                    self.advance();
                                    if ch == q {
                                        in_q = None;
                                    }
                                    continue;
                                }
                                if ch == b'"' || ch == b'\'' {
                                    in_q = Some(ch);
                                    self.advance();
                                    continue;
                                }
                                if ch == b'{' || ch == b':' {
                                    break;
                                }
                                self.advance();
                            }
                            let case_raw = self.src[cstart..self.pos].trim().to_string();
                            if self.peek() == Some(b':') {
                                self.advance();
                            }
                            let case_expr = parse_expr(&case_raw)?;
                            let case_body = self.parse_block()?;
                            cases.push((case_expr, case_body));
                        } else if self.starts_with("@default") {
                            for _ in 0..8 {
                                self.advance();
                            }
                            self.skip_ws();
                            if self.peek() == Some(b':') {
                                self.advance();
                            }
                            default_body = self.parse_block()?;
                        } else {
                            // Unexpected token inside switch — skip safely
                            self.advance();
                        }
                    }
                    return Ok(Some(Stmt::Switch {
                        expr,
                        cases,
                        default_body,
                        line,
                    }));
                }
                "for" => {
                    let hdr = self.read_balanced_parens()?;
                    let parts: Vec<&str> = hdr.splitn(2, " in ").collect();
                    if parts.len() != 2 {
                        return Err(ParseError {
                            line,
                            col: 1,
                            message: "Use `@for ($item in $crew) { ... }` or `@for ($i in 1..5) { ... }`.".into(),
                        });
                    }
                    let var_name = parts[0].trim().trim_start_matches('$').to_string();
                    let rhs_s = parts[1].trim();
                    let body = self.parse_block()?;
                    if let Some((a, b)) = rhs_s.split_once("..=") {
                        return Ok(Some(Stmt::ForRange {
                            var_name,
                            start: parse_expr(a.trim())?,
                            end: parse_expr(b.trim())?,
                            inclusive: true,
                            body,
                            line,
                        }));
                    } else if let Some((a, b)) = rhs_s.split_once("..") {
                        return Ok(Some(Stmt::ForRange {
                            var_name,
                            start: parse_expr(a.trim())?,
                            end: parse_expr(b.trim())?,
                            inclusive: false,
                            body,
                            line,
                        }));
                    } else {
                        return Ok(Some(Stmt::Each {
                            var_name,
                            iterable: parse_expr(rhs_s)?,
                            body,
                            line,
                        }));
                    }
                }
                "each" => {
                    let hdr = self.read_balanced_parens()?;
                    let parts: Vec<&str> = hdr.splitn(2, " in ").collect();
                    if parts.len() != 2 {
                        return Err(ParseError {
                            line,
                            col: 1,
                            message: "Use `@each ($item in $items) { ... }` syntax for loops.".into(),
                        });
                    }
                    let var_name = parts[0].trim().trim_start_matches('$').to_string();
                    let iterable = parse_expr(parts[1].trim())?;
                    let body = self.parse_block()?;
                    return Ok(Some(Stmt::Each {
                        var_name,
                        iterable,
                        body,
                        line,
                    }));
                }
                "while" => {
                    let cond_raw = self.read_balanced_parens()?;
                    let cond = parse_expr(&cond_raw)?;
                    let body = self.parse_block()?;
                    return Ok(Some(Stmt::While { cond, body, line }));
                }
                "try" => {
                    let try_body = self.parse_block()?;
                    self.skip_ws();
                    let mut err_var = "err".to_string();
                    let mut catch_body = Vec::new();
                    if self.starts_with("@catch") {
                        for _ in 0..6 {
                            self.advance();
                        }
                        self.skip_ws();
                        if self.peek() == Some(b'(') {
                            let ev = self.read_balanced_parens()?;
                            let clean = ev.trim().trim_start_matches('$').to_string();
                            if !clean.is_empty() {
                                err_var = clean;
                            }
                        }
                        catch_body = self.parse_block()?;
                    }
                    return Ok(Some(Stmt::TryCatch {
                        try_body,
                        err_var,
                        catch_body,
                        line,
                    }));
                }
                "fn" => {
                    self.skip_ws();
                    let name = self.read_ident();
                    let params_raw = self.read_balanced_parens()?;
                    let params: Vec<String> = params_raw
                        .split(',')
                        .map(|s| s.trim().trim_start_matches('$').to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let body = self.parse_block()?;
                    return Ok(Some(Stmt::FnDef {
                        name,
                        params,
                        body,
                        line,
                    }));
                }
                "on" => {
                    let hdr = self.read_balanced_parens()?;
                    let (target_selector, event) = parse_event_header(&hdr);
                    let body = self.parse_block()?;
                    return Ok(Some(Stmt::OnEvent {
                        target_selector,
                        event,
                        body,
                        line,
                    }));
                }
                "after" => {
                    let d = self.read_balanced_parens()?;
                    let body = self.parse_block()?;
                    return Ok(Some(Stmt::After {
                        delay: parse_expr(&d)?,
                        body,
                        line,
                    }));
                }
                "every" => {
                    let d = self.read_balanced_parens()?;
                    let body = self.parse_block()?;
                    return Ok(Some(Stmt::Every {
                        interval: parse_expr(&d)?,
                        body,
                        line,
                    }));
                }
                "spawn" => {
                    let body = self.parse_block()?;
                    return Ok(Some(Stmt::Spawn { body, line }));
                }
                "keyframes" | "media" | "supports" | "font-face" => {
                    let rule_start = self.pos;
                    // Read header up to `{`, then balanced `{ ... }` block.
                    while !self.eof() && self.peek() != Some(b'{') {
                        self.advance();
                    }
                    if self.peek() == Some(b'{') {
                        let mut brace_depth = 0usize;
                        let mut in_quote: Option<u8> = None;
                        while !self.eof() {
                            let b = self.peek().unwrap();
                            if let Some(q) = in_quote {
                                if b == b'\\' {
                                    self.advance();
                                    if !self.eof() {
                                        self.advance();
                                    }
                                    continue;
                                }
                                if b == q {
                                    in_quote = None;
                                }
                                self.advance();
                                continue;
                            }
                            if b == b'"' || b == b'\'' {
                                in_quote = Some(b);
                                self.advance();
                                continue;
                            }
                            if b == b'{' {
                                brace_depth += 1;
                                if brace_depth > crate::security::MAX_PARSE_DEPTH {
                                    return Err(ParseError {
                                        line,
                                        col: 1,
                                        message: "CSS at-rule nesting depth limit exceeded.".into(),
                                    });
                                }
                            } else if b == b'}' {
                                brace_depth = brace_depth.saturating_sub(1);
                                self.advance();
                                if brace_depth == 0 {
                                    break;
                                }
                                continue;
                            }
                            self.advance();
                        }
                    }
                    let rest = self.src[rule_start..self.pos].trim();
                    return Ok(Some(Stmt::RawCssRule(format!("@{} {}", kw, rest))));
                }
                other => {
                    return Err(ParseError {
                        line,
                        col: 1,
                        message: format!(
                            "Unknown rule '@{}'. Try @if, @switch, @for, @while, @try, @after, @every, @keyframes, @media, @state, @fn, or @on.",
                            other
                        ),
                    });
                }
            }
        }

        // 2. Lookahead for DOM selector / CSS pseudo-event block:
        //    `#HUD { ... }`, `.card { ... }`, `body { ... }`, `#admit-btn:click { ... }`, `body:load { ... }`
        if self.looks_like_selector_block() {
            let start = self.pos;
            while !self.eof() && self.peek() != Some(b'{') {
                self.advance();
            }
            let selector = self.src[start..self.pos].trim().to_string();
            let body = self.parse_block()?;

            if let Some((base_sel, ev)) = split_pseudo_event_selector(&selector) {
                return Ok(Some(Stmt::OnEvent {
                    target_selector: Some(base_sel),
                    event: ev,
                    body,
                    line,
                }));
            }

            return Ok(Some(Stmt::SelectorBlock {
                selector,
                body,
                line,
            }));
        }

        // 3. Read leading identifier (including `$cash` and `$club.heat`)
        let head = self.read_ident();
        if head.is_empty() {
            if let Some(ch) = self.src[self.pos..].chars().next() {
                for _ in 0..ch.len_utf8() {
                    self.advance();
                }
            } else {
                self.advance();
            }
            return Ok(None);
        }
        self.skip_ws();

        // `remove;`
        if head.eq_ignore_ascii_case("remove")
            && matches!(self.peek(), Some(b';') | Some(b'}') | None)
        {
            if self.peek() == Some(b';') {
                self.advance();
            }
            return Ok(Some(Stmt::DomRemove { line }));
        }

        // `return: expr;` OR `return expr;`
        if head.eq_ignore_ascii_case("return") {
            if self.peek() == Some(b':') {
                self.advance();
                self.skip_ws();
            }
            let rest = self.read_until_stmt_end();
            let expr = if rest.is_empty() {
                None
            } else {
                Some(parse_expr(&rest)?)
            };
            return Ok(Some(Stmt::Return(expr)));
        }

        // Direct function call: `buy-drink(25);`
        if self.peek() == Some(b'(') {
            let args_raw = self.read_balanced_parens()?;
            self.skip_ws();
            if self.peek() == Some(b';') {
                self.advance();
            }
            let args = parse_arg_list(&args_raw)?;
            return Ok(Some(Stmt::Call {
                name: head,
                args,
                line,
            }));
        }

        // Legacy v1 assignment: `cash -= 25;`, `cash += 10;`, `cash = 500;`
        let assign_op = if self.starts_with("+=") {
            Some(AssignOp::Add)
        } else if self.starts_with("-=") {
            Some(AssignOp::Sub)
        } else if self.starts_with("*=") {
            Some(AssignOp::Mul)
        } else if self.starts_with("/=") {
            Some(AssignOp::Div)
        } else if self.peek() == Some(b'=') && !self.starts_with("==") {
            Some(AssignOp::Set)
        } else {
            None
        };

        if let Some(op) = assign_op {
            self.advance();
            if op != AssignOp::Set {
                self.advance();
            }
            let rhs = self.read_until_stmt_end();
            return Ok(Some(Stmt::Assign {
                name: head,
                op,
                value: parse_expr(&rhs)?,
                line,
            }));
        }

        // CSS property / `$var:` assignment / command: `name: value;`
        if self.peek() == Some(b':') {
            self.advance();
            self.skip_ws();

            // HTSL v2 `$var` assignment, array mutation, or channel/socket send!
            if let Some(target_raw) = head.strip_prefix('$') {
                let raw_val = self.read_until_stmt_end();
                let trimmed = raw_val.trim();
                let target = target_raw.to_string();

                if let Some(rest) = trimmed.strip_prefix("add(").and_then(|s| s.strip_suffix(')')) {
                    return Ok(Some(Stmt::ArrayMut {
                        target,
                        op: ArrayMutOp::Add,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("add ") {
                    return Ok(Some(Stmt::ArrayMut {
                        target,
                        op: ArrayMutOp::Add,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("remove(").and_then(|s| s.strip_suffix(')')) {
                    return Ok(Some(Stmt::ArrayMut {
                        target,
                        op: ArrayMutOp::Remove,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("remove ") {
                    return Ok(Some(Stmt::ArrayMut {
                        target,
                        op: ArrayMutOp::Remove,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("send(").and_then(|s| s.strip_suffix(')')) {
                    return Ok(Some(Stmt::ChannelOp {
                        target,
                        op: ChannelOpKind::Send,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("send ") {
                    return Ok(Some(Stmt::ChannelOp {
                        target,
                        op: ChannelOpKind::Send,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("write(").and_then(|s| s.strip_suffix(')')) {
                    return Ok(Some(Stmt::ChannelOp {
                        target,
                        op: ChannelOpKind::Write,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("write ") {
                    return Ok(Some(Stmt::ChannelOp {
                        target,
                        op: ChannelOpKind::Write,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("append(").and_then(|s| s.strip_suffix(')')) {
                    return Ok(Some(Stmt::ChannelOp {
                        target,
                        op: ChannelOpKind::Append,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }
                if let Some(rest) = trimmed.strip_prefix("append ") {
                    return Ok(Some(Stmt::ChannelOp {
                        target,
                        op: ChannelOpKind::Append,
                        value: parse_expr(rest.trim())?,
                        line,
                    }));
                }

                return Ok(Some(Stmt::VarAssign {
                    target,
                    value: parse_expr(trimmed)?,
                    line,
                }));
            }

            // Special DOM `add: <actor id="Dancer_2" ... />;`
            if head.eq_ignore_ascii_case("add") && self.peek() == Some(b'<') {
                let frag = self.read_until_stmt_end();
                return Ok(Some(Stmt::DomAdd {
                    html_fragment: frag,
                    line,
                }));
            }

            // `call: admit-guest();` or `call: hustle(50);`
            if head.eq_ignore_ascii_case("call") {
                let raw = self.read_until_stmt_end();
                if let Some(open) = raw.find('(') {
                    let close = raw.rfind(')').unwrap_or(raw.len());
                    let fn_name = raw[..open].trim().to_string();
                    let args_raw = &raw[open + 1..close];
                    return Ok(Some(Stmt::Call {
                        name: fn_name,
                        args: parse_arg_list(args_raw)?,
                        line,
                    }));
                } else if !raw.trim().is_empty() {
                    return Ok(Some(Stmt::Call {
                        name: raw.trim().to_string(),
                        args: Vec::new(),
                        line,
                    }));
                }
            }

            // `save: "velvet-door";`
            if head.eq_ignore_ascii_case("save") {
                let raw = self.read_until_stmt_end();
                return Ok(Some(Stmt::SaveState {
                    slot: parse_expr(&raw)?,
                    line,
                }));
            }

            // `load: "velvet-door";`
            if head.eq_ignore_ascii_case("load") {
                let raw = self.read_until_stmt_end();
                return Ok(Some(Stmt::LoadState {
                    slot: parse_expr(&raw)?,
                    line,
                }));
            }

            // `throw: "Invalid input";`
            if head.eq_ignore_ascii_case("throw") {
                let raw = self.read_until_stmt_end();
                return Ok(Some(Stmt::Throw {
                    expr: parse_expr(&raw)?,
                    line,
                }));
            }

            let raw_val = self.read_until_stmt_end();
            let expr = parse_property_value(&head, &raw_val)?;
            return Ok(Some(Stmt::Property {
                name: head,
                value: expr,
                line,
            }));
        }

        // Fallback: skip to next semicolon
        let _ = self.read_until_stmt_end();
        Ok(None)
    }

    fn looks_like_selector_block(&self) -> bool {
        let mut i = self.pos;
        let mut in_quote: Option<u8> = None;
        let mut seen_colon_prop = false;
        let first = self.bytes.get(i).copied().unwrap_or(0);
        // `#id`, `.class` before `{` is always a selector block
        let starts_sel = first == b'#' || first == b'.';
        while i < self.bytes.len() {
            let b = self.bytes[i];
            if let Some(q) = in_quote {
                if b == q {
                    in_quote = None;
                }
                i += 1;
                continue;
            }
            if b == b'"' || b == b'\'' {
                in_quote = Some(b);
                i += 1;
                continue;
            }
            match b {
                b'{' => {
                    if !starts_sel && seen_colon_prop {
                        return false;
                    }
                    return true;
                }
                b';' | b'}' => return false,
                b'=' if !starts_sel => return false,
                b':' if !starts_sel => {
                    // `prop: { map }` or `$var: value;` has whitespace right after `:`,
                    // whereas `body:load { ... }` or `button:click { ... }` has a letter right after `:`!
                    if matches!(self.bytes.get(i + 1), Some(c) if c.is_ascii_whitespace()) {
                        seen_colon_prop = true;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        false
    }
}

fn parse_event_header(hdr: &str) -> (Option<String>, String) {
    let trimmed = hdr.trim();
    if let Some(rest) = trimmed.strip_prefix("signal") {
        let inner = rest
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim()
            .trim_matches('"')
            .trim_matches('\'');
        return (None, format!("signal:{}", inner));
    }
    if let Some(colon) = trimmed.rfind(':') {
        let left = trimmed[..colon].trim();
        let right = trimmed[colon + 1..].trim();
        if !left.is_empty()
            && !right.is_empty()
            && (left.starts_with('#') || left.starts_with('.') || left == "self")
        {
            return (Some(left.to_string()), right.to_string());
        }
    }
    (None, trimmed.to_string())
}

fn parse_property_value(prop_name: &str, raw: &str) -> Result<Expr, ParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Expr::Literal(HoneyValue::Null));
    }
    let lower = prop_name.to_ascii_lowercase();
    // Keep multi-word spatial/visual CSS values intact (e.g. `pos: 2m 0m -4m`, `border: 1px solid #333`,
    // `padding: 12px 24px`, `font-family: Inter, sans-serif`)
    let is_multi_token_css = matches!(
        lower.as_str(),
        "pos"
            | "position"
            | "rot"
            | "rotation"
            | "scale"
            | "spawn-fx"
            | "move-to"
            | "border"
            | "border-top"
            | "border-bottom"
            | "border-left"
            | "border-right"
            | "border-color"
            | "outline"
            | "padding"
            | "margin"
            | "inset"
            | "font"
            | "font-family"
            | "box-shadow"
            | "text-shadow"
            | "background"
            | "background-image"
            | "background-color"
            | "background-size"
            | "background-position"
            | "color"
            | "transform"
            | "filter"
            | "backdrop-filter"
            | "transition"
            | "animation"
            | "clip-path"
            | "flex"
            | "grid-template-columns"
            | "grid-template-rows"
            | "gap"
            | "border-radius"
    );
    let trimmed_low = trimmed.to_ascii_lowercase();
    let is_css_func_val = !trimmed.contains('$')
        && (trimmed_low.starts_with("rgba(")
            || trimmed_low.starts_with("rgb(")
            || trimmed_low.starts_with("hsla(")
            || trimmed_low.starts_with("hsl(")
            || trimmed_low.starts_with("linear-gradient(")
            || trimmed_low.starts_with("radial-gradient(")
            || trimmed_low.starts_with("conic-gradient(")
            || trimmed_low.starts_with("translate")
            || trimmed_low.starts_with("scale(")
            || trimmed_low.starts_with("rotate(")
            || trimmed_low.starts_with("blur(")
            || trimmed_low.starts_with("drop-shadow(")
            || trimmed_low.starts_with("clamp(")
            || trimmed_low.starts_with("repeat(")
            || trimmed_low.starts_with("minmax(")
            || trimmed_low.starts_with("cubic-bezier("));
    if is_css_func_val
        || (is_multi_token_css
            && (trimmed.contains(' ') || trimmed.contains(','))
            && !trimmed.starts_with('"')
            && !trimmed.starts_with('\'')
            && !trimmed.starts_with("calc(")
            && !trimmed.starts_with("concat(")
            && !trimmed.starts_with('$'))
    {
        return Ok(Expr::RawTokens(trimmed.to_string()));
    }
    parse_expr(trimmed)
}

fn parse_arg_list(raw: &str) -> Result<Vec<Expr>, ParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let mut in_quote: Option<char> = None;
    for ch in trimmed.chars() {
        if let Some(q) = in_quote {
            cur.push(ch);
            if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quote = Some(ch);
                cur.push(ch);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                cur.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    let mut exprs = Vec::new();
    for p in parts {
        exprs.push(parse_expr(&p)?);
    }
    Ok(exprs)
}

// =========================================================================
// EXPRESSION PARSER (Supports CSS calc(), $vars, bitwise ops, hex, indexing)
// =========================================================================
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Unit(f64, String),
    Str(String),
    Ident(String),
    Selector(String), // #id or #ff2e88
    Bool(bool),
    Null,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Shr,
    EqEq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
    Bang,
}

fn tokenize_expr(s: &str) -> Vec<Tok> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Quoted string (UTF-8 safe, supports `\n`, `\t`, `\$`, `\"`, `\\`)
        if b == b'"' || b == b'\'' {
            let q = b;
            i += 1;
            let mut raw_bytes = Vec::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    let next = bytes[i + 1];
                    match next {
                        b'n' => {
                            raw_bytes.push(b'\n');
                            i += 2;
                            continue;
                        }
                        b'r' => {
                            raw_bytes.push(b'\r');
                            i += 2;
                            continue;
                        }
                        b't' => {
                            raw_bytes.push(b'\t');
                            i += 2;
                            continue;
                        }
                        b'$' => {
                            // Preserve `\$` so the runtime interpolator treats it as literal `$`!
                            raw_bytes.push(b'\\');
                            raw_bytes.push(b'$');
                            i += 2;
                            continue;
                        }
                        b'\\' | b'"' | b'\'' => {
                            raw_bytes.push(next);
                            i += 2;
                            continue;
                        }
                        _ => {
                            // Preserve regex / pattern escapes (`\s`, `\d`, `\w`, `\.`, `\b`, etc.)
                            raw_bytes.push(b'\\');
                            raw_bytes.push(next);
                            i += 2;
                            continue;
                        }
                    }
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                raw_bytes.push(bytes[i]);
                i += 1;
            }
            out.push(Tok::Str(String::from_utf8_lossy(&raw_bytes).into_owned()));
            continue;
        }
        // Two-char ops (byte-safe)
        if i + 1 < bytes.len() {
            match &bytes[i..i + 2] {
                b"==" => { out.push(Tok::EqEq); i += 2; continue; }
                b"!=" => { out.push(Tok::Neq); i += 2; continue; }
                b"<=" => { out.push(Tok::Lte); i += 2; continue; }
                b">=" => { out.push(Tok::Gte); i += 2; continue; }
                b"&&" => { out.push(Tok::And); i += 2; continue; }
                b"||" => { out.push(Tok::Or); i += 2; continue; }
                b"<<" => { out.push(Tok::Shl); i += 2; continue; }
                b">>" => { out.push(Tok::Shr); i += 2; continue; }
                _ => {}
            }
        }
        // CSS variable `--cash`
        if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
            let start = i;
            i += 2;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push(Tok::Ident(s[start..i].to_string()));
            continue;
        }
        // Hex / Binary integer literals (`0x484E`, `0b1010`)
        if b == b'0' && i + 1 < bytes.len() && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B') {
            let is_hex = matches!(bytes[i + 1], b'x' | b'X');
            i += 2;
            let start = i;
            while i < bytes.len()
                && ((is_hex && bytes[i].is_ascii_hexdigit())
                    || (!is_hex && matches!(bytes[i], b'0' | b'1'))
                    || bytes[i] == b'_')
            {
                i += 1;
            }
            let digits: String = s[start..i].chars().filter(|&c| c != '_').collect();
            let radix = if is_hex { 16 } else { 2 };
            let n = i64::from_str_radix(&digits, radix).unwrap_or(0) as f64;
            out.push(Tok::Num(n));
            continue;
        }
        // Number or Number+Unit (`25`, `1.5s`, `80%`, `5m`, `500ms`)
        if b.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num: f64 = s[start..i].parse().unwrap_or(0.0);
            let ustart = i;
            if i < bytes.len() && bytes[i] == b'%' {
                i += 1;
                out.push(Tok::Unit(num, "%".to_string()));
            } else if i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                out.push(Tok::Unit(num, s[ustart..i].to_string()));
            } else {
                out.push(Tok::Num(num));
            }
            continue;
        }
        // `#Selector` or `#ff2e88`
        if b == b'#' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
            {
                i += 1;
            }
            out.push(Tok::Selector(s[start..i].to_string()));
            continue;
        }
        // Single-char punct
        match b {
            b'(' => { out.push(Tok::LParen); i += 1; continue; }
            b')' => { out.push(Tok::RParen); i += 1; continue; }
            b'[' => { out.push(Tok::LBracket); i += 1; continue; }
            b']' => { out.push(Tok::RBracket); i += 1; continue; }
            b'{' => { out.push(Tok::LBrace); i += 1; continue; }
            b'}' => { out.push(Tok::RBrace); i += 1; continue; }
            b',' => { out.push(Tok::Comma); i += 1; continue; }
            b':' => { out.push(Tok::Colon); i += 1; continue; }
            b'.' => { out.push(Tok::Dot); i += 1; continue; }
            b'+' => { out.push(Tok::Plus); i += 1; continue; }
            b'-' => { out.push(Tok::Minus); i += 1; continue; }
            b'*' => { out.push(Tok::Star); i += 1; continue; }
            b'/' => { out.push(Tok::Slash); i += 1; continue; }
            b'%' => { out.push(Tok::Percent); i += 1; continue; }
            b'&' => { out.push(Tok::Amp); i += 1; continue; }
            b'|' => { out.push(Tok::Pipe); i += 1; continue; }
            b'^' => { out.push(Tok::Caret); i += 1; continue; }
            b'~' => { out.push(Tok::Tilde); i += 1; continue; }
            b'<' => { out.push(Tok::Lt); i += 1; continue; }
            b'>' => { out.push(Tok::Gt); i += 1; continue; }
            b'!' => { out.push(Tok::Bang); i += 1; continue; }
            _ => {}
        }
        // Identifiers & hyphenated CSS keywords (`smoky-neon-purple`, `$vip-open`, `$cost`)
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                if c.is_ascii_alphanumeric() || c == b'_' {
                    i += 1;
                } else if c == b'-'
                    && i + 1 < bytes.len()
                    && (bytes[i + 1].is_ascii_alphanumeric() || bytes[i + 1] == b'_')
                {
                    i += 1;
                } else {
                    break;
                }
            }
            let word = &s[start..i];
            match word {
                "true" => out.push(Tok::Bool(true)),
                "false" => out.push(Tok::Bool(false)),
                "null" => out.push(Tok::Null),
                "and" => out.push(Tok::And),
                "or" => out.push(Tok::Or),
                "not" => out.push(Tok::Bang),
                _ => out.push(Tok::Ident(word.to_string())),
            }
            continue;
        }
        if let Some(ch) = s[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }
    out
}

pub fn parse_expr(src: &str) -> Result<Expr, ParseError> {
    let trimmed = src.trim();
    if trimmed.is_empty() {
        return Ok(Expr::Literal(HoneyValue::Null));
    }
    // File paths like `club_bass_mix.mp3` or `veronica_vessel.glb`
    if is_bare_asset_filename(trimmed) {
        return Ok(Expr::Literal(HoneyValue::Text(trimmed.to_string())));
    }
    let toks = tokenize_expr(trimmed);
    if toks.is_empty() {
        return Ok(Expr::Literal(HoneyValue::Text(trimmed.to_string())));
    }
    let mut ep = ExprParser { toks, pos: 0, depth: 0 };
    ep.parse_or()
}

fn is_bare_asset_filename(s: &str) -> bool {
    if s.contains(' ')
        || s.contains('(')
        || s.contains('+')
        || s.contains('"')
        || s.contains('\'')
        || s.starts_with('$')
    {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    [
        ".mp3", ".wav", ".ogg", ".glb", ".gltf", ".png", ".jpg", ".jpeg", ".mp4", ".hny",
        ".htmp", ".honey", ".json", ".css", ".so", ".dll",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

struct ExprParser {
    toks: Vec<Tok>,
    pos: usize,
    depth: usize,
}

impl ExprParser {
    fn enter(&mut self) -> Result<(), ParseError> {
        if self.depth >= crate::security::MAX_PARSE_DEPTH {
            return Err(ParseError {
                line: 1,
                col: 1,
                message: format!(
                    "Expression nesting exceeds maximum allowed depth ({}).",
                    crate::security::MAX_PARSE_DEPTH
                ),
            });
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        if self.pos < self.toks.len() {
            let t = self.toks[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek(), Some(Tok::Or)) {
            self.next();
            let rhs = self.parse_and()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op: BinOp::Or,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_bitor()?;
        while matches!(self.peek(), Some(Tok::And)) {
            self.next();
            let rhs = self.parse_bitor()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op: BinOp::And,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_bitor(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_bitxor()?;
        while matches!(self.peek(), Some(Tok::Pipe)) {
            self.next();
            let rhs = self.parse_bitxor()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op: BinOp::BitOr,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_bitxor(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_bitand()?;
        while matches!(self.peek(), Some(Tok::Caret)) {
            self.next();
            let rhs = self.parse_bitand()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op: BinOp::BitXor,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_bitand(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_eq()?;
        while matches!(self.peek(), Some(Tok::Amp)) {
            self.next();
            let rhs = self.parse_eq()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op: BinOp::BitAnd,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_cmp()?;
        while let Some(op) = match self.peek() {
            Some(Tok::EqEq) => Some(BinOp::Eq),
            Some(Tok::Neq) => Some(BinOp::Neq),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_cmp()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_shift()?;
        while let Some(op) = match self.peek() {
            Some(Tok::Lt) => Some(BinOp::Lt),
            Some(Tok::Lte) => Some(BinOp::Lte),
            Some(Tok::Gt) => Some(BinOp::Gt),
            Some(Tok::Gte) => Some(BinOp::Gte),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_shift()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_shift(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_add()?;
        while let Some(op) = match self.peek() {
            Some(Tok::Shl) => Some(BinOp::Shl),
            Some(Tok::Shr) => Some(BinOp::Shr),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_add()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_mul()?;
        while let Some(op) = match self.peek() {
            Some(Tok::Plus) => Some(BinOp::Add),
            Some(Tok::Minus) => Some(BinOp::Sub),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_unary()?;
        while let Some(op) = match self.peek() {
            Some(Tok::Star) => Some(BinOp::Mul),
            Some(Tok::Slash) => Some(BinOp::Div),
            Some(Tok::Percent) => Some(BinOp::Mod),
            _ => None,
        } {
            self.next();
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        self.enter()?;
        let res = match self.peek() {
            Some(Tok::Minus) => {
                self.next();
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    rhs: Box::new(self.parse_unary()?),
                })
            }
            Some(Tok::Bang) => {
                self.next();
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    rhs: Box::new(self.parse_unary()?),
                })
            }
            Some(Tok::Tilde) => {
                self.next();
                Ok(Expr::Unary {
                    op: UnaryOp::BitNot,
                    rhs: Box::new(self.parse_unary()?),
                })
            }
            _ => self.parse_postfix(),
        };
        self.leave();
        res
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek() {
                Some(Tok::Dot) => {
                    self.next();
                    if let Some(Tok::Ident(field)) = self.next() {
                        // Namespaced function call: `math.triple(7)` or `pkg.sub.fn(a, b)`
                        if matches!(self.peek(), Some(Tok::LParen)) {
                            fn flatten_ns(e: &Expr) -> Option<String> {
                                match e {
                                    Expr::Var(s) => Some(s.clone()),
                                    Expr::Member { object, field } => {
                                        Some(format!("{}.{}", flatten_ns(object)?, field))
                                    }
                                    _ => None,
                                }
                            }
                            if let Some(prefix) = flatten_ns(&expr) {
                                self.next(); // '('
                                let mut args = Vec::new();
                                while !matches!(self.peek(), Some(Tok::RParen) | None) {
                                    args.push(self.parse_or()?);
                                    if matches!(self.peek(), Some(Tok::Comma)) {
                                        self.next();
                                    }
                                }
                                if matches!(self.peek(), Some(Tok::RParen)) {
                                    self.next();
                                }
                                expr = Expr::Call {
                                    name: format!("{}.{}", prefix, field),
                                    args,
                                };
                                continue;
                            }
                        }
                        expr = Expr::Member {
                            object: Box::new(expr),
                            field,
                        };
                    }
                }
                Some(Tok::LBracket) => {
                    self.next();
                    let idx = self.parse_or()?;
                    if matches!(self.peek(), Some(Tok::RBracket)) {
                        self.next();
                    }
                    expr = Expr::Index {
                        object: Box::new(expr),
                        index: Box::new(idx),
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Expr::Literal(HoneyValue::Number(n))),
            Some(Tok::Unit(n, u)) => Ok(Expr::Literal(HoneyValue::Unit(n, u))),
            Some(Tok::Str(s)) => Ok(Expr::Literal(HoneyValue::Text(s))),
            Some(Tok::Bool(b)) => Ok(Expr::Literal(HoneyValue::Bool(b))),
            Some(Tok::Null) => Ok(Expr::Literal(HoneyValue::Null)),
            Some(Tok::Selector(sel)) => Ok(Expr::SelectorRef(sel)),
            Some(Tok::LParen) => {
                let inner = self.parse_or()?;
                if matches!(self.peek(), Some(Tok::RParen)) {
                    self.next();
                }
                Ok(inner)
            }
            Some(Tok::LBracket) => {
                let mut items = Vec::new();
                while !matches!(self.peek(), Some(Tok::RBracket) | None) {
                    items.push(self.parse_or()?);
                    if matches!(self.peek(), Some(Tok::Comma)) {
                        self.next();
                    }
                }
                if matches!(self.peek(), Some(Tok::RBracket)) {
                    self.next();
                }
                Ok(Expr::List(items))
            }
            Some(Tok::LBrace) => {
                let mut pairs = Vec::new();
                while !matches!(self.peek(), Some(Tok::RBrace) | None) {
                    let key = match self.next() {
                        Some(Tok::Ident(k)) | Some(Tok::Str(k)) => k,
                        _ => break,
                    };
                    if matches!(self.peek(), Some(Tok::Colon)) {
                        self.next();
                    }
                    let val = self.parse_or()?;
                    pairs.push((key, val));
                    if matches!(self.peek(), Some(Tok::Comma)) {
                        self.next();
                    }
                }
                if matches!(self.peek(), Some(Tok::RBrace)) {
                    self.next();
                }
                Ok(Expr::Map(pairs))
            }
            Some(Tok::Ident(name)) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.next(); // '('
                    // Special CSS `var(--cash)` or `var(cash)` -> Expr::Var("cash")
                    if name == "var" {
                        let inner = match self.next() {
                            Some(Tok::Ident(v)) | Some(Tok::Str(v)) => v,
                            _ => String::new(),
                        };
                        if matches!(self.peek(), Some(Tok::RParen)) {
                            self.next();
                        }
                        return Ok(Expr::Var(inner));
                    }
                    // Special CSS `calc(a + b)` -> unwrap directly!
                    if name == "calc" {
                        let inner = self.parse_or()?;
                        if matches!(self.peek(), Some(Tok::RParen)) {
                            self.next();
                        }
                        return Ok(inner);
                    }
                    let mut args = Vec::new();
                    while !matches!(self.peek(), Some(Tok::RParen) | None) {
                        args.push(self.parse_or()?);
                        if matches!(self.peek(), Some(Tok::Comma)) {
                            self.next();
                        }
                    }
                    if matches!(self.peek(), Some(Tok::RParen)) {
                        self.next();
                    }
                    // HTSL v2 `call(with-tax, $cover)` -> invokes `with-tax($cover)`!
                    if name == "call" && !args.is_empty() {
                        if let Expr::Var(fn_name) | Expr::Literal(HoneyValue::Text(fn_name)) =
                            &args[0]
                        {
                            return Ok(Expr::Call {
                                name: fn_name.clone(),
                                args: args[1..].to_vec(),
                            });
                        }
                    }
                    return Ok(Expr::Call { name, args });
                }
                Ok(Expr::Var(name))
            }
            _ => Ok(Expr::Literal(HoneyValue::Null)),
        }
    }
}
