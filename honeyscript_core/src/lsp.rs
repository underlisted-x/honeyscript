//! **HoneyScript & HTML+ Language Server (`honey lsp`)**
//!
//! Zero-dependency JSON-RPC 2.0 Language Server Protocol implementation over stdio.
//! Powers VS Code, Neovim, Helix, Zed, and Emacs with:
//! - Live Diagnostics (`textDocument/publishDiagnostics`)
//! - Teacher-Grade Guided Completions (`textDocument/completion`)
//! - Hover Code Coach (`textDocument/hover`)
//! - 1-Click Auto-Fix Quick Actions (`textDocument/codeAction`)
//! - Canonical Document Formatting (`textDocument/formatting`)

use crate::formatter::format_honey_source;
use crate::intellisense::{
    completion_token_start, diagnose, explain_at_cursor, get_completions, CompletionKind,
    DiagSeverity,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};

/// Stateful LSP session (also unit-testable directly without stdio!).
#[derive(Default)]
pub struct HoneyLspServer {
    pub docs: HashMap<String, String>,
    pub shutdown_requested: bool,
}

impl HoneyLspServer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes a single incoming JSON-RPC 2.0 message and returns zero or more outbound JSON-RPC messages.
    pub fn handle_message(&mut self, msg: &Value) -> (Vec<Value>, bool) {
        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        let mut out = Vec::new();

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "serverInfo": { "name": "honey-lsp", "version": "2.5.0" },
                            "capabilities": {
                                "textDocumentSync": 1,
                                "hoverProvider": true,
                                "definitionProvider": true,
                                "referencesProvider": true,
                                "renameProvider": true,
                                "documentFormattingProvider": true,
                                "codeActionProvider": true,
                                "completionProvider": {
                                    "triggerCharacters": ["<", "$", "@", "#", ".", ":"]
                                }
                            }
                        }
                    }));
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                if let Some(req_id) = id {
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": Value::Null }));
                }
            }
            "exit" => {
                return (out, true);
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.get("textDocument") {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(|v| v.as_str()),
                        td.get("text").and_then(|v| v.as_str()),
                    ) {
                        self.docs.insert(uri.to_string(), text.to_string());
                        out.push(build_diagnostics_notification(uri, text));
                    }
                }
            }
            "textDocument/didChange" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                if let Some(changes) = params["contentChanges"].as_array() {
                    if let Some(last) = changes.last().and_then(|c| c["text"].as_str()) {
                        self.docs.insert(uri.to_string(), last.to_string());
                        out.push(build_diagnostics_notification(uri, last));
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params["textDocument"]["uri"].as_str() {
                    self.docs.remove(uri);
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": { "uri": uri, "diagnostics": [] }
                    }));
                }
            }
            "textDocument/completion" => {
                if let Some(req_id) = id {
                    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                    let line = params["position"]["line"].as_u64().unwrap_or(0) as usize;
                    let col = params["position"]["character"].as_u64().unwrap_or(0) as usize;
                    let items = if let Some(src) = self.docs.get(uri) {
                        let byte_pos = line_col_to_byte(src, line, col);
                        let tok_byte = completion_token_start(src, byte_pos);
                        let (sl, sc) = byte_to_line_col(src, tok_byte);
                        get_completions(src, byte_pos)
                            .into_iter()
                            .take(25)
                            .map(|it| {
                                let lsp_kind = match it.kind {
                                    CompletionKind::Tag => 10,
                                    CompletionKind::StateVar => 6,
                                    CompletionKind::Event => 23,
                                    CompletionKind::AtRule => 14,
                                    CompletionKind::Snippet => 3,
                                    CompletionKind::Property => 10,
                                    CompletionKind::NodeId | CompletionKind::Class => 18,
                                    CompletionKind::Preset => 12,
                                };
                                json!({
                                    "label": it.label,
                                    "kind": lsp_kind,
                                    "detail": format!("HTML+ / HoneyScript ({:?})", it.kind),
                                    "documentation": {
                                        "kind": "markdown",
                                        "value": format!("{}\n\n```html\n{}\n```", it.plain_english, it.example)
                                    },
                                    "textEdit": {
                                        "range": {
                                            "start": { "line": sl, "character": sc },
                                            "end": { "line": line, "character": col }
                                        },
                                        "newText": it.insert_text
                                    }
                                })
                            })
                            .collect::<Vec<_>>()
                    } else {
                        Vec::new()
                    };
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": items }));
                }
            }
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                    let line = params["position"]["line"].as_u64().unwrap_or(0) as usize;
                    let col = params["position"]["character"].as_u64().unwrap_or(0) as usize;
                    let res = self.docs.get(uri).and_then(|src| {
                        let byte_pos = line_col_to_byte(src, line, col);
                        explain_at_cursor(src, byte_pos).map(|it| {
                            json!({
                                "contents": {
                                    "kind": "markdown",
                                    "value": format!(
                                        "**`{}`** — {}\n\n```html\n{}\n```",
                                        it.label, it.plain_english, it.example
                                    )
                                }
                            })
                        })
                    });
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": res.unwrap_or(Value::Null)
                    }));
                }
            }
            "textDocument/codeAction" => {
                if let Some(req_id) = id {
                    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                    let req_line = params["range"]["start"]["line"].as_u64().unwrap_or(0) as usize;
                    let mut actions = Vec::new();
                    if let Some(src) = self.docs.get(uri) {
                        for d in diagnose(src) {
                            let d_line = d.line.saturating_sub(1);
                            if d_line.abs_diff(req_line) <= 1 {
                                if let (Some(label), Some(fs), Some(fe), Some(rep)) = (
                                    d.fix_label,
                                    d.fix_start,
                                    d.fix_end,
                                    d.fix_replacement,
                                ) {
                                    let (sl, sc) = byte_to_line_col(src, fs);
                                    let (el, ec) = byte_to_line_col(src, fe);
                                    actions.push(json!({
                                        "title": format!("✨ {}", label),
                                        "kind": "quickfix",
                                        "isPreferred": true,
                                        "edit": {
                                            "changes": {
                                                uri: [{
                                                    "range": {
                                                        "start": { "line": sl, "character": sc },
                                                        "end": { "line": el, "character": ec }
                                                    },
                                                    "newText": rep
                                                }]
                                            }
                                        }
                                    }));
                                }
                            }
                        }
                    }
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": actions }));
                }
            }
            "textDocument/definition" => {
                if let Some(req_id) = id {
                    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                    let line = params["position"]["line"].as_u64().unwrap_or(0) as usize;
                    let col = params["position"]["character"].as_u64().unwrap_or(0) as usize;
                    let loc = self.docs.get(uri).and_then(|src| {
                        let byte_pos = line_col_to_byte(src, line, col);
                        let sym = extract_symbol_at(src, byte_pos)?;
                        find_definition_across_docs(&self.docs, &sym)
                    });
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": loc.unwrap_or(Value::Null)
                    }));
                }
            }
            "textDocument/references" => {
                if let Some(req_id) = id {
                    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                    let line = params["position"]["line"].as_u64().unwrap_or(0) as usize;
                    let col = params["position"]["character"].as_u64().unwrap_or(0) as usize;
                    let locs = self
                        .docs
                        .get(uri)
                        .and_then(|src| {
                            let byte_pos = line_col_to_byte(src, line, col);
                            let sym = extract_symbol_at(src, byte_pos)?;
                            Some(find_references_across_docs(&self.docs, &sym))
                        })
                        .unwrap_or_default();
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": locs }));
                }
            }
            "textDocument/rename" => {
                if let Some(req_id) = id {
                    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                    let line = params["position"]["line"].as_u64().unwrap_or(0) as usize;
                    let col = params["position"]["character"].as_u64().unwrap_or(0) as usize;
                    let new_name = params["newName"]
                        .as_str()
                        .unwrap_or("")
                        .trim()
                        .trim_start_matches('$');
                    let edit = if !new_name.is_empty() {
                        self.docs.get(uri).and_then(|src| {
                            let byte_pos = line_col_to_byte(src, line, col);
                            let sym = extract_symbol_at(src, byte_pos)?;
                            Some(build_workspace_rename(&self.docs, &sym, new_name))
                        })
                    } else {
                        None
                    };
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": edit.unwrap_or(Value::Null)
                    }));
                }
            }
            "textDocument/formatting" => {
                if let Some(req_id) = id {
                    let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                    let edits = if let Some(src) = self.docs.get(uri) {
                        let formatted = format_honey_source(src);
                        let (el, ec) = byte_to_line_col(src, src.len());
                        vec![json!({
                            "range": {
                                "start": { "line": 0, "character": 0 },
                                "end": { "line": el, "character": ec }
                            },
                            "newText": formatted
                        })]
                    } else {
                        Vec::new()
                    };
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": edits }));
                }
            }
            _ => {
                if let Some(req_id) = id {
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": Value::Null
                    }));
                }
            }
        }
        (out, false)
    }
}

fn build_diagnostics_notification(uri: &str, src: &str) -> Value {
    let diags: Vec<Value> = diagnose(src)
        .into_iter()
        .map(|d| {
            let l = d.line.saturating_sub(1);
            let c = d.col.saturating_sub(1);
            let sev = match d.severity {
                DiagSeverity::Error => 1,
                DiagSeverity::Hint => 2,
            };
            json!({
                "range": {
                    "start": { "line": l, "character": c },
                    "end": { "line": l, "character": c + 12 }
                },
                "severity": sev,
                "source": "honey-lsp",
                "message": d.message
            })
        })
        .collect();
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": { "uri": uri, "diagnostics": diags }
    })
}

fn line_col_to_byte(src: &str, target_line: usize, target_col: usize) -> usize {
    let mut cur_line = 0usize;
    let mut line_start = 0usize;
    for (idx, seg) in src.split_inclusive('\n').enumerate() {
        if idx == target_line {
            let mut cols = 0usize;
            for (b_off, ch) in seg.char_indices() {
                if cols >= target_col {
                    return line_start + b_off;
                }
                cols += ch.len_utf16();
            }
            return line_start + seg.trim_end_matches(&['\r', '\n'][..]).len();
        }
        cur_line = idx + 1;
        line_start += seg.len();
    }
    if cur_line == target_line {
        return src.len();
    }
    src.len()
}

fn byte_to_line_col(src: &str, target_byte: usize) -> (usize, usize) {
    let clamped = target_byte.min(src.len());
    let mut line = 0usize;
    let mut col = 0usize;
    for (b_off, ch) in src.char_indices() {
        if b_off >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += ch.len_utf16();
        }
    }
    (line, col)
}

fn read_lsp_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let mut content_len: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().ok();
            }
        }
    }
    let len = match content_len {
        Some(l) if l > 0 && l <= 16 * 1024 * 1024 => l,
        _ => return Ok(None),
    };
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(val))
}

fn write_lsp_frame<W: Write>(writer: &mut W, val: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(val)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write!(writer, "Content-Length: {}\r\n\r\n", bytes.len())?;
    writer.write_all(&bytes)?;
    writer.flush()
}

/// Runs the HoneyScript & HTML+ Language Server over standard input/output (`honey lsp`).
pub fn run_lsp_stdio() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    let mut server = HoneyLspServer::new();

    while let Ok(Some(msg)) = read_lsp_frame(&mut reader) {
        let (responses, should_exit) = server.handle_message(&msg);
        for resp in responses {
            if write_lsp_frame(&mut writer, &resp).is_err() {
                return;
            }
        }
        if should_exit {
            break;
        }
    }
}

fn is_sym_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn extract_symbol_at(src: &str, byte_pos: usize) -> Option<String> {
    let bytes = src.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut pos = byte_pos.min(bytes.len().saturating_sub(1));
    if !is_sym_byte(bytes[pos]) && pos > 0 && is_sym_byte(bytes[pos - 1]) {
        pos -= 1;
    }
    if !is_sym_byte(bytes[pos]) {
        return None;
    }
    let mut start = pos;
    while start > 0 && is_sym_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = pos + 1;
    while end < bytes.len() && is_sym_byte(bytes[end]) {
        end += 1;
    }
    let s = src[start..end].trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn find_symbol_spans(src: &str, sym: &str) -> Vec<(usize, usize)> {
    let bytes = src.as_bytes();
    let needle = sym.as_bytes();
    let mut out = Vec::new();
    if needle.is_empty() || bytes.len() < needle.len() {
        return out;
    }
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let left_ok = i == 0 || !is_sym_byte(bytes[i - 1]);
            let right_ok = i + needle.len() == bytes.len() || !is_sym_byte(bytes[i + needle.len()]);
            if left_ok && right_ok {
                out.push((i, i + needle.len()));
                i += needle.len();
                continue;
            }
        }
        i += 1;
    }
    out
}

fn find_definition_across_docs(docs: &HashMap<String, String>, sym: &str) -> Option<Value> {
    let decl_patterns = [
        format!("name=\"{}\"", sym),
        format!("id=\"{}\"", sym),
        format!("{}=", sym),
    ];
    for (uri, src) in docs {
        for pat in &decl_patterns {
            if let Some(pos) = src.find(pat.as_str()) {
                // Verify it's inside a declaration tag (`<var`, `<const`, `<fn`, `<function`, `<type`, `<object`, `<array`, `<db`, `<channel`)
                let line_start = src[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
                let line_prefix = &src[line_start..pos].to_ascii_lowercase();
                if line_prefix.contains("<var")
                    || line_prefix.contains("<const")
                    || line_prefix.contains("<fn")
                    || line_prefix.contains("<function")
                    || line_prefix.contains("<type")
                    || line_prefix.contains("<object")
                    || line_prefix.contains("<array")
                    || line_prefix.contains("<db")
                    || line_prefix.contains("<channel")
                {
                    let sym_offset = pos + pat.find(sym).unwrap_or(0);
                    let (sl, sc) = byte_to_line_col(src, sym_offset);
                    let (el, ec) = byte_to_line_col(src, sym_offset + sym.len());
                    return Some(json!({
                        "uri": uri,
                        "range": {
                            "start": { "line": sl, "character": sc },
                            "end": { "line": el, "character": ec }
                        }
                    }));
                }
            }
        }
    }
    None
}

fn find_references_across_docs(docs: &HashMap<String, String>, sym: &str) -> Vec<Value> {
    let mut locs = Vec::new();
    for (uri, src) in docs {
        for (s, e) in find_symbol_spans(src, sym) {
            let (sl, sc) = byte_to_line_col(src, s);
            let (el, ec) = byte_to_line_col(src, e);
            locs.push(json!({
                "uri": uri,
                "range": {
                    "start": { "line": sl, "character": sc },
                    "end": { "line": el, "character": ec }
                }
            }));
        }
    }
    locs
}

fn build_workspace_rename(docs: &HashMap<String, String>, sym: &str, new_name: &str) -> Value {
    let mut changes = serde_json::Map::new();
    for (uri, src) in docs {
        let edits: Vec<Value> = find_symbol_spans(src, sym)
            .into_iter()
            .map(|(s, e)| {
                let (sl, sc) = byte_to_line_col(src, s);
                let (el, ec) = byte_to_line_col(src, e);
                json!({
                    "range": {
                        "start": { "line": sl, "character": sc },
                        "end": { "line": el, "character": ec }
                    },
                    "newText": new_name
                })
            })
            .collect();
        if !edits.is_empty() {
            changes.insert(uri.clone(), Value::Array(edits));
        }
    }
    json!({ "changes": Value::Object(changes) })
}
