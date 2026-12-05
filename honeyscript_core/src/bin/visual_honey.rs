#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

//! **Visual Honey Desktop IDE (`visual-honey` v2.3.0 — Windows, Linux & macOS)**
//!
//! Underlisted X's Visual Studio-style standalone desktop IDE for **HTML+ (`.htmp`)**
//! and **HoneyScript (`.hny`)** — powered directly by `honeyscript_core` with real
//! local filesystem workspaces, real `honey check` / `fmt` / `test` / `eval`, and
//! 1-click Web, Zero-JS, Gmail Email, and WASM builds.

use honeyscript_core::{
    apply_autofix, compile_to_email_html, compile_to_wasm_bytes, compile_to_web_html,
    compile_to_zero_js_web_html, completion_token_start, diagnose, explain_at_cursor,
    extract_embedded_bundle, format_honey_source, get_completions, materialize_bundle,
    package_standalone_exe, run_evals_in_file, run_tests_in_file, sha256_sri, HoneyBundle,
    HoneyRuntime, Tensor,
};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static STUDIO_HTML: &str = include_str!("visual_honey_ui.html");
static ICON_PNG: &[u8] = include_bytes!("../../../honeyscript_web/honey-icon.png");

const VERSION: &str = "2.5.0";

fn workspace_base() -> PathBuf {
    if let Ok(custom) = env::var("VISUAL_HONEY_HOME") {
        let p = PathBuf::from(custom);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    #[cfg(target_os = "windows")]
    let home = env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    #[cfg(not(target_os = "windows"))]
    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("VisualHoneyProjects")
}

fn sanitize_segment(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 80 {
        return Err("Name must be 1..80 characters.".into());
    }
    if s.contains("..") || s.contains('/') || s.contains('\\') || s.contains('\0') {
        return Err("Invalid path characters.".into());
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err("Only letters, numbers, '-', '_', and '.' are allowed.".into());
    }
    Ok(s.to_string())
}

fn resolve_project_file(base: &Path, proj: &str, file: &str) -> Result<PathBuf, String> {
    let p_seg = sanitize_segment(proj)?;
    let f_seg = sanitize_segment(file)?;
    Ok(base.join(p_seg).join(f_seg))
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(123456789);
    let pid = std::process::id() as u128;
    let hi = nanos
        .wrapping_mul(0x9e3779b97f4a7c15)
        .rotate_left(47)
        ^ (pid.wrapping_mul(0xbf58476d1ce4e5b9) << 64);
    let lo = nanos ^ pid.wrapping_mul(0x94d049bb133111eb);
    format!("{:032x}", hi ^ lo)
}

fn seed_default_projects(base: &Path) {
    let _ = fs::create_dir_all(base);
    let starter = base.join("WinFormsApp1");
    if !starter.exists() {
        let _ = fs::create_dir_all(&starter);
        let _ = fs::write(
            starter.join("Form1.htmp"),
            r##"<!DOCTYPE html+>
<html>
<head>
  <title>Customer Intake — Windows Forms</title>
</head>
<body>
  <db id="customers" src="./customers.hdb" />
  <var name="" email="" count="2" msg="Ready for input." ok="false" />
  <array records="Maya Lin, Leon Mercer" />

  <div class="win-form">
    <div class="hdr">Customer Intake · Form1</div>
    <p id="lbl-status" class="status">$msg ($count saved)</p>

    <form id="intake">
      <input id="txt-name" name="name" type="text" bind="$name" required="true" minlength="2" placeholder="Customer name..." />
      <input id="txt-email" name="email" type="email" bind="$email" required="true" placeholder="name@company.com" />
      <button id="btn-save" type="submit">Save to ACID DB</button>
    </form>

    <div class="grid-box">
      <each item="rec" in="$records">
        <div class="grid-row">✓ $rec</div>
      </each>
    </div>
  </div>

  <style>
    body { margin: 0; padding: 28px 20px; background: #070908; color: #f3f6f4; font-family: "Segoe UI", -apple-system, Inter, sans-serif; }
    .win-form { background: #101412; border: 1px solid rgba(255,255,255,0.08); border-radius: 16px; padding: 24px; max-width: 440px; margin: 0 auto; box-shadow: 0 18px 40px rgba(0,0,0,0.45); }
    .hdr { font-size: 17px; font-weight: 600; color: #ffffff; letter-spacing: -0.01em; margin-bottom: 4px; }
    .status { font-size: 12.5px; color: #8c9a93; margin: 0 0 18px; }
    input { display: block; width: 100%; box-sizing: border-box; padding: 10px 13px; margin-bottom: 10px; background: #090c0a; border: 1px solid rgba(255,255,255,0.10); border-radius: 10px; color: #fff; font-size: 13.5px; outline: none; }
    button { width: 100%; padding: 11px 16px; border: none; border-radius: 999px; background: #34e89e; color: #030705; cursor: pointer; font-weight: 600; font-size: 13.5px; margin-top: 4px; }
    .grid-box { margin-top: 18px; border-top: 1px solid rgba(255,255,255,0.07); padding-top: 12px; }
    .grid-row { padding: 7px 4px; font-size: 13px; color: #c8d6cf; }
  </style>

  <rules>
    body:load {
      $ok: db-create($customers, "records", "name, email");
    }
    #intake:submit {
      @if (valid-form("#intake")) {
        $count: db-insert($customers, "records", trim($name), lower(trim($email)));
        $records: add(trim($name));
        $msg: concat("Saved record #", $count, " to customers.hdb!");
        $name: "";
        $email: "";
      } @else {
        $msg: form-error("#intake");
      }
    }
  </rules>

  <test name="validates email and commits customer record">
    set: $name = "Ada Lovelace";
    set: $email = "ada@underlisted-x.com";
    assert-valid: "#intake";
    trigger: #intake:submit;
    assert: $count == 1;
  </test>
</body>
</html>
"##,
        );
    }
}

fn read_http_request(stream: &mut TcpStream) -> Option<(String, String, String, String)> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => return None,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() > 2 * 1024 * 1024 {
                    return None;
                }
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
            }
            Err(_) => return None,
        }
    }
    let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = header_str.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();

    let mut content_len: usize = 0;
    let mut token_hdr = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0).min(2 * 1024 * 1024);
            } else if k.eq_ignore_ascii_case("x-vh-token") {
                token_hdr = v.trim().to_string();
            }
        }
    }
    while buf.len() < header_end + content_len {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => break,
        }
    }
    let body = String::from_utf8_lossy(&buf[header_end..(header_end + content_len).min(buf.len())])
        .to_string();
    Some((method, path, token_hdr, body))
}

fn send_http(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let hdr = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        status,
        ctype,
        body.len()
    );
    let _ = stream.write_all(hdr.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn send_json(stream: &mut TcpStream, status: &str, val: Value) {
    let bytes = serde_json::to_vec(&val).unwrap_or_else(|_| b"{}".to_vec());
    send_http(stream, status, "application/json; charset=utf-8", &bytes);
}

fn handle_client(
    mut stream: TcpStream,
    ws_lock: &Arc<Mutex<PathBuf>>,
    token: &str,
    running: &Arc<AtomicBool>,
) {
    let Some((method, raw_path, token_hdr, body)) = read_http_request(&mut stream) else {
        return;
    };
    let path_only = raw_path.split('?').next().unwrap_or(&raw_path);
    let base_buf = ws_lock.lock().map(|g| g.clone()).unwrap_or_else(|_| workspace_base());
    let base = base_buf.as_path();

    if method == "GET" && (path_only == "/" || path_only == "/index.html") {
        let html = STUDIO_HTML
            .replace("__VH_TOKEN__", token)
            .replace("__VH_WORKSPACE__", &base.to_string_lossy().replace('\\', "\\\\"));
        send_http(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        return;
    }
    if method == "GET" && path_only == "/honey-icon.png" {
        send_http(&mut stream, "200 OK", "image/png", ICON_PNG);
        return;
    }

    // All /api/* endpoints require the local session token
    if !path_only.starts_with("/api/") {
        send_http(&mut stream, "404 Not Found", "text/plain", b"Not Found");
        return;
    }
    if token_hdr != token {
        send_json(&mut stream, "403 Forbidden", json!({ "ok": false, "error": "Invalid session token." }));
        return;
    }

    let req: Value = serde_json::from_str(&body).unwrap_or(json!({}));

    match path_only {
        "/api/info" => {
            send_json(
                &mut stream,
                "200 OK",
                json!({
                    "ok": true,
                    "version": VERSION,
                    "workspace": base.to_string_lossy(),
                    "os": env::consts::OS,
                    "arch": env::consts::ARCH
                }),
            );
        }
        "/api/projects" => {
            let mut list = Vec::new();
            if let Ok(entries) = fs::read_dir(base) {
                for ent in entries.flatten() {
                    if ent.path().is_dir() {
                        let name = ent.file_name().to_string_lossy().to_string();
                        let mut files = Vec::new();
                        if let Ok(fents) = fs::read_dir(ent.path()) {
                            for fe in fents.flatten() {
                                if fe.path().is_file() {
                                    let fnm = fe.file_name().to_string_lossy().to_string();
                                    if fnm.ends_with(".htmp") || fnm.ends_with(".hny") || fnm.ends_with(".css") {
                                        files.push(fnm);
                                    }
                                }
                            }
                        }
                        files.sort();
                        list.push(json!({ "name": name, "files": files }));
                    }
                }
            }
            send_json(&mut stream, "200 OK", json!({ "ok": true, "projects": list }));
        }
        "/api/project/create" => {
            let pname = req["name"].as_str().unwrap_or("");
            let files_obj = req["files"].as_object();
            match sanitize_segment(pname) {
                Ok(clean) => {
                    let pdir = base.join(&clean);
                    if let Err(e) = fs::create_dir_all(&pdir) {
                        send_json(&mut stream, "500 Internal Server Error", json!({ "ok": false, "error": e.to_string() }));
                        return;
                    }
                    let mut created = Vec::new();
                    if let Some(map) = files_obj {
                        for (fnm, content) in map {
                            if let Ok(cf) = sanitize_segment(fnm) {
                                let _ = fs::write(pdir.join(&cf), content.as_str().unwrap_or(""));
                                created.push(cf);
                            }
                        }
                    }
                    send_json(&mut stream, "200 OK", json!({ "ok": true, "name": clean, "path": pdir.to_string_lossy(), "files": created }));
                }
                Err(e) => send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })),
            }
        }
        "/api/file/read" => {
            let p = req["project"].as_str().unwrap_or("");
            let f = req["file"].as_str().unwrap_or("");
            match resolve_project_file(base, p, f).and_then(|fp| fs::read_to_string(&fp).map_err(|e| e.to_string())) {
                Ok(content) => send_json(&mut stream, "200 OK", json!({ "ok": true, "content": content })),
                Err(e) => send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })),
            }
        }
        "/api/file/save" => {
            let p = req["project"].as_str().unwrap_or("");
            let f = req["file"].as_str().unwrap_or("");
            let content = req["content"].as_str().unwrap_or("");
            match resolve_project_file(base, p, f).and_then(|fp| {
                if let Some(par) = fp.parent() {
                    let _ = fs::create_dir_all(par);
                }
                fs::write(&fp, content).map_err(|e| e.to_string())?;
                Ok(fp)
            }) {
                Ok(fp) => send_json(&mut stream, "200 OK", json!({ "ok": true, "path": fp.to_string_lossy() })),
                Err(e) => send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })),
            }
        }
        "/api/check" => {
            let src = req["content"].as_str().unwrap_or("");
            let diags: Vec<Value> = diagnose(src)
                .into_iter()
                .enumerate()
                .map(|(idx, d)| {
                    json!({
                        "index": idx,
                        "line": d.line,
                        "col": d.col,
                        "severity": format!("{:?}", d.severity),
                        "message": d.message,
                        "fix": d.fix_label,
                        "has_fix": d.fix_replacement.is_some()
                    })
                })
                .collect();
            send_json(&mut stream, "200 OK", json!({ "ok": true, "diagnostics": diags }));
        }
        "/api/complete" => {
            let src = req["content"].as_str().unwrap_or("");
            let cursor_chars = req["cursor"].as_u64().unwrap_or(0) as usize;
            let cursor_byte = src
                .char_indices()
                .nth(cursor_chars)
                .map(|(b, _)| b)
                .unwrap_or(src.len());
            let tok_byte = completion_token_start(src, cursor_byte);
            let tok_chars = src[..tok_byte].chars().count();
            let items: Vec<Value> = get_completions(src, cursor_byte)
                .into_iter()
                .take(18)
                .map(|it| {
                    json!({
                        "label": it.label,
                        "insert_text": it.insert_text,
                        "kind": format!("{:?}", it.kind),
                        "plain_english": it.plain_english,
                        "example": it.example
                    })
                })
                .collect();
            send_json(
                &mut stream,
                "200 OK",
                json!({
                    "ok": true,
                    "token_start": tok_chars,
                    "items": items
                }),
            );
        }
        "/api/explain" => {
            let src = req["content"].as_str().unwrap_or("");
            let cursor_chars = req["cursor"].as_u64().unwrap_or(0) as usize;
            let cursor_byte = src
                .char_indices()
                .nth(cursor_chars)
                .map(|(b, _)| b)
                .unwrap_or(src.len());
            let item = explain_at_cursor(src, cursor_byte).map(|it| {
                json!({
                    "label": it.label,
                    "insert_text": it.insert_text,
                    "kind": format!("{:?}", it.kind),
                    "plain_english": it.plain_english,
                    "example": it.example
                })
            });
            send_json(&mut stream, "200 OK", json!({ "ok": true, "item": item }));
        }
        "/api/autofix" => {
            let src = req["content"].as_str().unwrap_or("");
            let idx = req["index"].as_u64().unwrap_or(0) as usize;
            let diags = diagnose(src);
            if let Some(d) = diags.get(idx) {
                if let Some(fixed) = apply_autofix(src, d) {
                    send_json(&mut stream, "200 OK", json!({ "ok": true, "content": fixed, "label": d.fix_label }));
                    return;
                }
            }
            send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": "No auto-fix available for this diagnostic." }));
        }
        "/api/fmt" => {
            let src = req["content"].as_str().unwrap_or("");
            let formatted = format_honey_source(src);
            send_json(&mut stream, "200 OK", json!({ "ok": true, "formatted": formatted }));
        }
        "/api/hash" => {
            let src = req["content"].as_str().unwrap_or("");
            let sri = sha256_sri(src.as_bytes());
            send_json(&mut stream, "200 OK", json!({ "ok": true, "integrity": sri }));
        }
        "/api/test" | "/api/eval" => {
            let p = req["project"].as_str().unwrap_or("");
            let f = req["file"].as_str().unwrap_or("");
            let content = req["content"].as_str();
            let res = resolve_project_file(base, p, f).and_then(|fp| {
                if let Some(c) = content {
                    if let Some(par) = fp.parent() {
                        let _ = fs::create_dir_all(par);
                    }
                    fs::write(&fp, c).map_err(|e| e.to_string())?;
                }
                if path_only == "/api/eval" {
                    run_evals_in_file(&fp)
                } else {
                    run_tests_in_file(&fp)
                }
            });
            match res {
                Ok(rep) => {
                    let cases: Vec<Value> = rep
                        .results
                        .iter()
                        .map(|r| {
                            json!({
                                "name": r.name,
                                "passed": r.passed,
                                "elapsed_ms": r.elapsed_ms,
                                "message": r.message
                            })
                        })
                        .collect();
                    send_json(
                        &mut stream,
                        "200 OK",
                        json!({
                            "ok": true,
                            "passed": rep.passed_count(),
                            "failed": rep.failed_count(),
                            "cases": cases
                        }),
                    );
                }
                Err(e) => send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })),
            }
        }
        "/api/workspace/open" => {
            let raw_dir = req["path"].as_str().unwrap_or("").trim();
            if raw_dir.is_empty() {
                send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": "Folder path is empty." }));
                return;
            }
            let target_path = PathBuf::from(raw_dir);
            if !target_path.exists() {
                if let Err(e) = fs::create_dir_all(&target_path) {
                    send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e.to_string() }));
                    return;
                }
            }
            if !target_path.is_dir() {
                send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": "Path is not a directory." }));
                return;
            }
            if let Ok(mut guard) = ws_lock.lock() {
                *guard = target_path.clone();
            }
            send_json(&mut stream, "200 OK", json!({ "ok": true, "workspace": target_path.to_string_lossy() }));
        }
        "/api/file/rename" => {
            let p = req["project"].as_str().unwrap_or("");
            let old_f = req["old_file"].as_str().unwrap_or("");
            let new_f = req["new_file"].as_str().unwrap_or("");
            let res = resolve_project_file(base, p, old_f).and_then(|src_p| {
                let dst_p = resolve_project_file(base, p, new_f)?;
                if !src_p.exists() {
                    return Err("Source file does not exist.".into());
                }
                if dst_p.exists() {
                    return Err("A file with that name already exists.".into());
                }
                fs::rename(&src_p, &dst_p).map_err(|e| e.to_string())?;
                Ok(dst_p)
            });
            match res {
                Ok(dst) => send_json(&mut stream, "200 OK", json!({ "ok": true, "path": dst.to_string_lossy() })),
                Err(e) => send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })),
            }
        }
        "/api/file/delete" => {
            let p = req["project"].as_str().unwrap_or("");
            let f = req["file"].as_str().unwrap_or("");
            let res = resolve_project_file(base, p, f).and_then(|fp| {
                if !fp.exists() {
                    return Err("File does not exist.".into());
                }
                fs::remove_file(&fp).map_err(|e| e.to_string())
            });
            match res {
                Ok(()) => send_json(&mut stream, "200 OK", json!({ "ok": true })),
                Err(e) => send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })),
            }
        }
        "/api/inspect" => {
            let src = req["content"].as_str().unwrap_or("");
            match HoneyRuntime::from_source(src) {
                Ok(rt) => {
                    let mut vars = Vec::new();
                    let mut tensors = Vec::new();
                    for (k, v) in &rt.state {
                        if let Ok(t) = Tensor::from_honey_value(v) {
                            tensors.push(json!({
                                "id": k,
                                "shape": t.shape,
                                "values": t.data.iter().take(16).copied().collect::<Vec<f64>>(),
                                "len": t.data.len()
                            }));
                        } else {
                            let ty = rt
                                .var_types
                                .get(k)
                                .map(|t| t.display_name())
                                .unwrap_or_else(|| "any".into());
                            vars.push(json!({
                                "name": k,
                                "type": ty,
                                "value": v.to_display_string(),
                                "is_const": rt.constants.contains(k)
                            }));
                        }
                    }
                    let dbs: Vec<Value> = rt
                        .databases
                        .iter()
                        .map(|(id, db)| {
                            let tables: Vec<Value> = db
                                .data
                                .tables
                                .iter()
                                .map(|(tn, tbl)| {
                                    json!({
                                        "name": tn,
                                        "columns": tbl.columns,
                                        "rows": tbl.rows.len()
                                    })
                                })
                                .collect();
                            json!({
                                "id": id,
                                "path": db.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| ":memory:".into()),
                                "tables": tables
                            })
                        })
                        .collect();
                    let shaders: Vec<Value> = rt
                        .shaders
                        .iter()
                        .map(|(id, sh)| {
                            json!({
                                "id": id,
                                "stage": sh.stage,
                                "target": sh.target,
                                "valid": sh.validate().is_ok()
                            })
                        })
                        .collect();
                    let models: Vec<Value> = rt
                        .models
                        .iter()
                        .map(|(id, m)| json!({ "id": id, "provider": m.provider, "name": m.name }))
                        .collect();
                    let agents: Vec<Value> = rt
                        .agents
                        .iter()
                        .map(|(id, a)| json!({ "id": id, "model": a.model_id, "tools": a.tools }))
                        .collect();
                    send_json(
                        &mut stream,
                        "200 OK",
                        json!({
                            "ok": true,
                            "vars": vars,
                            "tensors": tensors,
                            "dbs": dbs,
                            "shaders": shaders,
                            "models": models,
                            "agents": agents
                        }),
                    );
                }
                Err(e) => send_json(&mut stream, "200 OK", json!({ "ok": true, "parse_error": e.to_string(), "vars": [], "tensors": [], "dbs": [], "shaders": [], "models": [], "agents": [] })),
            }
        }
        "/api/debug/step" => {
            let content = req["content"].as_str().unwrap_or("");
            let selector = req["selector"].as_str().unwrap_or("body");
            let event = req["event"].as_str().unwrap_or("click");
            let bps: Vec<usize> = req["breakpoints"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_u64().map(|n| n as usize))
                        .collect()
                })
                .unwrap_or_default();
            let p = req["project"].as_str().unwrap_or("");
            let pdir = if !p.is_empty() {
                sanitize_segment(p).ok().map(|s| base.join(s))
            } else {
                None
            };
            let rt_res = HoneyRuntime::from_source_with_base(content, pdir.as_deref());
            match rt_res {
                Ok(mut rt) => {
                    let steps = rt.debug_event(selector, event, &bps);
                    let final_vars: Vec<Value> = rt
                        .state
                        .iter()
                        .map(|(k, v)| {
                            json!({
                                "name": k,
                                "value": v.to_display_string(),
                                "type": rt.var_types.get(k).map(|t| t.display_name()).unwrap_or_else(|| "any".into())
                            })
                        })
                        .collect();
                    send_json(
                        &mut stream,
                        "200 OK",
                        json!({
                            "ok": true,
                            "steps": steps,
                            "final_vars": final_vars,
                            "errors": rt.errors,
                            "logs": rt.host.logs
                        }),
                    );
                }
                Err(e) => send_json(
                    &mut stream,
                    "200 OK",
                    json!({ "ok": false, "error": e.to_string(), "steps": [] }),
                ),
            }
        }
        "/api/build" => {
            let p = req["project"].as_str().unwrap_or("");
            let f = req["file"].as_str().unwrap_or("");
            let target = req["target"].as_str().unwrap_or("web");
            let content = req["content"].as_str().unwrap_or("");
            let res = resolve_project_file(base, p, f).and_then(|fp| {
                let pdir = fp.parent().unwrap_or(base);
                let dist = pdir.join("dist");
                fs::create_dir_all(&dist).map_err(|e| e.to_string())?;
                fs::write(&fp, content).map_err(|e| e.to_string())?;
                match target {
                    "email" => {
                        let html = compile_to_email_html(content, Some(pdir))?;
                        let out = dist.join("email.html");
                        fs::write(&out, &html).map_err(|e| e.to_string())?;
                        Ok((out, html.len(), Some(html)))
                    }
                    "zero-js" => {
                        let html = compile_to_zero_js_web_html(content, Some(pdir))?;
                        let out = dist.join("index-zero-js.html");
                        fs::write(&out, &html).map_err(|e| e.to_string())?;
                        Ok((out, html.len(), Some(html)))
                    }
                    "wasm" => {
                        let bytes = compile_to_wasm_bytes(content)?;
                        let out = dist.join("app.wasm");
                        fs::write(&out, &bytes).map_err(|e| e.to_string())?;
                        Ok((out, bytes.len(), None))
                    }
                    "exe" => {
                        let cur_exe = env::current_exe().map_err(|e| e.to_string())?;
                        let clean_proj = sanitize_segment(p).unwrap_or_else(|_| "App".into());
                        #[cfg(target_os = "windows")]
                        let out = dist.join(format!("{}.exe", clean_proj));
                        #[cfg(not(target_os = "windows"))]
                        let out = dist.join(clean_proj);
                        let bytes = package_standalone_exe(&fp, &cur_exe, &out, Some(true))?;
                        let preview = compile_to_web_html(content, Some(pdir)).ok();
                        Ok((out, bytes, preview))
                    }
                    _ => {
                        let html = compile_to_web_html(content, Some(pdir))?;
                        let out = dist.join("app.html");
                        fs::write(&out, &html).map_err(|e| e.to_string())?;
                        Ok((out, html.len(), Some(html)))
                    }
                }
            });
            match res {
                Ok((out_path, bytes, preview)) => send_json(
                    &mut stream,
                    "200 OK",
                    json!({
                        "ok": true,
                        "output": out_path.to_string_lossy(),
                        "bytes": bytes,
                        "preview": preview
                    }),
                ),
                Err(e) => send_json(&mut stream, "400 Bad Request", json!({ "ok": false, "error": e })),
            }
        }
        "/api/shutdown" => {
            running.store(false, Ordering::SeqCst);
            send_json(&mut stream, "200 OK", json!({ "ok": true }));
        }
        _ => send_json(&mut stream, "404 Not Found", json!({ "ok": false, "error": "Unknown API endpoint." })),
    }
}

fn launch_native_app_window(url: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let profile = env::temp_dir().join("visual_honey_window_profile");
        let candidates = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ];
        for bin in candidates {
            if Path::new(bin).exists() {
                let _ = Command::new(bin)
                    .args([
                        &format!("--app={}", url),
                        "--window-size=1420,900",
                        &format!("--user-data-dir={}", profile.display()),
                        "--no-first-run",
                        "--disable-features=TranslateUI",
                    ])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                return;
            }
        }
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    #[cfg(target_os = "macos")]
    {
        for app in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        ] {
            if Path::new(app).exists() {
                let _ = Command::new(app)
                    .args([&format!("--app={}", url), "--window-size=1420,900"])
                    .spawn();
                return;
            }
        }
        let _ = Command::new("open").arg(url).spawn();
    }

    #[cfg(target_os = "linux")]
    {
        for bin in ["chromium", "chromium-browser", "google-chrome", "microsoft-edge", "brave-browser"] {
            if Command::new(bin)
                .args([&format!("--app={}", url), "--window-size=1420,900"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                return;
            }
        }
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn run_published_app(bundle: &HoneyBundle) {
    let Ok((dir, entry)) = materialize_bundle(bundle) else {
        return;
    };
    let src = fs::read_to_string(&entry).unwrap_or_else(|_| bundle.entry_src.clone());
    let html = compile_to_web_html(&src, Some(&dir)).unwrap_or(src);
    let listener = match TcpListener::bind(("127.0.0.1", 0)) {
        Ok(l) => l,
        Err(_) => return,
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(8080);
    let url = format!("http://127.0.0.1:{}/", port);
    launch_native_app_window(&url);
    for stream in listener.incoming().flatten() {
        let mut s = stream;
        if read_http_request(&mut s).is_some() {
            send_http(&mut s, "200 OK", "text/html; charset=utf-8", html.as_bytes());
        }
    }
}

fn main() {
    // 0. If this binary was published via "Build -> Publish Native .exe", run the bundled app directly!
    if let Ok(cur_exe) = env::current_exe() {
        if let Some(bundle) = extract_embedded_bundle(&cur_exe) {
            run_published_app(&bundle);
            return;
        }
    }

    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-v") {
        println!("Visual Honey Desktop IDE v{} (HTML+ & HoneyScript) — Underlisted X", VERSION);
        return;
    }

    let headless = args.iter().any(|a| a == "--headless" || a == "--no-browser");
    let mut port: u16 = 0;
    let mut open_target: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--port" && i + 1 < args.len() {
            port = args[i + 1].parse().unwrap_or(0);
            i += 2;
        } else if !args[i].starts_with('-') && open_target.is_none() {
            open_target = Some(PathBuf::from(&args[i]));
            i += 1;
        } else {
            i += 1;
        }
    }

    let base = if let Some(target) = open_target {
        if target.is_dir() {
            target
        } else if target.is_file() {
            target
                .parent()
                .and_then(|d| d.parent())
                .map(|p| p.to_path_buf())
                .or_else(|| target.parent().map(|p| p.to_path_buf()))
                .unwrap_or_else(workspace_base)
        } else {
            workspace_base()
        }
    } else {
        let b = workspace_base();
        seed_default_projects(&b);
        b
    };
    let ws_lock = Arc::new(Mutex::new(base.clone()));

    let listener = TcpListener::bind(("127.0.0.1", port)).expect("Failed to bind local Visual Honey port");
    let actual_port = listener.local_addr().unwrap().port();
    let _ = listener.set_nonblocking(true);
    let token = generate_token();
    let url = format!("http://127.0.0.1:{}/", actual_port);

    if headless {
        println!("VISUAL_HONEY_URL={}", url);
        println!("VISUAL_HONEY_TOKEN={}", token);
        println!("VISUAL_HONEY_WORKSPACE={}", base.display());
    } else {
        launch_native_app_window(&url);
    }

    let running = Arc::new(AtomicBool::new(true));
    while running.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let w = ws_lock.clone();
                let t = token.clone();
                let r = running.clone();
                std::thread::spawn(move || handle_client(stream, &w, &t, &r));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break,
        }
    }
}
